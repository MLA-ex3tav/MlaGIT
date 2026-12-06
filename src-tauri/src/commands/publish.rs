use std::path::Path;

use tauri::State;

use crate::commands::{blocking, AppState};
use crate::db::queries::list_provider_links;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::github_api::ReleaseInfo;
use crate::domain::provider::ProviderId;
use crate::domain::publish::{BuildInfo, BuildResult};
use crate::publish;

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

#[tauri::command]
#[specta::specta]
pub async fn publish_info(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<BuildInfo> {
    let (_, info) = build_info(&state, &project_id)?;
    Ok(info)
}

#[tauri::command]
#[specta::specta]
pub async fn publish_build(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<BuildResult> {
    let (path, info) = build_info(&state, &project_id)?;
    let command = info.build_command.ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "no se detectó un comando de compilación para este proyecto",
        )
    })?;

    blocking(move || publish::run(Path::new(&path), &command)).await
}

#[tauri::command]
#[specta::specta]
pub async fn publish_release(
    state: State<'_, AppState>,
    project_id: String,
    version: String,
) -> AppResult<ReleaseInfo> {
    let version = version.trim().trim_start_matches('v').to_string();
    if version.is_empty()
        || !version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    {
        return Err(AppError::new(
            ErrorCode::Config,
            "versión inválida: usa solo letras, números, punto, guion o +",
        ));
    }

    let tag = format!("v{version}");

    let target = state
        .git_service()
        .with_repo(&project_id, |repo, _| {
            crate::git::service::head_branch_name(repo)
        })?
        .filter(|branch| !branch.is_empty());

    state
        .github_service()
        .publish_release(&project_id, &tag, &tag, target.as_deref())
        .await
}
