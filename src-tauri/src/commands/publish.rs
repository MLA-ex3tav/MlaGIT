use std::path::Path;

use tauri::State;

use crate::commands::{blocking, AppState};
use crate::db::queries::list_provider_links;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::github_api::ReleaseInfo;
use crate::domain::provider::ProviderId;
use crate::domain::publish::{BuildInfo, BuildResult, LastVersion};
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

fn signing_key(project_id: &str) -> String {
    format!("build/{project_id}/tauri-signing-key")
}

fn signing_password(project_id: &str) -> String {
    format!("build/{project_id}/tauri-signing-password")
}

fn signing_configured(state: &AppState, project_id: &str) -> AppResult<bool> {
    if std::env::var("TAURI_SIGNING_PRIVATE_KEY").is_ok() {
        return Ok(true);
    }
    Ok(state.secrets.get(&signing_key(project_id))?.is_some())
}

#[tauri::command]
#[specta::specta]
pub async fn publish_info(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<BuildInfo> {
    let (_, mut info) = build_info(&state, &project_id)?;
    info.signing_configured = signing_configured(&state, &project_id)?;
    Ok(info)
}

#[tauri::command]
#[specta::specta]
pub async fn publish_last_version(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<LastVersion> {
    let project = state.git_service().project(&project_id)?;

    if let Ok(releases) = state.github_service().releases(&project_id).await {
        if let Some(release) = releases.into_iter().next() {
            return Ok(LastVersion {
                version: Some(release.tag),
                source: Some("GitHub".to_string()),
                url: Some(release.url),
            });
        }
    }

    let version = publish::latest_local_version(Path::new(&project.path));
    Ok(LastVersion {
        source: version.as_ref().map(|_| "tag local".to_string()),
        version,
        url: None,
    })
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

    let mut envs: Vec<(String, String)> = Vec::new();
    if info.requires_signing {
        match state.secrets.get(&signing_key(&project_id))? {
            Some(key) => {
                envs.push(("TAURI_SIGNING_PRIVATE_KEY".to_string(), key));
                if let Some(password) = state.secrets.get(&signing_password(&project_id))? {
                    if !password.is_empty() {
                        envs.push((
                            "TAURI_SIGNING_PRIVATE_KEY_PASSWORD".to_string(),
                            password,
                        ));
                    }
                }
            }
            None if std::env::var("TAURI_SIGNING_PRIVATE_KEY").is_err() => {
                return Err(AppError::new(
                    ErrorCode::Config,
                    "este proyecto firma actualizaciones: pega la clave privada de Tauri en Publicar",
                ));
            }
            None => {}
        }
    }

    blocking(move || publish::run(Path::new(&path), &command, &envs)).await
}

#[tauri::command]
#[specta::specta]
pub fn publish_set_signing(
    state: State<'_, AppState>,
    project_id: String,
    key: String,
    password: Option<String>,
) -> AppResult<()> {
    let key = key.trim();
    if key.is_empty() {
        return Err(AppError::new(
            ErrorCode::Config,
            "la clave de firma no puede estar vacía",
        ));
    }

    state.secrets.set(&signing_key(&project_id), key)?;
    match password.filter(|value| !value.is_empty()) {
        Some(password) => state
            .secrets
            .set(&signing_password(&project_id), &password)?,
        None => state
            .secrets
            .delete(&signing_password(&project_id))?,
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn publish_clear_signing(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<()> {
    state.secrets.delete(&signing_key(&project_id))?;
    state.secrets.delete(&signing_password(&project_id))?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn publish_release(
    state: State<'_, AppState>,
    project_id: String,
    version: String,
) -> AppResult<ReleaseInfo> {
    let tag = version.trim().to_string();
    if tag.is_empty()
        || !tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    {
        return Err(AppError::new(
            ErrorCode::Config,
            "versión inválida: usa solo letras, números, punto, guion o +",
        ));
    }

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
