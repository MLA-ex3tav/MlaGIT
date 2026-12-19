use std::path::Path;

use tauri::State;

use crate::commands::{blocking, AppState};
use crate::db::queries::list_provider_links;
use crate::domain::error::AppResult;
use crate::domain::provider::ProviderId;
use crate::domain::publish::{BuildInfo, WirelessQrPairing, WirelessQrPoll, WirelessStatus};
use crate::publish;

fn project_build_info(state: &AppState, project_id: &str) -> AppResult<(String, BuildInfo)> {
    let project = state.git_service().project(project_id)?;
    let links = state.db.with(|conn| list_provider_links(conn, project_id))?;
    let providers: Vec<ProviderId> = links
        .iter()
        .filter_map(|link| link.provider_id.parse::<ProviderId>().ok())
        .collect();
    let info = publish::detect(Path::new(&project.path), &providers);
    Ok((project.path, info))
}

#[tauri::command]
#[specta::specta]
pub async fn wireless_status(project_id: String) -> AppResult<WirelessStatus> {
    blocking(move || crate::env::wireless::status(&project_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn wireless_pair(
    project_id: String,
    address: String,
    code: String,
) -> AppResult<WirelessStatus> {
    blocking(move || crate::env::wireless::pair(&project_id, &address, &code)).await
}

#[tauri::command]
#[specta::specta]
pub async fn wireless_connect(project_id: String, address: String) -> AppResult<WirelessStatus> {
    blocking(move || crate::env::wireless::connect(&project_id, &address)).await
}

#[tauri::command]
#[specta::specta]
pub async fn wireless_disconnect(
    project_id: String,
    serial: String,
) -> AppResult<WirelessStatus> {
    blocking(move || crate::env::wireless::disconnect(&project_id, &serial)).await
}

#[tauri::command]
#[specta::specta]
pub async fn wireless_run(
    state: State<'_, AppState>,
    project_id: String,
    serial: Option<String>,
) -> AppResult<WirelessStatus> {
    let (path, info) = project_build_info(&state, &project_id)?;
    let id = project_id.clone();
    blocking(move || {
        crate::env::wireless::start(&id, Path::new(&path), &info, serial.as_deref())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn wireless_stop(project_id: String) -> AppResult<WirelessStatus> {
    blocking(move || crate::env::wireless::stop(&project_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn wireless_qr_start() -> AppResult<WirelessQrPairing> {
    blocking(crate::env::wireless::qr_start).await
}

#[tauri::command]
#[specta::specta]
pub async fn wireless_qr_poll(project_id: String) -> AppResult<WirelessQrPoll> {
    blocking(move || crate::env::wireless::qr_poll(&project_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn wireless_qr_cancel() -> AppResult<()> {
    blocking(crate::env::wireless::qr_cancel).await
}
