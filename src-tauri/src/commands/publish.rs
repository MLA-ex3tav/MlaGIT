use std::net::ToSocketAddrs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{blocking, AppState};
use crate::db::queries::list_provider_links;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::github_api::PublishedRelease;
use crate::domain::provider::ProviderId;
use crate::domain::publish::{
    BuildInfo, BuildResult, DevStatus, EnvSessionStatus, GeneratedSigning, LastVersion,
    PublishProgress, ReleaseAsset, ReleaseFilePreview, ReleasePreview, UpdateSimulation,
    WebPreview,
};

pub const PUBLISH_PROGRESS_EVENT: &str = "publish://progress";

#[tauri::command]
#[specta::specta]
pub async fn preview_clear_cache(app: AppHandle, label: String) -> AppResult<()> {
    let view = app
        .get_webview(&label)
        .filter(|_| label.starts_with("web-preview-"))
        .ok_or_else(|| AppError::new(ErrorCode::Config, "Visor web no válido"))?;
    #[cfg(not(windows))]
    {
        let _ = view;
        Err(AppError::new(ErrorCode::Config, "Limpieza disponible solo en Windows"))
    }
    #[cfg(windows)]
    {
        use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
        use windows::core::HSTRING;

        let failed = || AppError::new(ErrorCode::Config, "No se pudo limpiar el visor web");
        let url = view.url().map_err(|_| failed())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(failed());
        }
        // WebView2 comparte la caché HTTP. Limitar cookies y Cache Storage
        // al origen mostrado, sin borrar el almacenamiento local de MlaGIT.
        let params = serde_json::json!({
            "origin": url.origin().ascii_serialization(),
            "storageTypes": "cookies,cache_storage"
        });
        for (method, args) in [
            ("Network.clearBrowserCache", "{}".to_owned()),
            ("Storage.clearDataForOrigin", params.to_string()),
        ] {
            let (tx, rx) = tokio::sync::oneshot::channel();
            view.with_webview(move |platform| unsafe {
                let Ok(core) = platform.controller().CoreWebView2() else { return };
                let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                    move |status, _| {
                        let _ = tx.send(status.is_ok());
                        Ok(())
                    },
                ));
                // Si falla el inicio, al soltar el handler se cancela el receptor.
                let _ = core.CallDevToolsProtocolMethod(
                    &HSTRING::from(method), &HSTRING::from(args), &handler,
                );
            }).map_err(|_| failed())?;
            if !matches!(tokio::time::timeout(Duration::from_secs(10), rx).await, Ok(Ok(true))) {
                return Err(failed());
            }
        }
        view.reload().map_err(|_| AppError::new(ErrorCode::Config, "Datos borrados. Recarga el visor."))
    }
}

fn emit_publish_progress(
    app: &AppHandle,
    project_id: &str,
    kind: &str,
    percent: u8,
    stage: &str,
    detail: Option<&str>,
) {
    let _ = app.emit(
        PUBLISH_PROGRESS_EVENT,
        &PublishProgress {
            project_id: project_id.to_string(),
            kind: kind.to_string(),
            percent,
            stage: stage.to_string(),
            detail: detail.map(str::to_string),
        },
    );
}
use crate::env::runner;
use crate::publish;

fn to_dev_status(session: EnvSessionStatus) -> DevStatus {
    DevStatus {
        running: session.running,
        pid: session.pid,
        log_path: session.log_path,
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
    if info.requires_signing {
        info.signing_configured = signing_configured(&state, &project_id)?;
    }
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

    // Si el proyecto está vinculado a GitHub, la versión publicada es solo la
    // que existe como release en ese repositorio. Un tag local no cuenta como
    // publicado: en un repositorio recién creado (o vacío) debe poder publicarse.
    if project.github_owner.is_some() && project.github_repo.is_some() {
        if let Ok(releases) = state.github_service().releases(&project_id).await {
            if let Some(release) = releases.into_iter().next() {
                return Ok(LastVersion {
                    version: Some(release.tag),
                    source: Some("GitHub".to_string()),
                    url: Some(release.url),
                });
            }
        }
        return Ok(LastVersion {
            version: None,
            source: Some("GitHub".to_string()),
            url: None,
        });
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
    Ok(to_dev_status(runner::status(&project_id)?))
}

#[tauri::command]
#[specta::specta]
pub async fn publish_dev_run(
    state: State<'_, AppState>,
    project_id: String,
    kind: Option<String>,
) -> AppResult<DevStatus> {
    let project = state.git_service().project(&project_id)?;
    let links = state.db.with(|conn| list_provider_links(conn, &project_id))?;
    let providers: Vec<ProviderId> = links
        .iter()
        .filter_map(|link| link.provider_id.parse::<ProviderId>().ok())
        .collect();
    let path = project.path;
    let id = project_id.clone();
    let session = blocking(move || {
        let mut info = publish::detect(Path::new(&path), &providers);
        publish::apply_target(&mut info, kind.as_deref())?;
        runner::start(&id, Path::new(&path), &info.environment, "dev")
    })
    .await?;
    Ok(to_dev_status(session))
}

#[tauri::command]
#[specta::specta]
pub fn publish_dev_stop(project_id: String) -> AppResult<bool> {
    runner::stop(&project_id)
}

#[tauri::command]
#[specta::specta]
pub async fn publish_web_preview(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<WebPreview> {
    let project = state.git_service().project(&project_id)?;
    let links = state.db.with(|conn| list_provider_links(conn, &project_id))?;
    let providers: Vec<ProviderId> = links
        .iter()
        .filter_map(|link| link.provider_id.parse::<ProviderId>().ok())
        .collect();
    let path = project.path;
    let path_for_detect = path.clone();
    let info = blocking(move || Ok(publish::detect(Path::new(&path_for_detect), &providers))).await?;
    let active = runner::status(&project_id)?;
    let mut url = if active.running {
        active
            .port
            .map(|port| format!("http://localhost:{port}"))
            .or_else(|| info.dev_url.clone())
    } else {
        info.dev_url.clone()
    }
    .ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "no se detectó la URL del servidor de desarrollo",
        )
    })?;

    if !dev_url_reachable(&url).await {
        let mut started_here = false;
        if !active.running {
            let id = project_id.clone();
            let env = info.environment.clone();
            let started = blocking(move || {
                runner::start(&id, Path::new(&path), &env, "dev")
            })
            .await?;
            started_here = true;
            if let Some(port) = started.port {
                url = format!("http://localhost:{port}");
            }
        }

        wait_for_dev_url(&url, started_here.then_some(project_id.as_str())).await;
    }
    tauri::Url::parse(&url).map_err(|error| {
        AppError::new(ErrorCode::Config, "URL de vista previa inválida")
            .with_details(error.to_string())
    })?;
    Ok(WebPreview { url })
}

/// Injected into the preview page in mobile mode: hides the native cursor,
/// renders a Chrome-DevTools-style translucent touch circle centered on the
/// pointer, and enables touch-like drag-to-scroll.
/// Idempotent per document; paired with [`TOUCH_CURSOR_REMOVE_SCRIPT`].
pub const TOUCH_CURSOR_SCRIPT: &str = r##"
(() => {
  const install = () => {
    const root = document.documentElement;
    if (!root || root.dataset.mlagitTouchCursor === '1') return;
    root.dataset.mlagitTouchCursor = '1';

    const style = document.createElement('style');
    style.id = 'mlagit-touch-cursor-style';
    style.textContent =
      'html.mlagit-touch-cursor, html.mlagit-touch-cursor * { cursor: none !important;' +
      ' -webkit-user-select: none !important; user-select: none !important;' +
      ' -webkit-touch-callout: none !important; }' +
      'html.mlagit-touch-cursor input, html.mlagit-touch-cursor textarea,' +
      ' html.mlagit-touch-cursor [contenteditable=""], html.mlagit-touch-cursor [contenteditable="true"]' +
      ' { -webkit-user-select: text !important; user-select: text !important; }' +
      'html.mlagit-touch-scrolling, html.mlagit-touch-scrolling * { scroll-behavior: auto !important; }';
    (document.head || root).appendChild(style);
    root.classList.add('mlagit-touch-cursor');

    const wrapper = document.createElement('div');
    wrapper.id = 'mlagit-touch-dot';
    wrapper.setAttribute('aria-hidden', 'true');
    wrapper.style.cssText =
      'position:fixed;left:0;top:0;width:28px;height:28px;margin:-14px 0 0 -14px;' +
      'z-index:2147483647;pointer-events:none;user-select:none;display:none;' +
      'will-change:transform;';

    const circle = document.createElement('div');
    circle.style.cssText =
      'width:100%;height:100%;border-radius:9999px;box-sizing:border-box;' +
      'background:rgba(110,110,110,0.34);border:1.5px solid rgba(255,255,255,0.65);' +
      'box-shadow:0 0 0 1px rgba(0,0,0,0.24),0 2px 6px rgba(0,0,0,0.16);' +
      'transition:transform 90ms ease-out,background-color 90ms ease-out,border-color 90ms ease-out;';
    wrapper.appendChild(circle);
    (document.body || root).appendChild(wrapper);

    const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const scrollRegex = /(auto|scroll|overlay)/;
    let down = false;
    let dragging = false;
    let suppressClick = false;
    let suppressTimer = 0;
    let startX = 0;
    let startY = 0;
    let lastX = 0;
    let lastY = 0;
    let dragOriginEl = null;
    let samples = [];
    let momentumRaf = 0;

    const stopMomentum = () => {
      if (momentumRaf) {
        cancelAnimationFrame(momentumRaf);
        momentumRaf = 0;
      }
      if (!dragging) {
        root.classList.remove('mlagit-touch-scrolling');
      }
    };

    const setPressed = (pressed) => {
      circle.style.backgroundColor = pressed ? 'rgba(72,72,72,0.52)' : 'rgba(110,110,110,0.34)';
      circle.style.borderColor = pressed ? 'rgba(255,255,255,0.88)' : 'rgba(255,255,255,0.65)';
      circle.style.transform = pressed && !reduceMotion ? 'scale(0.84)' : 'scale(1)';
    };

    const place = (x, y) => {
      wrapper.style.transform = 'translate3d(' + x + 'px,' + y + 'px,0)';
    };

    const scrollAxis = (startEl, axis, delta) => {
      if (!delta) return 0;
      let remaining = delta;
      let moved = 0;
      let el = startEl instanceof Element ? startEl : null;
      const docScroller = document.scrollingElement || root;

      while (el && el !== document.body && el !== root && el !== docScroller) {
        const cs = window.getComputedStyle(el);
        const overflow = axis === 'y' ? cs.overflowY : cs.overflowX;
        if (scrollRegex.test(overflow)) {
          if (axis === 'y' && el.scrollHeight > el.clientHeight + 1) {
            const before = el.scrollTop;
            el.scrollTop = before + remaining;
            const consumed = el.scrollTop - before;
            moved += consumed;
            remaining -= consumed;
          } else if (axis === 'x' && el.scrollWidth > el.clientWidth + 1) {
            const before = el.scrollLeft;
            el.scrollLeft = before + remaining;
            const consumed = el.scrollLeft - before;
            moved += consumed;
            remaining -= consumed;
          }
          if (Math.abs(remaining) < 0.5) return moved;
        }
        el = el.parentElement;
      }

      if (axis === 'y') {
        const before = window.scrollY;
        window.scrollBy({ top: remaining, left: 0, behavior: 'instant' });
        moved += window.scrollY - before;
      } else {
        const before = window.scrollX;
        window.scrollBy({ left: remaining, top: 0, behavior: 'instant' });
        moved += window.scrollX - before;
      }
      return moved;
    };

    const startMomentum = (targetEl, vx, vy) => {
      stopMomentum();
      if (reduceMotion) return;
      const speed = Math.hypot(vx, vy);
      if (speed < 0.12) return;

      const maxSpeed = 4.5;
      if (speed > maxSpeed) {
        const scale = maxSpeed / speed;
        vx *= scale;
        vy *= scale;
      }

      root.classList.add('mlagit-touch-scrolling');
      let prevTime = performance.now();

      const step = (now) => {
        const dt = Math.min(32, Math.max(1, now - prevTime));
        prevTime = now;

        const movedX = Math.abs(vx) > 0.02 ? scrollAxis(targetEl, 'x', -vx * dt) : 0;
        const movedY = Math.abs(vy) > 0.02 ? scrollAxis(targetEl, 'y', -vy * dt) : 0;
        if (movedX === 0) vx = 0;
        if (movedY === 0) vy = 0;

        const decay = Math.pow(0.945, dt / 16.67);
        vx *= decay;
        vy *= decay;

        if (Math.hypot(vx, vy) < 0.035) {
          momentumRaf = 0;
          root.classList.remove('mlagit-touch-scrolling');
          return;
        }
        momentumRaf = requestAnimationFrame(step);
      };

      momentumRaf = requestAnimationFrame(step);
    };

    const ignoreDragTarget = (target) => {
      if (!(target instanceof Element)) return false;
      return Boolean(target.closest('input[type="range"], select'));
    };

    const isEditable = (target) => {
      if (!(target instanceof Element)) return false;
      return Boolean(
        target.closest(
          'input, textarea, [contenteditable=""], [contenteditable="true"]',
        ),
      );
    };

    const onMove = (event) => {
      wrapper.style.display = 'block';
      place(event.clientX, event.clientY);

      if (!down) return;
      if ((event.buttons & 1) === 0) {
        onUp(event);
        return;
      }

      const now = performance.now();
      const dx = event.clientX - lastX;
      const dy = event.clientY - lastY;
      lastX = event.clientX;
      lastY = event.clientY;

      if (!dragging) {
        if (Math.hypot(event.clientX - startX, event.clientY - startY) <= 3) return;
        dragging = true;
        root.classList.add('mlagit-touch-dragging', 'mlagit-touch-scrolling');
        window.getSelection?.()?.removeAllRanges?.();
      }

      samples.push({ t: now, dx, dy });
      while (samples.length > 1 && now - samples[0].t > 95) {
        samples.shift();
      }

      scrollAxis(dragOriginEl, 'y', -dy);
      scrollAxis(dragOriginEl, 'x', -dx);
    };

    const onDown = (event) => {
      wrapper.style.display = 'block';
      place(event.clientX, event.clientY);
      stopMomentum();
      if (event.button !== 0) return;
      setPressed(true);
      if (!isEditable(event.target)) {
        window.getSelection?.()?.removeAllRanges?.();
      }
      if (ignoreDragTarget(event.target)) return;
      down = true;
      dragging = false;
      startX = event.clientX;
      startY = event.clientY;
      lastX = event.clientX;
      lastY = event.clientY;
      dragOriginEl = event.target instanceof Element ? event.target : null;
      samples = [];
    };

    const onUp = (event) => {
      const wasDragging = dragging;
      const origin = dragOriginEl;
      let vx = 0;
      let vy = 0;

      if (wasDragging && samples.length > 0) {
        const now = performance.now();
        const recent = samples.filter((s) => now - s.t <= 90);
        if (recent.length > 0) {
          const span = Math.max(16, now - recent[0].t);
          let sumX = 0;
          let sumY = 0;
          for (const s of recent) {
            sumX += s.dx;
            sumY += s.dy;
          }
          vx = sumX / span;
          vy = sumY / span;
        }
      }

      if (wasDragging) {
        suppressClick = true;
        clearTimeout(suppressTimer);
        suppressTimer = window.setTimeout(() => {
          suppressClick = false;
        }, 60);
      }
      down = false;
      dragging = false;
      dragOriginEl = null;
      samples = [];
      root.classList.remove('mlagit-touch-dragging', 'mlagit-touch-scrolling');
      setPressed(false);
      if (typeof event?.clientX === 'number') {
        place(event.clientX, event.clientY);
      }
      if (wasDragging) {
        startMomentum(origin, vx, vy);
      }
    };

    const onClick = (event) => {
      if (!suppressClick) return;
      suppressClick = false;
      clearTimeout(suppressTimer);
      event.preventDefault();
      event.stopPropagation();
    };

    const onDragStart = (event) => {
      event.preventDefault();
    };

    // Never let a drag start a text selection (unless typing in a field).
    const onSelectStart = (event) => {
      if (!isEditable(event.target)) event.preventDefault();
    };

    const onLeave = (event) => {
      // `mouseleave` also fires (captured) when leaving any child element, so
      // only hide the dot when the pointer really leaves the document, and
      // never cancel an active drag from it.
      if (down) return;
      const target = event?.target;
      if (target && target !== document.documentElement && target !== document.body) {
        return;
      }
      wrapper.style.display = 'none';
    };

    const onBlur = () => {
      if (down) onUp();
      wrapper.style.display = 'none';
    };

    window.addEventListener('pointermove', onMove, true);
    window.addEventListener('pointerdown', onDown, true);
    window.addEventListener('pointerup', onUp, true);
    window.addEventListener('pointercancel', onUp, true);
    window.addEventListener('wheel', stopMomentum, { passive: true });
    window.addEventListener('click', onClick, true);
    window.addEventListener('dragstart', onDragStart, true);
    document.addEventListener('selectstart', onSelectStart, true);
    document.addEventListener('mouseleave', onLeave, true);
    window.addEventListener('blur', onBlur);

    window.__mlagitTouchCursorCleanup = () => {
      stopMomentum();
      clearTimeout(suppressTimer);
      window.removeEventListener('pointermove', onMove, true);
      window.removeEventListener('pointerdown', onDown, true);
      window.removeEventListener('pointerup', onUp, true);
      window.removeEventListener('pointercancel', onUp, true);
      window.removeEventListener('wheel', stopMomentum);
      window.removeEventListener('click', onClick, true);
      window.removeEventListener('dragstart', onDragStart, true);
      document.removeEventListener('selectstart', onSelectStart, true);
      document.removeEventListener('mouseleave', onLeave, true);
      window.removeEventListener('blur', onBlur);
      wrapper.remove();
      style.remove();
      root.classList.remove('mlagit-touch-cursor', 'mlagit-touch-dragging', 'mlagit-touch-scrolling');
      delete root.dataset.mlagitTouchCursor;
      delete window.__mlagitTouchCursorCleanup;
    };
  };

  if (document.body) install();
  else document.addEventListener('DOMContentLoaded', install, { once: true });
})();
"##;

pub const TOUCH_CURSOR_REMOVE_SCRIPT: &str = "window.__mlagitTouchCursorCleanup?.();";

/// Turns the simulated-finger cursor on/off in the preview webview. Only ever
/// evaluates the fixed scripts above, never caller-provided JavaScript.
#[tauri::command]
#[specta::specta]
pub fn preview_touch_cursor(
    app: AppHandle,
    state: State<'_, AppState>,
    label: String,
    enabled: bool,
) -> AppResult<()> {
    if !label.starts_with("web-preview-") {
        return Err(AppError::new(
            ErrorCode::Config,
            "visor web no válido",
        ));
    }
    state.preview_mobile.store(enabled, Ordering::SeqCst);
    if let Some(webview) = app.get_webview(&label) {
        let script = if enabled {
            TOUCH_CURSOR_SCRIPT
        } else {
            TOUCH_CURSOR_REMOVE_SCRIPT
        };
        webview.eval(script).map_err(|error| {
            AppError::new(ErrorCode::Internal, "no se pudo aplicar el cursor táctil")
                .with_details(error.to_string())
        })?;
    }
    Ok(())
}

/// Recorta las esquinas de la ventana nativa del visor (WebView2) para que se
/// vea redondeado en modo móvil. `radius` va en píxeles físicos; 0 quita el
/// recorte (modo escritorio).
#[tauri::command]
#[specta::specta]
pub fn preview_round_corners(
    app: AppHandle,
    label: String,
    radius: u32,
    menu: Option<[i32; 4]>,
) -> AppResult<()> {
    if !label.starts_with("web-preview-") {
        return Err(AppError::new(ErrorCode::Config, "visor web no válido"));
    }
    let Some(webview) = app.get_webview(&label) else {
        return Ok(());
    };
    let radius = radius.min(160);
    webview
        .with_webview(move |platform| {
            #[cfg(windows)]
            {
                use windows::Win32::Foundation::{HWND, RECT};
                use windows::Win32::Graphics::Gdi::{
                    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF,
                };
                use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

                let mut hwnd = HWND::default();
                let controller = platform.controller();
                if unsafe { controller.ParentWindow(&mut hwnd) }.is_err()
                    || hwnd.0.is_null()
                {
                    return;
                }
                unsafe {
                    if radius == 0 && menu.is_none() {
                        let _ = SetWindowRgn(hwnd, None, true);
                        return;
                    }
                    let mut rect = RECT::default();
                    if GetClientRect(hwnd, &mut rect).is_err() {
                        return;
                    }
                    let width = rect.right - rect.left;
                    let height = rect.bottom - rect.top;
                    if width <= 0 || height <= 0 {
                        return;
                    }
                    let diameter = (radius as i32 * 2).min(width).min(height);
                    let region = if radius == 0 {
                        CreateRectRgn(0, 0, width, height)
                    } else {
                        CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter)
                    };
                    if region.is_invalid() {
                        return;
                    }
                    // El WebView2 está encima del DOM. Dejar visible solo el área
                    // del menú sin ocultar, mover ni redimensionar la página.
                    if let Some([left, top, right, bottom]) = menu {
                        let cutout = CreateRectRgn(left, top, right, bottom);
                        if !cutout.is_invalid() {
                            CombineRgn(Some(region), Some(region), Some(cutout), RGN_DIFF);
                            let _ = DeleteObject(cutout.into());
                        }
                    }
                    if SetWindowRgn(hwnd, Some(region), true) == 0 {
                        let _ = DeleteObject(region.into());
                    }
                }
            }
            #[cfg(not(windows))]
            {
                let _ = (platform, radius, menu);
            }
        })
        .map_err(|error| {
            AppError::new(
                ErrorCode::Internal,
                "no se pudieron redondear las esquinas del visor",
            )
            .with_details(error.to_string())
        })
}

async fn dev_url_reachable(url: &str) -> bool {
    let Ok(parsed) = tauri::Url::parse(url) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let (Some(host), Some(port)) = (parsed.host_str(), parsed.port_or_known_default()) else {
        return false;
    };
    let mut addrs: Vec<std::net::SocketAddr> = if host.eq_ignore_ascii_case("localhost") {
        // Try IPv4 loopback first to avoid Windows' ~300ms IPv6 [::1] connect delay.
        vec![
            std::net::SocketAddr::from(([127, 0, 0, 1], port)),
            std::net::SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], port)),
        ]
    } else {
        match (host, port).to_socket_addrs() {
            Ok(iter) => iter.collect(),
            Err(_) => return false,
        }
    };
    addrs.sort_by_key(|addr| if addr.is_ipv4() { 0 } else { 1 });

    for addr in addrs {
        if matches!(
            tokio::time::timeout(
                Duration::from_millis(120),
                tokio::net::TcpStream::connect(addr),
            )
            .await,
            Ok(Ok(_))
        ) {
            return true;
        }
    }
    false
}

/// Polls the dev server until it accepts connections, aborting early if the
/// spawned dev process exits before listening.
async fn wait_for_dev_url(url: &str, project_id: Option<&str>) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < deadline {
        if dev_url_reachable(url).await {
            return;
        }
        if let Some(id) = project_id {
            if matches!(runner::status(id), Ok(status) if !status.running) {
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
}

#[tauri::command]
#[specta::specta]
pub async fn publish_build(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    version: Option<String>,
    kind: Option<String>,
) -> AppResult<BuildResult> {
    emit_publish_progress(
        &app,
        &project_id,
        "build",
        4,
        "Preparando versión y entorno…",
        None,
    );
    let (path, mut info) = build_info(&state, &project_id)?;
    publish::apply_target(&mut info, kind.as_deref())?;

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

    let mut envs: Vec<(String, String)> = runner::build_env_vars(&info.environment, None);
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
    let environment = info.environment.clone();
    let progress_app = app.clone();
    let progress_project = project_id.clone();
    let result = blocking(move || {
        // Automatic preparation: install missing/stale dependencies first.
        emit_publish_progress(
            &progress_app,
            &progress_project,
            "build",
            10,
            "Verificando dependencias…",
            None,
        );
        let installed = runner::ensure_dependencies(Path::new(&path), &environment)?;
        let app_for_build = progress_app.clone();
        let proj_for_build = progress_project.clone();
        let mut built = publish::run_with_progress(
            Path::new(&path),
            &command,
            &envs,
            move |percent, stage, detail| {
                emit_publish_progress(
                    &app_for_build,
                    &proj_for_build,
                    "build",
                    percent,
                    stage,
                    detail,
                );
            },
        )?;
        if let Some(note) = installed {
            built.output = format!("{note}\n{}", built.output);
        }
        Ok(built)
    })
    .await;

    if let Some(cleanup) = cleanup {
        let _ = std::fs::remove_file(cleanup);
    }

    let mut result = result?;
    let env_note = runner::record_build_log(
        &project_path,
        &info.environment,
        &result.command,
        &result.output,
    );
    if let Some(note) = version_note {
        result.output = format!("{env_note}\n{note}\n{}", result.output);
    } else {
        result.output = format!("{env_note}\n{}", result.output);
    }
    if result.success {
        emit_publish_progress(
            &app,
            &project_id,
            "build",
            95,
            "Archivando instaladores…",
            None,
        );
        let assets = publish::release_assets(
            &project_path,
            &info.kind,
            info.version.as_deref(),
            signing_used,
        );
        let mut stored = assets.clone();

        match crate::publish::archive_artifacts_for(
            &project_path,
            info.version.as_deref(),
            Some(&info.kind),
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
        emit_publish_progress(&app, &project_id, "build", 100, "Compilación lista", None);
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
    kind: Option<&str>,
) -> AppResult<(BuildInfo, Vec<ReleaseAsset>)> {
    let (project_path, mut info) = build_info(state, project_id)?;
    publish::apply_target(&mut info, kind)?;
    let signing = signing_configured(state, project_id)?;
    let stored = state.db.with(|conn| {
        crate::db::queries::get_setting(conn, &artifacts_key(project_id))
    })?;

    // An archived build for this exact tag wins over the artifacts stored
    // for the latest build, so an old compilation can be published again.
    let archived = publish::archived_release_assets_for(
        Path::new(&project_path),
        tag,
        Some(&info.kind),
    );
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
    kind: Option<String>,
) -> AppResult<ReleasePreview> {
    let tag = valid_tag(&version)?;
    let (info, assets) = release_assets_for(&state, &project_id, &tag, kind.as_deref())?;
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
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    version: String,
    kind: Option<String>,
) -> AppResult<PublishedRelease> {
    crate::commands::operations::run(
        &project_id,
        crate::commands::operations::OperationKind::UploadRelease,
        publish_release_inner(&app, &state, &project_id, &version, kind),
    ).await
}

async fn publish_release_inner(
    app: &AppHandle,
    state: &AppState,
    project_id: &str,
    version: &str,
    kind: Option<String>,
) -> AppResult<PublishedRelease> {
    emit_publish_progress(
        app,
        project_id,
        "release",
        5,
        "Preparando archivos de release…",
        None,
    );
    let tag = valid_tag(version)?;
    let (info, assets) = release_assets_for(state, project_id, &tag, kind.as_deref())?;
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
        emit_publish_progress(
            app,
            project_id,
            "release",
            14,
            "Creando commit de release…",
            Some(&tag),
        );
        auto_commit_before_release(state, project_id, &tag)?;
    }

    let target = state
        .git_service()
        .with_repo(project_id, |repo, _| {
            crate::git::service::head_branch_name(repo)
        })?
        .filter(|branch| !branch.is_empty());

    let mobile = matches!(
        info.kind.as_str(),
        "capacitor" | "expo" | "react-native" | "flutter"
    );

    let progress_app = app.clone();
    let progress_project = project_id.to_string();
    state
        .github_service()
        .publish_release_with_assets_progress(
            project_id,
            &tag,
            &tag,
            target.as_deref(),
            &assets,
            mobile,
            move |percent, stage, detail| {
                emit_publish_progress(
                    &progress_app,
                    &progress_project,
                    "release",
                    percent,
                    stage,
                    detail,
                );
            },
        )
        .await
}
