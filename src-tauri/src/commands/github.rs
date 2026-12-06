use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::commands::AppState;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::github_api::{
    CreatePullRequest, CreateRelease, DetectedGithubToken, PullRequestDetail, PullRequestSummary,
    RateLimit, ReleaseInfo, WorkflowRun,
};
use crate::secrets::{cli_import, GITHUB_LOGIN, GITHUB_PAT};

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GithubConnection {
    pub login: String,
    pub owners: Vec<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn github_connect(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
) -> AppResult<GithubConnection> {
    let (account, allowlist) =
        crate::github::connect(state.secrets.as_ref(), &state.github, &token).await?;
    state.save_allowlist(&allowlist.owners)?;
    let _ = app.emit("github://connected", &allowlist.owners);
    Ok(GithubConnection {
        login: account.login,
        owners: allowlist.owners,
    })
}

#[tauri::command]
#[specta::specta]
pub fn github_connection(state: State<'_, AppState>) -> AppResult<Option<GithubConnection>> {
    let Some(login) = state.secrets.get(GITHUB_LOGIN)? else {
        return Ok(None);
    };
    Ok(Some(GithubConnection {
        login,
        owners: state.allowlist(),
    }))
}

#[tauri::command]
#[specta::specta]
pub fn github_allowlist(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    Ok(state.allowlist())
}

#[tauri::command]
#[specta::specta]
pub fn github_disconnect(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    state.secrets.delete(GITHUB_PAT)?;
    state.secrets.delete(GITHUB_LOGIN)?;
    state.save_allowlist(&[])?;
    let _ = app.emit("github://disconnected", ());
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn github_pulls(
    state: State<'_, AppState>,
    project_id: String,
    status: String,
) -> AppResult<Vec<PullRequestSummary>> {
    state.github_service().pulls(&project_id, &status).await
}

#[tauri::command]
#[specta::specta]
pub async fn github_pull_detail(
    state: State<'_, AppState>,
    project_id: String,
    number: u32,
) -> AppResult<PullRequestDetail> {
    state.github_service().pull_detail(&project_id, number).await
}

#[tauri::command]
#[specta::specta]
pub async fn github_create_pull(
    state: State<'_, AppState>,
    project_id: String,
    input: CreatePullRequest,
) -> AppResult<PullRequestSummary> {
    state.github_service().create_pull(&project_id, &input).await
}

#[tauri::command]
#[specta::specta]
pub async fn github_actions(
    state: State<'_, AppState>,
    project_id: String,
    limit: Option<u32>,
) -> AppResult<Vec<WorkflowRun>> {
    state
        .github_service()
        .actions(&project_id, limit.unwrap_or(10))
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn github_releases(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<ReleaseInfo>> {
    state.github_service().releases(&project_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn github_create_release(
    state: State<'_, AppState>,
    project_id: String,
    input: CreateRelease,
) -> AppResult<ReleaseInfo> {
    state
        .github_service()
        .create_release(&project_id, &input)
        .await
}

#[tauri::command]
#[specta::specta]
pub fn github_rate_limit(state: State<'_, AppState>) -> Option<RateLimit> {
    state.github.rate_limit()
}

#[tauri::command]
#[specta::specta]
pub fn github_detect_cli() -> Option<DetectedGithubToken> {
    cli_import::github().map(|secret| DetectedGithubToken {
        source: secret.source.to_string(),
        masked: cli_import::mask(&secret.token),
    })
}

#[tauri::command]
#[specta::specta]
pub async fn github_import_cli(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<GithubConnection> {
    let secret = cli_import::github().ok_or_else(|| {
        AppError::new(
            ErrorCode::AuthMissing,
            "no se encontró un token de GitHub CLI",
        )
    })?;

    let (account, allowlist) =
        crate::github::connect(state.secrets.as_ref(), &state.github, &secret.token).await?;
    state.save_allowlist(&allowlist.owners)?;
    let _ = app.emit("github://connected", &allowlist.owners);

    Ok(GithubConnection {
        login: account.login,
        owners: allowlist.owners,
    })
}
