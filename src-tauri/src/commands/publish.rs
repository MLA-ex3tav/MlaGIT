use std::collections::HashMap;
use std::net::ToSocketAddrs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{blocking, AppState};
use crate::db::queries::list_provider_links;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::github_api::PublishedRelease;
use crate::domain::provider::ProviderId;
use crate::domain::publish::{
    BuildInfo, BuildResult, DevStatus, GeneratedSigning, LastVersion, ReleaseAsset,
    ReleaseFilePreview, ReleasePreview, UpdateSimulation, WebPreview,
};
use crate::publish;

struct DevProcess {
    child: Child,
    log_path: std::path::PathBuf,
}

/// One development process per project, so **Testear** can be stopped without
/// killing unrelated node/electron processes.
static DEV_RUNS: LazyLock<Mutex<HashMap<String, DevProcess>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn dev_lock() -> AppResult<std::sync::MutexGuard<'static, HashMap<String, DevProcess>>> {
    DEV_RUNS
        .lock()
        .map_err(|_| AppError::new(ErrorCode::Internal, "estado de test bloqueado"))
}

fn current_dev_status(project_id: &str, runs: &mut HashMap<String, DevProcess>) -> DevStatus {
    let Some(process) = runs.get_mut(project_id) else {
        return DevStatus {
            running: false,
            pid: None,
            log_path: None,
        };
    };

    if matches!(process.child.try_wait(), Ok(None)) {
        DevStatus {
            running: true,
            pid: Some(process.child.id()),
            log_path: Some(process.log_path.to_string_lossy().into_owned()),
        }
    } else {
        runs.remove(project_id);
        DevStatus {
            running: false,
            pid: None,
            log_path: None,
        }
    }
}

fn build_info(state: &AppState, project_id: &str) -> AppResult<(String, BuildInfo)> {
    let project = state.git_service().project(project_id)?;
    let links = state.db.with(|conn| list_provider_links(conn, project_id))?;
    let providers: Vec<ProviderId> = links
        .iter()
        .filter_map(|link| link.provider_id.parse::<ProviderId>().ok())
        .collect();
    let info = publish::detect(Path::new(&project.path), &providers);
    Ok((project.path, info))
}

fn signing_key(project_id: &str) -> String {
    format!("build/{project_id}/tauri-signing-key")
}

fn signing_password(project_id: &str) -> String {
    format!("build/{project_id}/tauri-signing-password")
}

fn artifacts_key(project_id: &str) -> String {
    format!("build/{project_id}/artifacts")
}

fn signing_configured(state: &AppState, project_id: &str) -> AppResult<bool> {
    if std::env::var("TAURI_SIGNING_PRIVATE_KEY").is_ok() {
        return Ok(true);
    }
    Ok(state.secrets.get(&signing_key(project_id))?.is_some())
}

#[tauri::command]
#[specta::specta]
pub async fn publish_info(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<BuildInfo> {
    let (_, mut info) = build_info(&state, &project_id)?;
    info.signing_configured = signing_configured(&state, &project_id)?;
    Ok(info)
}

#[tauri::command]
#[specta::specta]
pub async fn publish_last_version(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<LastVersion> {
    let before = state.git_service().project(&project_id)?;
    let service = state.service();
    let id = project_id.clone();
    let project = blocking(move || service.refresh_github_link(&id)).await?;

    if before.github_owner != project.github_owner
        || before.github_repo != project.github_repo
    {
        let _ = app.emit("project://touched", &project_id);
    }

    if let Ok(releases) = state.github_service().releases(&project_id).await {
        if let Some(release) = releases.into_iter().next() {
            return Ok(LastVersion {
                version: Some(release.tag),
                source: Some("GitHub".to_string()),
                url: Some(release.url),
            });
        }
    }

    let version = publish::latest_local_version(Path::new(&project.path));
    Ok(LastVersion {
        source: version.as_ref().map(|_| "tag local".to_string()),
        version,
        url: None,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn publish_simulate_update(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<UpdateSimulation> {
    let (path, info) = build_info(&state, &project_id)?;
    let endpoint = publish::updater_endpoint(Path::new(&path)).ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "el proyecto no tiene un endpoint de updater en tauri.conf.json",
        )
    })?;
    let installed = publish::installed_version(Path::new(&path));

    Ok(publish::simulate_update(
        Path::new(&path),
        &endpoint,
        info.version.as_deref(),
        installed.as_deref(),
    )
    .await)
}

#[tauri::command]
#[specta::specta]
pub fn publish_dev_status(project_id: String) -> AppResult<DevStatus> {
    let mut runs = dev_lock()?;
    Ok(current_dev_status(&project_id, &mut runs))
}

fn start_dev(path: &str, info: &BuildInfo, project_id: &str) -> AppResult<DevStatus> {
    let command = info.dev_command.clone().ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "no se detectó un comando para abrir la app en desarrollo",
        )
    })?;

    let mut runs = dev_lock()?;
    let existing = current_dev_status(project_id, &mut runs);
    if existing.running {
        return Ok(existing);
    }

    let project_path = std::path::PathBuf::from(path);
    let log_dir = project_path.join("MlaGIT");
    std::fs::create_dir_all(&log_dir)?;
    let log_path = log_dir.join("dev.log");
    let log = std::fs::File::create(&log_path)?;
    let log_err = log.try_clone()?;

    let mut process = if cfg!(windows) {
        let mut process = Command::new("cmd");
        process.args(["/C", &command]);
        process
    } else {
        let mut process = Command::new("sh");
        process.args(["-c", &command]);
        process
    };
    process
        .current_dir(&project_path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP: the dev server runs in
        // the background and the app window opens on its own.
        process.creation_flags(0x0800_0000 | 0x0000_0200);
    }

    let child = process.spawn().map_err(|error| {
        AppError::new(ErrorCode::Io, "no se pudo abrir la app en desarrollo")
            .with_details(error.to_string())
    })?;
    let pid = child.id();
    runs.insert(
        project_id.to_string(),
        DevProcess {
            child,
            log_path: log_path.clone(),
        },
    );

    Ok(DevStatus {
        running: true,
        pid: Some(pid),
        log_path: Some(log_path.to_string_lossy().into_owned()),
    })
}

#[tauri::command]
#[specta::specta]
pub fn publish_dev_run(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<DevStatus> {
    let (path, info) = build_info(&state, &project_id)?;
    start_dev(&path, &info, &project_id)
}

#[tauri::command]
#[specta::specta]
pub fn publish_dev_stop(project_id: String) -> AppResult<bool> {
    let mut runs = dev_lock()?;
    let Some(mut process) = runs.remove(&project_id) else {
        return Ok(false);
    };

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Kills the npm/cmd tree (and the app it launched), not just the shell.
        let _ = Command::new("taskkill")
            .args(["/PID", &process.child.id().to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .status();
    }
    let _ = process.child.kill();
    let _ = process.child.wait();
    Ok(true)
}

#[tauri::command]
#[specta::specta]
pub async fn publish_web_preview(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<WebPreview> {
    let (path, info) = build_info(&state, &project_id)?;
    let url = info.dev_url.clone().ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "no se detectó la URL del servidor de desarrollo",
        )
    })?;

    if !dev_url_reachable(&url) {
        {
            let mut runs = dev_lock()?;
            if !current_dev_status(&project_id, &mut runs).running {
                drop(runs);
                start_dev(&path, &info, &project_id)?;
            }
        }

        wait_for_dev_url(&url).await;
    }
    let name = state.git_service().project(&project_id)?.name;
    open_web_preview_window(&app, &project_id, &name, &url)?;
    Ok(WebPreview { url })
}

fn dev_url_reachable(url: &str) -> bool {
    let Ok(parsed) = tauri::Url::parse(url) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let (Some(host), Some(port)) = (parsed.host_str(), parsed.port_or_known_default()) else {
        return false;
    };
    let Ok(addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    addrs.into_iter().any(|addr| {
        std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
    })
}

/// Polls the dev server until it accepts connections (first Next.js/Vite start
/// can take a while), so the viewer does not open on a connection error.
async fn wait_for_dev_url(url: &str) {
    for _ in 0..60 {
        if dev_url_reachable(url) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

fn open_web_preview_window(
    app: &AppHandle,
    project_id: &str,
    name: &str,
    url: &str,
) -> AppResult<()> {
    let label = format!("web-preview-{project_id}");
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.set_focus();
        return Ok(());
    }

    let parsed = tauri::Url::parse(url).map_err(|error| {
        AppError::new(ErrorCode::Config, "URL de vista previa inválida")
            .with_details(error.to_string())
    })?;
    tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::External(parsed))
        .title(format!("{name} · Vista previa"))
        .inner_size(1280.0, 860.0)
        .min_inner_size(800.0, 600.0)
        .center()
        .build()
        .map_err(|error| {
            AppError::new(ErrorCode::Internal, "no se pudo abrir el visor web")
                .with_details(error.to_string())
        })?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn publish_build(
    state: State<'_, AppState>,
    project_id: String,
    version: Option<String>,
) -> AppResult<BuildResult> {
    let (path, mut info) = build_info(&state, &project_id)?;

    let requested = version
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let mut version_note = None;
    if let Some(requested) = requested {
        if !publish::valid_version(requested) {
            return Err(AppError::new(
                ErrorCode::Config,
                "versión inválida: usa solo letras, números, punto, guion o +",
            ));
        }
        let target = requested.trim_start_matches('v');
        let changed = publish::set_project_version(Path::new(&path), target)?;
        if !changed.is_empty() {
            version_note = Some(format!(
                "[versión] actualizada a {target} en {}",
                changed.join(", ")
            ));
        }
        info.version = Some(target.to_string());
    }

    let mut command = info.build_command.ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "no se detectó un comando de compilación para este proyecto",
        )
    })?;

    let mut envs: Vec<(String, String)> = Vec::new();
    let mut override_path = None;
    let mut signing_used = false;

    if info.requires_signing {
        let stored_key = state.secrets.get(&signing_key(&project_id))?;
        let env_key = std::env::var("TAURI_SIGNING_PRIVATE_KEY").ok();

        match stored_key.or(env_key) {
            Some(key) => {
                signing_used = true;
                envs.push(("TAURI_SIGNING_PRIVATE_KEY".to_string(), key));
                let password = match state.secrets.get(&signing_password(&project_id))? {
                    Some(password) => password,
                    None => std::env::var("TAURI_SIGNING_PRIVATE_KEY_PASSWORD")
                        .unwrap_or_default(),
                };
                // Always set it, even when empty: without the variable the
                // Tauri CLI prompts for a password and the build hangs.
                envs.push((
                    "TAURI_SIGNING_PRIVATE_KEY_PASSWORD".to_string(),
                    password,
                ));
            }
            None => {
                // No key: build installers without updater signing instead of
                // blocking the GitHub release.
                let relative = "src-tauri/target/mlagit-nosign.json";
                let override_file = std::path::Path::new(&path).join(relative);
                if let Some(parent) = override_file.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(
                    &override_file,
                    r#"{"bundle":{"createUpdaterArtifacts":false}}"#,
                )?;
                command = with_config_override(&command, relative);
                override_path = Some(override_file);
            }
        }
    }

    let project_path = std::path::PathBuf::from(&path);
    let cleanup = override_path.clone();
    let result = blocking(move || publish::run(Path::new(&path), &command, &envs)).await;

    if let Some(cleanup) = cleanup {
        let _ = std::fs::remove_file(cleanup);
    }

    let mut result = result?;
    if let Some(note) = version_note {
        result.output = format!("{note}\n{}", result.output);
    }
    if result.success {
        let assets = publish::release_assets(
            &project_path,
            &info.kind,
            info.version.as_deref(),
            signing_used,
        );
        let mut stored = assets.clone();

        match crate::publish::archive_artifacts(
            &project_path,
            info.version.as_deref(),
            &assets,
            &result.output,
        ) {
            Ok(directory) => {
                stored = assets
                    .iter()
                    .map(|asset| ReleaseAsset {
                        path: directory.join(&asset.name),
                        name: asset.name.clone(),
                    })
                    .collect();
                result.artifacts_dir = Some(directory.to_string_lossy().into_owned());
            }
            Err(error) => {
                result.output.push_str(&format!(
                    "\n[archivo] no se pudo guardar en MlaGIT/: {}\n",
                    error.message
                ));
            }
        }

        result.artifacts = stored
            .iter()
            .map(|asset| asset.path.to_string_lossy().into_owned())
            .collect();

        let json = serde_json::to_string(&stored)?;
        state.db.with(|conn| {
            crate::db::queries::set_setting(conn, &artifacts_key(&project_id), &json)
        })?;
    }
    Ok(result)
}

fn with_config_override(command: &str, relative_path: &str) -> String {
    if command.trim_start().starts_with("cargo ") {
        format!("{command} --config {relative_path}")
    } else {
        format!("{command} -- --config {relative_path}")
    }
}

fn valid_tag(version: &str) -> AppResult<String> {
    let tag = version.trim().to_string();
    if tag.is_empty()
        || !tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    {
        return Err(AppError::new(
            ErrorCode::Config,
            "versión inválida: usa solo letras, números, punto, guion o +",
        ));
    }
    Ok(tag)
}

fn release_assets_for(
    state: &AppState,
    project_id: &str,
    tag: &str,
) -> AppResult<(BuildInfo, Vec<ReleaseAsset>)> {    let (project_path, info) = build_info(state, project_id)?;
    let signing = signing_configured(state, project_id)?;
    let stored = state.db.with(|conn| {
        crate::db::queries::get_setting(conn, &artifacts_key(project_id))
    })?;

    // An archived build for this exact tag wins over the artifacts stored
    // for the latest build, so an old compilation can be published again.
    let archived = publish::archived_release_assets(Path::new(&project_path), tag);
    let assets = if !archived.is_empty() {
        archived
    } else {
        stored
            .and_then(|raw| serde_json::from_str::<Vec<ReleaseAsset>>(&raw).ok())
            .map(|assets| {
                assets
                    .into_iter()
                    .filter(|asset| asset.path.exists())
                    .collect::<Vec<_>>()
            })
            .filter(|assets| !assets.is_empty())
            .unwrap_or_else(|| {
                publish::release_assets(
                    Path::new(&project_path),
                    &info.kind,
                    Some(tag),
                    signing,
                )
            })
    };

    Ok((info, assets))
}

/// Commits every pending change before creating the release. Conflicts block
/// the publish with a clear error instead of leaving a partial commit.
fn auto_commit_before_release(
    state: &AppState,
    project_id: &str,
    tag: &str,
) -> AppResult<()> {
    let service = state.git_service();
    service.with_repo(project_id, |repo, _| {
        let label = if tag.starts_with('v') {
            tag.to_string()
        } else {
            format!("v{tag}")
        };
        crate::git::commit::commit_all(
            repo,
            &format!("chore(release): {label}"),
        )?;
        Ok(())
    })
}

#[tauri::command]
#[specta::specta]
pub fn publish_set_signing(
    state: State<'_, AppState>,
    project_id: String,
    key: String,
    password: Option<String>,
) -> AppResult<()> {
    let key = key.trim();
    if key.is_empty() {
        return Err(AppError::new(
            ErrorCode::Config,
            "la clave de firma no puede estar vacía",
        ));
    }

    state.secrets.set(&signing_key(&project_id), key)?;
    match password.filter(|value| !value.is_empty()) {
        Some(password) => state
            .secrets
            .set(&signing_password(&project_id), &password)?,
        None => state
            .secrets
            .delete(&signing_password(&project_id))?,
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn publish_clear_signing(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<()> {
    state.secrets.delete(&signing_key(&project_id))?;
    state.secrets.delete(&signing_password(&project_id))?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn publish_import_signing(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    password: Option<String>,
) -> AppResult<()> {
    let content = std::fs::read_to_string(&path).map_err(|error| {
        AppError::new(ErrorCode::Io, "no se pudo leer la clave")
            .with_details(error.to_string())
    })?;
    crate::publish::validate_signing_key(&content)?;

    state.secrets.set(&signing_key(&project_id), content.trim())?;
    match password.filter(|value| !value.is_empty()) {
        Some(password) => state
            .secrets
            .set(&signing_password(&project_id), &password)?,
        None => state
            .secrets
            .delete(&signing_password(&project_id))?,
    }
    Ok(())
}

/// Generates a new updater key, stores it in the keychain and rewrites the
/// project's `pubkey`. Existing installs must be updated manually once.
#[tauri::command]
#[specta::specta]
pub async fn publish_generate_signing(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<GeneratedSigning> {
    let (path, info) = build_info(&state, &project_id)?;
    if info.kind != "tauri" {
        return Err(AppError::new(
            ErrorCode::Config,
            "solo los proyectos Tauri usan clave de firma",
        ));
    }

    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let relative = format!("src-tauri/target/mlagit-signing-{stamp}.key");
    let command = format!(
        "npx --no-install tauri signer generate -w {relative} --force --ci"
    );
    let project_path = std::path::PathBuf::from(&path);
    let temp_key = project_path.join(&relative);
    let temp_public = temp_key.with_extension("key.pub");
    let result = blocking(move || {
        crate::publish::run(&project_path, &command, &[])
    })
    .await?;

    if !result.success {
        let _ = std::fs::remove_file(&temp_key);
        let _ = std::fs::remove_file(&temp_public);
        return Err(AppError::new(
            ErrorCode::Config,
            "no se pudo generar la clave de firma",
        )
        .with_details(result.output));
    }

    let key_path = crate::publish::new_signing_key_path(Path::new(&path))?;
    if let Some(parent) = key_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(&temp_key, &key_path)?;
    std::fs::copy(&temp_public, key_path.with_extension("key.pub"))?;
    let _ = std::fs::remove_file(&temp_key);
    let _ = std::fs::remove_file(&temp_public);

    let private = std::fs::read_to_string(&key_path)?;
    crate::publish::validate_signing_key(&private)?;
    state
        .secrets
        .set(&signing_key(&project_id), private.trim())?;
    state.secrets.delete(&signing_password(&project_id))?;

    let public_path = key_path.with_extension("key.pub");
    let public_key = std::fs::read_to_string(&public_path)?.trim().to_string();
    let config_path = crate::publish::write_public_key(Path::new(&path), &public_key)?;

    Ok(GeneratedSigning {
        path: key_path.to_string_lossy().into_owned(),
        public_key,
        config_path: config_path.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
#[specta::specta]
pub fn publish_release_preview(
    state: State<'_, AppState>,
    project_id: String,
    version: String,
) -> AppResult<ReleasePreview> {
    let tag = valid_tag(&version)?;
    let (info, assets) = release_assets_for(&state, &project_id, &tag)?;
    let project = state.git_service().project(&project_id)?;
    let owner = project.github_owner.ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "el proyecto no está vinculado a un repositorio de GitHub",
        )
    })?;
    let repo = project
        .github_repo
        .ok_or_else(|| AppError::new(ErrorCode::Config, "el proyecto no tiene repositorio"))?;

    let mut files: Vec<ReleaseFilePreview> = assets
        .iter()
        .map(|asset| ReleaseFilePreview {
            name: asset.name.clone(),
            size: std::fs::metadata(&asset.path)
                .ok()
                .and_then(|meta| u32::try_from(meta.len()).ok()),
            generated: false,
        })
        .collect();

    let mobile = matches!(
        info.kind.as_str(),
        "capacitor" | "expo" | "react-native" | "flutter"
    );
    let includes_manifest =
        mobile || publish::latest_manifest(&tag, &owner, &repo, &assets).is_some();
    if includes_manifest {
        files.push(ReleaseFilePreview {
            name: "latest.json".to_string(),
            size: None,
            generated: true,
        });
    }

    Ok(ReleasePreview { tag, files })
}

#[tauri::command]
#[specta::specta]
pub async fn publish_release(
    state: State<'_, AppState>,
    project_id: String,
    version: String,
) -> AppResult<PublishedRelease> {
    let tag = valid_tag(&version)?;
    let (info, assets) = release_assets_for(&state, &project_id, &tag)?;
    // Re-publishing an older archived build must not stamp the current
    // working tree with that old version's release commit.
    let clean_tag = tag.trim_start_matches('v');
    let is_old_archived = info
        .last_compiled_version
        .as_deref()
        .map(|value| value.trim_start_matches('v') != clean_tag)
        .unwrap_or(false)
        && info
            .compiled_versions
            .iter()
            .any(|build| build.version.trim_start_matches('v') == clean_tag);
    if !is_old_archived {
        auto_commit_before_release(&state, &project_id, &tag)?;
    }

    let target = state
        .git_service()
        .with_repo(&project_id, |repo, _| {
            crate::git::service::head_branch_name(repo)
        })?
        .filter(|branch| !branch.is_empty());

    let mobile = matches!(
        info.kind.as_str(),
        "capacitor" | "expo" | "react-native" | "flutter"
    );

    state
        .github_service()
        .publish_release_with_assets(
            &project_id,
            &tag,
            &tag,
            target.as_deref(),
            &assets,
            mobile,
        )
        .await
}
