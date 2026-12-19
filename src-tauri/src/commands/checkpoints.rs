use std::path::Path;

use tauri::State;

use crate::commands::{AppState, blocking};
use crate::domain::error::AppResult;
use crate::git::checkpoints::{self, WebCheckpoint};
use crate::git::service::open_repo;

#[tauri::command]
#[specta::specta]
pub async fn web_checkpoints_list(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<WebCheckpoint>> {
    let path = state.git_service().project(&project_id)?.path;
    blocking(move || checkpoints::list(&open_repo(Path::new(&path))?)).await
}

#[tauri::command]
#[specta::specta]
pub async fn web_checkpoint_save(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<WebCheckpoint> {
    let path = state.git_service().project(&project_id)?.path;
    blocking(move || checkpoints::save(&open_repo(Path::new(&path))?)).await
}

#[tauri::command]
#[specta::specta]
pub async fn web_checkpoint_restore(
    state: State<'_, AppState>,
    project_id: String,
    checkpoint_id: String,
) -> AppResult<()> {
    let path = state.git_service().project(&project_id)?.path;
    blocking(move || checkpoints::restore(&open_repo(Path::new(&path))?, &checkpoint_id)).await
}
