use std::path::Path;

use tauri::State;

use crate::commands::{blocking, AppState};
use crate::db::queries::list_provider_links;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::github_api::PublishedRelease;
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

fn artifacts_key(project_id: &str) -> String {
    format!("build/{project_id}/artifacts")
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
    let mut command = info.build_command.ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "no se detectó un comando de compilación para este proyecto",
        )
    })?;

    let mut envs: Vec<(String, String)> = Vec::new();
    let mut override_path = None;
    let mut signing_used = false;

    if info.requires_signing {
        let stored_key = state.secrets.get(&signing_key(&project_id))?;
        let env_key = std::env::var("TAURI_SIGNING_PRIVATE_KEY").ok();

        match stored_key.or(env_key) {
            Some(key) => {
                signing_used = true;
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
            None => {
                // No key: build installers without updater signing instead of
                // blocking the GitHub release.
                let relative = "src-tauri/target/mlagit-nosign.json";
                let override_file = std::path::Path::new(&path).join(relative);
                if let Some(parent) = override_file.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(
                    &override_file,
                    r#"{"bundle":{"createUpdaterArtifacts":false}}"#,
                )?;
                command = with_config_override(&command, relative);
                override_path = Some(override_file);
            }
        }
    }

    let project_path = std::path::PathBuf::from(&path);
    let cleanup = override_path.clone();
    let result = blocking(move || publish::run(Path::new(&path), &command, &envs)).await;

    if let Some(cleanup) = cleanup {
        let _ = std::fs::remove_file(cleanup);
    }

    let mut result = result?;
    if result.success {
        result.artifacts = publish::find_artifacts(
            &project_path,
            info.version.as_deref(),
            signing_used,
        )
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();

        let json = serde_json::to_string(&result.artifacts)?;
        state
            .db
            .with(|conn| {
                crate::db::queries::set_setting(
                    conn,
                    &artifacts_key(&project_id),
                    &json,
                )
            })?;

        match crate::publish::archive_artifacts(
            &project_path,
            info.version.as_deref(),
            &result.artifacts,
            &result.output,
        ) {
            Ok(directory) => {
                result.artifacts_dir = Some(directory.to_string_lossy().into_owned());
            }
            Err(error) => {
                result.output.push_str(&format!(
                    "\n[archivo] no se pudo guardar en MlaGIT/: {}\n",
                    error.message
                ));
            }
        }
    }
    Ok(result)
}

fn with_config_override(command: &str, relative_path: &str) -> String {
    if command.trim_start().starts_with("cargo ") {
        format!("{command} --config {relative_path}")
    } else {
        format!("{command} -- --config {relative_path}")
    }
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
) -> AppResult<PublishedRelease> {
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

    let project = state.git_service().project(&project_id)?;
    let signing = signing_configured(&state, &project_id)?;

    let stored = state.db.with(|conn| {
        crate::db::queries::get_setting(conn, &artifacts_key(&project_id))
    })?;
    let artifacts: Vec<std::path::PathBuf> = stored
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .map(|paths| {
            paths
                .into_iter()
                .map(std::path::PathBuf::from)
                .filter(|path| path.exists())
                .collect()
        })
        .filter(|paths: &Vec<std::path::PathBuf>| !paths.is_empty())
        .unwrap_or_else(|| {
            publish::find_artifacts(
                Path::new(&project.path),
                Some(&tag),
                signing,
            )
        });

    let target = state
        .git_service()
        .with_repo(&project_id, |repo, _| {
            crate::git::service::head_branch_name(repo)
        })?
        .filter(|branch| !branch.is_empty());

    state
        .github_service()
        .publish_release_with_assets(
            &project_id,
            &tag,
            &tag,
            target.as_deref(),
            &artifacts,
        )
        .await
}
