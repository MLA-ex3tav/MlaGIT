use std::path::Path;

use tauri::State;

use crate::commands::AppState;
use crate::db::queries::list_provider_links;
use crate::domain::error::AppResult;
use crate::domain::provider::ProviderId;
use crate::domain::publish::{BuildInfo, EnvSessionStatus};
use crate::env::runner;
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
pub fn env_status(project_id: String) -> AppResult<EnvSessionStatus> {
    runner::status(&project_id)
}

#[tauri::command]
#[specta::specta]
pub fn env_run(
    state: State<'_, AppState>,
    project_id: String,
    action: String,
) -> AppResult<EnvSessionStatus> {
    let (path, info) = project_build_info(&state, &project_id)?;
    runner::start(&project_id, Path::new(&path), &info.environment, &action)
}

#[tauri::command]
#[specta::specta]
pub fn env_stop(project_id: String) -> AppResult<bool> {
    runner::stop(&project_id)
}

#[tauri::command]
#[specta::specta]
pub fn env_log(
    state: State<'_, AppState>,
    project_id: String,
    action: String,
) -> AppResult<String> {
    let project = state.git_service().project(&project_id)?;
    runner::read_log(Path::new(&project.path), &action)
}
