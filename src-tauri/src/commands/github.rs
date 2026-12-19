use tauri::{AppHandle, Emitter, State};

use crate::commands::AppState;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::project::Project;
use crate::domain::github_api::{
    CreatePullRequest, CreateRelease, DetectedGithubToken, DeviceCode, DevicePoll,
    GithubConnection, PullRequestDetail, PullRequestSummary, RateLimit, ReleaseInfo, WorkflowRun,
};
use crate::secrets::{cli_import, GITHUB_LOGIN, GITHUB_PAT};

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

fn device_poll(
    status: &str,
    connection: Option<GithubConnection>,
    error: Option<String>,
) -> DevicePoll {
    DevicePoll {
        status: status.to_string(),
        connection,
        error,
    }
}

#[tauri::command]
#[specta::specta]
pub async fn github_device_start(client_id: String) -> AppResult<DeviceCode> {
    crate::github::oauth::start(&client_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn github_device_poll(
    app: AppHandle,
    state: State<'_, AppState>,
    client_id: String,
    device_code: String,
) -> AppResult<DevicePoll> {
    use crate::github::oauth::TokenPoll;

    match crate::github::oauth::poll(&client_id, &device_code).await? {
        TokenPoll::Pending => Ok(device_poll("pending", None, None)),
        TokenPoll::SlowDown => Ok(device_poll("slow_down", None, None)),
        TokenPoll::Expired => Ok(device_poll(
            "expired",
            None,
            Some("el código de GitHub expiró; vuelve a iniciar el login".to_string()),
        )),
        TokenPoll::Denied => Ok(device_poll(
            "denied",
            None,
            Some("autorización cancelada en GitHub".to_string()),
        )),
        TokenPoll::Error(message) => Ok(device_poll("error", None, Some(message))),
        TokenPoll::Complete(token) => {
            let (account, allowlist) =
                crate::github::connect(state.secrets.as_ref(), &state.github, &token).await?;
            state.save_allowlist(&allowlist.owners)?;
            let _ = app.emit("github://connected", &allowlist.owners);
            Ok(device_poll(
                "complete",
                Some(GithubConnection {
                    login: account.login,
                    owners: allowlist.owners,
                }),
                None,
            ))
        }
    }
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
pub async fn github_create_repo_for_project(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    is_private: bool,
) -> AppResult<Project> {
    let service = state.github_service();
    let created = service.create_repository(&name, is_private).await?;
    let pat = state.secrets.get(GITHUB_PAT)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::AuthMissing,
            "conecta tu cuenta de GitHub en Ajustes para crear el repositorio",
        )
    })?;
    let id = project_id.clone();
    let row = crate::commands::blocking(move || {
        service.attach_new_repository(&id, &created, &pat)
    })
    .await?;
    let project = crate::commands::project_dto(&row);
    let _ = app.emit("project://touched", &project.id);
    Ok(project)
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
