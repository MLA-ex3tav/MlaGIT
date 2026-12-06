use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::commands::AppState;
use crate::domain::error::AppResult;
use crate::secrets::{GITHUB_LOGIN, GITHUB_PAT};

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
