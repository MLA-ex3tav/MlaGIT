use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine as _;
use tauri::{AppHandle, Manager, State, Window};

use crate::commands::{AppState, blocking};
use crate::db::queries::list_provider_links;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;
use crate::domain::publish::{
    BuildInfo, EnvVariable, PreflightReport, PreflightStep, PreviewCapture, ProjectEnvReport,
    ProviderEnvComparison,
};
use crate::publish;

fn build_info(state: &AppState, project_id: &str) -> AppResult<(String, BuildInfo)> {
    let project = state.git_service().project(project_id)?;
    let links = state
        .db
        .with(|conn| list_provider_links(conn, project_id))?;
    let providers: Vec<ProviderId> = links
        .iter()
        .filter_map(|link| link.provider_id.parse::<ProviderId>().ok())
        .collect();
    let info = publish::detect(Path::new(&project.path), &providers);
    Ok((project.path, info))
}

/// Runs the detected build plus typecheck/lint scripts, and reports the state
/// of the worktree so the web panel can warn before a deploy.
#[tauri::command]
#[specta::specta]
pub async fn web_preflight(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<PreflightReport> {
    let (path, info) = build_info(&state, &project_id)?;

    let service = state.git_service();
    let id = project_id.clone();
    let worktree =
        blocking(move || service.with_repo(&id, |repo, _| crate::git::status::status(repo)))
            .await?;

    let mut commands: Vec<(String, String)> = Vec::new();
    if let Some(command) = info.build_command.clone() {
        commands.push(("Build".to_string(), command));
    }
    commands.extend(publish::extra_checks(Path::new(&path)));

    let environment: Vec<(String, String)> = info
        .environment
        .env
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let project_path = path.clone();

    let steps = blocking(move || {
        let mut steps = Vec::with_capacity(commands.len());
        for (name, command) in commands {
            let result = publish::run(Path::new(&project_path), &command, &environment)?;
            steps.push(PreflightStep {
                name,
                command: Some(command),
                ok: result.success,
                duration_ms: result.duration_ms,
                output: result.output,
            });
        }
        Ok(steps)
    })
    .await?;

    Ok(PreflightReport {
        ok: !steps.is_empty() && steps.iter().all(|step| step.ok),
        clean: worktree.clean,
        branch: worktree.branch,
        ahead: worktree.ahead,
        behind: worktree.behind,
        steps,
    })
}

fn parse_env_file(content: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let mut value = value.trim().to_string();
        if value.len() >= 2 {
            let quoted = (value.starts_with('"') && value.ends_with('"'))
                || (value.starts_with('\'') && value.ends_with('\''));
            if quoted {
                value = value[1..value.len() - 1].to_string();
            }
        }
        entries.push((key.to_string(), value));
    }
    entries
}

fn mask_value(value: &str) -> String {
    if value.is_empty() {
        return "(vacío)".to_string();
    }
    "••••••".to_string()
}

fn env_priority(name: &str) -> u8 {
    match name {
        ".env" => 1,
        ".env.local" => 5,
        ".env.development.local" | ".env.production.local" => 6,
        ".env.development" | ".env.production" | ".env.test" => 3,
        _ => 2,
    }
}

fn is_example_env(name: &str) -> bool {
    matches!(name, ".env.example" | ".env.sample" | ".env.template")
}

/// Local environment audit: which `.env*` files exist, which keys they define
/// (values always masked), and which keys from the example file are missing.
#[tauri::command]
#[specta::specta]
pub fn project_env_report(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<ProjectEnvReport> {
    let project = state.git_service().project(&project_id)?;
    let root = Path::new(&project.path);

    let mut files: Vec<String> = Vec::new();
    let mut local: Vec<String> = Vec::new();
    let mut examples: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with(".env") || !entry.path().is_file() {
                continue;
            }
            files.push(name.clone());
            if is_example_env(&name) {
                examples.push(name);
            } else {
                local.push(name);
            }
        }
    }
    files.sort();
    local.sort_by_key(|name| (env_priority(name), name.clone()));
    examples.sort();

    let mut variables: BTreeMap<String, EnvVariable> = BTreeMap::new();
    for file in &local {
        let Ok(content) = std::fs::read_to_string(root.join(file)) else {
            continue;
        };
        for (key, value) in parse_env_file(&content) {
            variables.insert(
                key.clone(),
                EnvVariable {
                    key,
                    source: file.clone(),
                    masked: mask_value(&value),
                },
            );
        }
    }

    let mut required: BTreeSet<String> = BTreeSet::new();
    for file in &examples {
        let Ok(content) = std::fs::read_to_string(root.join(file)) else {
            continue;
        };
        for (key, _) in parse_env_file(&content) {
            required.insert(key);
        }
    }

    let defined: BTreeSet<String> = variables.keys().cloned().collect();
    let missing = required.difference(&defined).cloned().collect();
    let extra = if required.is_empty() {
        Vec::new()
    } else {
        defined.difference(&required).cloned().collect()
    };

    Ok(ProjectEnvReport {
        files,
        variables: variables.into_values().collect(),
        missing,
        extra,
    })
}

/// Compares local and production key names only. Provider values never reach the UI.
#[tauri::command]
#[specta::specta]
pub async fn project_env_compare(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<ProviderEnvComparison>> {
    let project = state.git_service().project(&project_id)?;
    let local = blocking(move || {
        let root = Path::new(&project.path);
        let mut keys = BTreeSet::new();
        for name in [".env", ".env.local"] {
            match std::fs::read_to_string(root.join(name)) {
                Ok(content) => {
                    keys.extend(parse_env_file(&content).into_iter().map(|(key, _)| key))
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(
                        AppError::new(ErrorCode::Io, format!("no se pudo leer {name}"))
                            .with_details(error.to_string()),
                    );
                }
            }
        }
        Ok(keys)
    })
    .await?;

    Ok(state
        .provider_service()
        .production_env_keys(&project_id)
        .await?
        .into_iter()
        .map(|(provider, result)| match result {
            Ok(remote) => {
                let remote: BTreeSet<_> = remote.into_iter().collect();
                ProviderEnvComparison {
                    provider,
                    only_local: local.difference(&remote).cloned().collect(),
                    only_remote: remote.difference(&local).cloned().collect(),
                    error: None,
                }
            }
            Err(error) => ProviderEnvComparison {
                provider,
                only_local: Vec::new(),
                only_remote: Vec::new(),
                error: Some(error.message),
            },
        })
        .collect())
}

/// Injected in every preview page. Collects runtime errors without changing
/// the page, capped and deduplicated. Idempotent per document.
pub const DIAGNOSTICS_INSTALL_SCRIPT: &str = r##"
(() => {
  if (window.__mlagitDiagnostics) return;
  const state = { errors: [] };
  window.__mlagitDiagnostics = state;
  const push = (kind, text) => {
    const value = String(text ?? '').trim();
    if (!value) return;
    const line = '[' + kind + '] ' + value.slice(0, 600);
    if (state.errors[state.errors.length - 1] === line) return;
    state.errors.push(line);
    if (state.errors.length > 40) state.errors.shift();
  };
  const resource = (input) => {
    try {
      const url = new URL(input, location.href);
      return url.protocol === 'http:' || url.protocol === 'https:'
        ? url.origin + url.pathname
        : url.protocol;
    } catch {
      return '';
    }
  };
  window.addEventListener('error', (event) => {
    const target = event.target;
    if (target && target !== window && target.tagName) {
      const src = target.src || target.href;
      push('red', target.tagName.toLowerCase() + (src ? ' ' + resource(src) : ''));
      return;
    }
    push('error', (event.error && (event.error.stack || event.error.message)) || event.message);
  }, true);
  window.addEventListener('unhandledrejection', (event) => {
    const reason = event.reason;
    push('promesa', (reason && (reason.stack || reason.message)) || String(reason));
  });
  const fetch = window.fetch;
  window.fetch = async function (...args) {
    const input = args[0];
    const url = input instanceof Request ? input.url : input;
    try {
      const response = await fetch.apply(this, args);
      if (response.status >= 400) push('red', response.status + ' ' + resource(response.url || url));
      return response;
    } catch (error) {
      if (error?.name !== 'AbortError') push('red', 'Fetch ' + resource(url));
      throw error;
    }
  };
  const xhrOpen = XMLHttpRequest.prototype.open;
  const xhrSend = XMLHttpRequest.prototype.send;
  const xhrUrls = new WeakMap();
  XMLHttpRequest.prototype.open = function (...args) {
    const result = xhrOpen.apply(this, args);
    xhrUrls.set(this, resource(args[1]));
    return result;
  };
  XMLHttpRequest.prototype.send = function (...args) {
    const onError = () => push('red', 'XHR ' + (xhrUrls.get(this) || ''));
    const onEnd = () => {
      if (this.status >= 400) push('red', this.status + ' ' + resource(this.responseURL));
      this.removeEventListener('error', onError);
      this.removeEventListener('timeout', onError);
    };
    this.addEventListener('error', onError);
    this.addEventListener('timeout', onError);
    this.addEventListener('loadend', onEnd, { once: true });
    try {
      return xhrSend.apply(this, args);
    } catch (error) {
      this.removeEventListener('loadend', onEnd);
      onEnd();
      throw error;
    }
  };
  const original = console.error;
  console.error = function (...args) {
    push('consola', args.map((arg) => (arg instanceof Error ? (arg.stack || arg.message) : String(arg))).join(' '));
    return original.apply(this, args);
  };
})();
"##;

pub const DIAGNOSTICS_READ_SCRIPT: &str =
    "JSON.stringify(window.__mlagitDiagnostics ? window.__mlagitDiagnostics.errors : [])";
pub const DIAGNOSTICS_CLEAR_SCRIPT: &str =
    "if (window.__mlagitDiagnostics) window.__mlagitDiagnostics.errors.length = 0;";

fn parse_diagnostics(raw: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let payload = match value {
        serde_json::Value::String(inner) => inner,
        other => other.to_string(),
    };
    serde_json::from_str::<Vec<String>>(&payload).unwrap_or_default()
}

/// Reads the errors collected in the preview page. `clear` empties them first.
#[tauri::command]
#[specta::specta]
pub async fn preview_diagnostics(
    app: AppHandle,
    label: String,
    clear: bool,
) -> AppResult<Vec<String>> {
    if !label.starts_with("web-preview-") {
        return Err(AppError::new(ErrorCode::Config, "visor web no válido"));
    }
    let Some(webview) = app.get_webview(&label) else {
        return Ok(Vec::new());
    };

    if clear {
        webview.eval(DIAGNOSTICS_CLEAR_SCRIPT).map_err(|error| {
            AppError::new(
                ErrorCode::Internal,
                "no se pudieron limpiar los errores del visor",
            )
            .with_details(error.to_string())
        })?;
    }
    let _ = webview.eval(DIAGNOSTICS_INSTALL_SCRIPT);

    let (sender, receiver) = tokio::sync::oneshot::channel::<String>();
    let sender = Mutex::new(Some(sender));
    webview
        .eval_with_callback(DIAGNOSTICS_READ_SCRIPT, move |result| {
            if let Ok(mut guard) = sender.lock() {
                if let Some(sender) = guard.take() {
                    let _ = sender.send(result);
                }
            }
        })
        .map_err(|error| {
            AppError::new(ErrorCode::Internal, "no se pudo leer la consola del visor")
                .with_details(error.to_string())
        })?;

    match tokio::time::timeout(Duration::from_millis(1200), receiver).await {
        Ok(Ok(raw)) => Ok(parse_diagnostics(&raw)),
        _ => Err(AppError::new(
            ErrorCode::Internal,
            "el visor no respondió al leer sus errores",
        )),
    }
}

/// Captures the visible preview area (the stage) to a PNG inside the project.
/// Coordinates arrive in logical pixels relative to the webview viewport.
#[tauri::command]
#[specta::specta]
pub fn preview_capture(
    window: Window,
    state: State<'_, AppState>,
    project_id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> AppResult<PreviewCapture> {
    let project = state.git_service().project(&project_id)?;
    let scale = window.scale_factor().map_err(|error| {
        AppError::new(
            ErrorCode::Internal,
            "no se pudo leer la escala de la ventana",
        )
        .with_details(error.to_string())
    })?;
    let inner = window.inner_position().map_err(|error| {
        AppError::new(
            ErrorCode::Internal,
            "no se pudo leer la posición de la ventana",
        )
        .with_details(error.to_string())
    })?;
    let size = window.inner_size().map_err(|error| {
        AppError::new(
            ErrorCode::Internal,
            "no se pudo leer el tamaño de la ventana",
        )
        .with_details(error.to_string())
    })?;
    if ![x, y, width, height].into_iter().all(f64::is_finite)
        || x < 0.0
        || y < 0.0
        || width < 2.0
        || height < 2.0
        || (x + width) * scale > f64::from(size.width) + 1.0
        || (y + height) * scale > f64::from(size.height) + 1.0
    {
        return Err(AppError::new(
            ErrorCode::Config,
            "el área del visor no es válida",
        ));
    }

    let screen_x = inner.x as f64 + x * scale;
    let screen_y = inner.y as f64 + y * scale;
    let stage_w = (width * scale).round().max(1.0) as u32;
    let stage_h = (height * scale).round().max(1.0) as u32;

    let monitor = xcap::Monitor::from_point(screen_x as i32, screen_y as i32).map_err(|error| {
        AppError::new(ErrorCode::Internal, "no se pudo localizar el monitor")
            .with_details(error.to_string())
    })?;
    let image = monitor.capture_image().map_err(|error| {
        AppError::new(ErrorCode::Internal, "no se pudo capturar el visor")
            .with_details(error.to_string())
    })?;

    let monitor_x = monitor.x().unwrap_or(0) as f64;
    let monitor_y = monitor.y().unwrap_or(0) as f64;
    let crop_x = (screen_x - monitor_x).round().max(0.0) as u32;
    let crop_y = (screen_y - monitor_y).round().max(0.0) as u32;
    let crop_w = stage_w.min(image.width().saturating_sub(crop_x));
    let crop_h = stage_h.min(image.height().saturating_sub(crop_y));
    if crop_w == 0 || crop_h == 0 {
        return Err(AppError::new(
            ErrorCode::Config,
            "el área del visor está fuera de la pantalla",
        ));
    }

    let cropped =
        xcap::image::imageops::crop_imm(&image, crop_x, crop_y, crop_w, crop_h).to_image();
    let directory = Path::new(&project.path).join("MlaGIT").join("captures");
    std::fs::create_dir_all(&directory).map_err(|error| {
        AppError::new(ErrorCode::Io, "no se pudo crear la carpeta de capturas")
            .with_details(error.to_string())
    })?;
    let file = directory.join(format!(
        "preview-{}.png",
        chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
    ));
    let mut png = Cursor::new(Vec::new());
    xcap::image::DynamicImage::ImageRgba8(cropped)
        .write_to(&mut png, xcap::image::ImageFormat::Png)
        .map_err(|error| {
            AppError::new(ErrorCode::Io, "no se pudo codificar la captura")
                .with_details(error.to_string())
        })?;
    let png = png.into_inner();
    std::fs::write(&file, &png).map_err(|error| {
        AppError::new(ErrorCode::Io, "no se pudo guardar la captura")
            .with_details(error.to_string())
    })?;

    Ok(PreviewCapture {
        path: file.to_string_lossy().into_owned(),
        png_base64: base64::engine::general_purpose::STANDARD.encode(&png),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_env_lines_ignoring_comments_and_quotes() {
        let entries = parse_env_file(
            "# comentario\nexport API_URL=https://demo.test\nTOKEN=\"secreto\"\nEMPTY=\n",
        );
        assert_eq!(
            entries,
            vec![
                ("API_URL".to_string(), "https://demo.test".to_string()),
                ("TOKEN".to_string(), "secreto".to_string()),
                ("EMPTY".to_string(), String::new()),
            ]
        );
    }

    #[test]
    fn masks_values_without_leaking_them() {
        assert_eq!(mask_value("secreto"), "••••••");
        assert_eq!(mask_value("x"), mask_value("secreto"));
        assert_eq!(mask_value(""), "(vacío)");
    }

    #[test]
    fn parses_diagnostics_from_serialized_string_or_array() {
        assert_eq!(
            parse_diagnostics("\"[\\\"[error] boom\\\"]\""),
            vec!["[error] boom".to_string()]
        );
        assert_eq!(
            parse_diagnostics("[\"[error] boom\"]"),
            vec!["[error] boom".to_string()]
        );
        assert!(parse_diagnostics("no-json").is_empty());
    }
}
