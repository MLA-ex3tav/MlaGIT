use std::path::Path;

use tauri::{AppHandle, Emitter, State};

use crate::commands::{blocking, AppState};
use crate::db::queries::list_provider_links;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;
use crate::domain::publish::{BuildInfo, EnvSessionStatus};
use crate::env::{cleanup, dependencies, runner};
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
pub async fn env_run(
    state: State<'_, AppState>,
    project_id: String,
    action: String,
) -> AppResult<EnvSessionStatus> {
    let (path, info) = project_build_info(&state, &project_id)?;
    let id = project_id.clone();
    blocking(move || runner::start(&id, Path::new(&path), &info.environment, &action)).await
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

#[tauri::command]
#[specta::specta]
pub async fn env_dependencies(
    state: State<'_, AppState>,
    project_id: String,
    check_updates: bool,
) -> AppResult<dependencies::DependencyReport> {
    let project = state.git_service().project(&project_id)?;
    dependencies::inspect(Path::new(&project.path), check_updates).await
}

#[tauri::command]
#[specta::specta]
pub async fn env_update_dependency(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    package_name: String,
    target: String,
    change_range: bool,
) -> AppResult<dependencies::DependencyReport> {
    let project = state.git_service().project(&project_id)?;
    if runner::status(&project_id)?.running {
        return Err(AppError::new(ErrorCode::Config, "Detén la sesión del proyecto antes de actualizar dependencias."));
    }
    let emitter = app.clone();
    dependencies::update(
        Path::new(&project.path),
        &project_id,
        &package_name,
        &target,
        change_range,
        move |progress| {
            let _ = emitter.emit(dependencies::PROGRESS_EVENT, &progress);
        },
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn env_update_dependencies(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<dependencies::DependencyReport> {
    let project = state.git_service().project(&project_id)?;
    if runner::status(&project_id)?.running {
        return Err(AppError::new(ErrorCode::Config, "Detén la sesión del proyecto antes de actualizar dependencias."));
    }
    let emitter = app.clone();
    dependencies::update_all(Path::new(&project.path), &project_id, move |progress| {
        let _ = emitter.emit(dependencies::PROGRESS_EVENT, &progress);
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn env_cleanup_scan(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<cleanup::CleanupReport> {
    let project = state.git_service().project(&project_id)?;
    let path = project.path;
    blocking(move || cleanup::scan(Path::new(&path))).await
}

#[tauri::command]
#[specta::specta]
pub async fn env_cleanup_run(
    state: State<'_, AppState>,
    project_id: String,
    item_ids: Vec<String>,
) -> AppResult<cleanup::CleanupResult> {
    let project = state.git_service().project(&project_id)?;
    if runner::status(&project_id)?.running {
        return Err(AppError::new(
            ErrorCode::Config,
            "Detén la sesión de Testear del proyecto antes de limpiar archivos o cachés.",
        ));
    }
    let path = project.path;
    blocking(move || cleanup::run(Path::new(&path), &item_ids)).await
}
