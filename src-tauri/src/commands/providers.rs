use tauri::State;

use crate::commands::AppState;
use crate::domain::deploy::{DeployCard, DetectedCredential, ProviderHealth, ProviderInfo};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;
use crate::domain::publish::ProviderDeployResult;
use crate::secrets::cli_import;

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
pub fn providers_detect() -> Vec<DetectedCredential> {
    ProviderId::ALL
        .iter()
        .filter_map(|id| {
            cli_import::provider(*id).map(|secret| DetectedCredential {
                provider: *id,
                source: secret.source.to_string(),
                masked: cli_import::mask(&secret.token),
            })
        })
        .collect()
}

#[tauri::command]
#[specta::specta]
pub async fn providers_import_detected(
    state: State<'_, AppState>,
    provider_id: String,
) -> AppResult<ProviderHealth> {
    let id = parse_provider(&provider_id)?;
    state.provider_service().import_detected(id).await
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

#[tauri::command]
#[specta::specta]
pub async fn providers_deploy_history(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<DeployCard>> {
    state.provider_service().deploy_history(&project_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn providers_deploy(
    state: State<'_, AppState>,
    project_id: String,
    provider_id: String,
) -> AppResult<ProviderDeployResult> {
    let id = parse_provider(&provider_id)?;
    let service = state.provider_service();
    crate::commands::operations::run(
        &project_id,
        crate::commands::operations::OperationKind::TriggerDeploy,
        service.deploy(&project_id, id),
    ).await
}

#[tauri::command]
#[specta::specta]
pub async fn providers_cancel_deployment(
    state: State<'_, AppState>,
    project_id: String,
    provider_id: String,
    deployment_id: String,
) -> AppResult<()> {
    state.provider_service().cancel_deployment(&project_id, parse_provider(&provider_id)?, &deployment_id).await
}
