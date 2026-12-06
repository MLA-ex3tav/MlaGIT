use tauri::State;

use crate::commands::AppState;
use crate::domain::deploy::{DeployCard, ProviderHealth, ProviderInfo};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;

fn parse_provider(id: &str) -> AppResult<ProviderId> {
    id.parse::<ProviderId>()
        .map_err(|_| AppError::new(ErrorCode::Config, "proveedor desconocido"))
}

#[tauri::command]
#[specta::specta]
pub fn providers_list(state: State<'_, AppState>) -> AppResult<Vec<ProviderInfo>> {
    state.provider_service().list()
}

#[tauri::command]
#[specta::specta]
pub async fn providers_set_token(
    state: State<'_, AppState>,
    provider_id: String,
    token: String,
) -> AppResult<ProviderHealth> {
    let id = parse_provider(&provider_id)?;
    state.provider_service().set_token(id, &token).await
}

#[tauri::command]
#[specta::specta]
pub async fn providers_test(
    state: State<'_, AppState>,
    provider_id: String,
) -> AppResult<ProviderHealth> {
    let id = parse_provider(&provider_id)?;
    state.provider_service().test(id).await
}

#[tauri::command]
#[specta::specta]
pub fn providers_clear_token(
    state: State<'_, AppState>,
    provider_id: String,
) -> AppResult<()> {
    let id = parse_provider(&provider_id)?;
    state.provider_service().clear_token(id)
}

#[tauri::command]
#[specta::specta]
pub async fn providers_deploys(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<DeployCard>> {
    state.provider_service().deploys(&project_id).await
}
