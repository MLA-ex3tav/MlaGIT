use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::commands::{blocking, project_dto, AppState};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::project::Project;
use crate::providers::Detection;

#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectAdded {
    pub project: Project,
    pub detections: Vec<Detection>,
}

/// Logo found inside a project, already encoded as a `data:` URL.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLogo {
    pub project_id: String,
    pub data_url: String,
}

#[tauri::command]
#[specta::specta]
pub async fn projects_list(state: State<'_, AppState>) -> AppResult<Vec<Project>> {
    let service = state.service();
    let rows = blocking(move || service.list()).await?;
    Ok(rows.iter().map(project_dto).collect())
}

#[tauri::command]
#[specta::specta]
pub async fn projects_add_local(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    init: bool,
) -> AppResult<ProjectAdded> {
    let service = state.service();
    let (row, detections) =
        blocking(move || service.add_local(Path::new(&path), init)).await?;
    let project = project_dto(&row);
    {
        let db = state.db.clone();
        let secrets = state.secrets.clone();
        let vault_dir = state.vault_dir.clone();
        let pid = project.id.clone();
        let root = std::path::PathBuf::from(&project.path);
        tokio::task::spawn_blocking(move || {
            let svc = crate::vault::VaultService::new(&db, secrets.as_ref(), vault_dir);
            let _ = svc.sync(&pid, &root);
        });
    }
    let _ = app.emit("project://added", &project);
    Ok(ProjectAdded {
        project,
        detections,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn projects_clone(
    app: AppHandle,
    state: State<'_, AppState>,
    repo_full_name: String,
    dest: String,
) -> AppResult<ProjectAdded> {
    let service = state.service();
    let (row, detections) =
        blocking(move || service.clone_from_github(&repo_full_name, Path::new(&dest))).await?;
    let project = project_dto(&row);
    {
        let db = state.db.clone();
        let secrets = state.secrets.clone();
        let vault_dir = state.vault_dir.clone();
        let pid = project.id.clone();
        let root = std::path::PathBuf::from(&project.path);
        tokio::task::spawn_blocking(move || {
            let svc = crate::vault::VaultService::new(&db, secrets.as_ref(), vault_dir);
            let _ = svc.sync(&pid, &root);
        });
    }
    let _ = app.emit("project://added", &project);
    Ok(ProjectAdded {
        project,
        detections,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn projects_detections(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<Detection>> {
    let service = state.service();
    blocking(move || service.detections(&project_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn projects_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<()> {
    let service = state.service();
    let id = project_id.clone();
    let vault_project_dir = state.vault_dir.join(&project_id);
    blocking(move || service.remove(&project_id)).await?;
    let _ = std::fs::remove_dir_all(vault_project_dir);
    let _ = app.emit("project://removed", &id);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn projects_touch(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<()> {
    let service = state.service();
    let id = project_id.clone();
    blocking(move || service.touch(&project_id)).await?;
    let _ = app.emit("project://touched", &id);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn projects_relocate_missing(
    app: AppHandle,
    state: State<'_, AppState>,
    project_ids: Vec<String>,
) -> AppResult<Vec<Project>> {
    let service = state.service();
    let rows = blocking(move || service.relocate_missing(&project_ids)).await?;
    let moved: Vec<Project> = rows.iter().map(project_dto).collect();
    for project in &moved {
        let _ = app.emit("project://touched", &project.id);
    }
    Ok(moved)
}

#[tauri::command]
#[specta::specta]
pub async fn projects_logos(state: State<'_, AppState>) -> AppResult<Vec<ProjectLogo>> {
    let service = state.service();
    blocking(move || {
        let rows = service.list()?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let data_url = row
                    .icon_path
                    .as_deref()
                    .and_then(|path| crate::projects::icon_file_data_url(Path::new(path)))
                    .or_else(|| crate::projects::logo_data_url(Path::new(&row.path)))?;
                Some(ProjectLogo {
                    project_id: row.id,
                    data_url,
                })
            })
            .collect())
    })
    .await
}

/// Sets a hand-picked icon for a project, or clears it with `path: null` to
/// fall back to the logo detected inside the project folder.
#[tauri::command]
#[specta::specta]
pub async fn projects_set_icon(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    path: Option<String>,
) -> AppResult<Project> {
    let service = state.service();
    let row =
        blocking(move || service.set_icon(&project_id, path.as_deref().map(Path::new))).await?;
    let project = project_dto(&row);
    let _ = app.emit("project://touched", &project.id);
    Ok(project)
}

/// Opens a folder that lives inside the registered project. The plugin's
/// `open_path` command is scope-bound, so the check happens here instead:
/// only canonical paths under the project root may be opened.
#[tauri::command]
#[specta::specta]
pub async fn open_project_path(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> AppResult<()> {
    let project = state.git_service().project(&project_id)?;
    let root = crate::git::canonical_project_path(Path::new(&project.path))?;
    let target = crate::git::canonical_project_path(Path::new(&path))?;
    if !target.starts_with(&root) {
        return Err(AppError::new(
            ErrorCode::Config,
            "la ruta está fuera del proyecto",
        ));
    }

    blocking(move || {
        tauri_plugin_opener::open_path(&target, None::<&str>).map_err(|error| {
            AppError::new(ErrorCode::Io, "no se pudo abrir la carpeta")
                .with_details(error.to_string())
        })
    })
    .await
}
