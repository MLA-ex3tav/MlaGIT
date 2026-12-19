use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use crate::db::queries::{
    clear_provider_auth, list_provider_links, list_providers, update_provider_auth,
    update_provider_link_target, upsert_deploy_status,
};
use crate::db::{Db, now_iso};
use crate::domain::deploy::{DeployCard, DeployState, ProviderHealth, ProviderInfo};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;
use crate::domain::publish::ProviderDeployResult;
use crate::projects::ProjectRepo;
use crate::secrets::SecretStore;

use super::api::{ProviderLink as ApiLink, ProviderProject, provider_for};

pub fn token_key(id: ProviderId) -> String {
    format!("{}/token", id.as_str())
}

#[derive(Clone)]
pub struct ProviderService {
    db: Db,
    repo: ProjectRepo,
    secrets: Arc<dyn SecretStore>,
    http: reqwest::Client,
}

struct DeploymentContext {
    project: ProviderProject,
    source_dir: std::path::PathBuf,
    link: ApiLink,
    panel_url: Option<String>,
    token: String,
    config: Value,
}

impl ProviderService {
    pub fn new(db: Db, repo: ProjectRepo, secrets: Arc<dyn SecretStore>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            db,
            repo,
            secrets,
            http,
        }
    }

    pub fn list(&self) -> AppResult<Vec<ProviderInfo>> {
        let rows = self.db.with(|conn| list_providers(conn))?;
        let mut infos = Vec::new();

        for id in ProviderId::ALL {
            let Some(row) = rows.iter().find(|row| row.id == id.as_str()) else {
                continue;
            };
            infos.push(ProviderInfo {
                id,
                display_name: id.display_name().to_string(),
                enabled: row.enabled,
                has_token: self.secrets.get(&token_key(id)).ok().flatten().is_some(),
                account_label: row.account_label.clone(),
            });
        }

        Ok(infos)
    }

    pub async fn set_token(&self, id: ProviderId, token: &str) -> AppResult<ProviderHealth> {
        let provider = provider_for(id).ok_or_else(unsupported)?;
        let token = token.trim();
        if token.is_empty() {
            return Err(AppError::new(
                ErrorCode::Config,
                "el token no puede estar vacío",
            ));
        }

        let account = provider.verify(&self.http, token).await?;
        let key = token_key(id);
        self.secrets.set(&key, token)?;
        let config = account.config.as_ref().map(Value::to_string);

        self.db.with(|conn| {
            update_provider_auth(
                conn,
                id.as_str(),
                true,
                Some(&key),
                Some(&account.label),
                config.as_deref(),
            )
        })?;

        Ok(ProviderHealth {
            ok: true,
            account_label: Some(account.label),
            message: Some("conectado".to_string()),
        })
    }

    pub fn clear_token(&self, id: ProviderId) -> AppResult<()> {
        self.secrets.delete(&token_key(id))?;
        self.db.with(|conn| clear_provider_auth(conn, id.as_str()))
    }

    /// Reads a token from the official CLI config and connects it. The token
    /// never crosses the frontend boundary.
    pub async fn import_detected(&self, id: ProviderId) -> AppResult<ProviderHealth> {
        let secret = crate::secrets::cli_import::provider(id).ok_or_else(|| {
            AppError::new(
                ErrorCode::NotFound,
                "no se encontró un token de ese proveedor en las CLIs instaladas",
            )
        })?;
        self.set_token(id, &secret.token).await
    }

    pub async fn test(&self, id: ProviderId) -> AppResult<ProviderHealth> {
        let provider = provider_for(id).ok_or_else(unsupported)?;
        let Some(token) = self.secrets.get(&token_key(id))? else {
            return Ok(ProviderHealth {
                ok: false,
                account_label: None,
                message: Some("no hay token configurado".to_string()),
            });
        };

        match provider.verify(&self.http, &token).await {
            Ok(account) => Ok(ProviderHealth {
                ok: true,
                account_label: Some(account.label),
                message: Some("conexión correcta".to_string()),
            }),
            Err(error) => Ok(ProviderHealth {
                ok: false,
                account_label: None,
                message: Some(error.message),
            }),
        }
    }

    pub async fn deploys(&self, project_id: &str) -> AppResult<Vec<DeployCard>> {
        self.deploy_cards(project_id, None).await
    }

    pub async fn deploy_history(&self, project_id: &str) -> AppResult<Vec<DeployCard>> {
        let mut cards = self.deploy_cards(project_id, Some(3)).await?;
        cards.sort_by_cached_key(|card| {
            std::cmp::Reverse(
                card.created_at
                    .as_deref()
                    .and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok()),
            )
        });
        let mut seen = 0;
        cards.retain(|card| {
            if !card.configured || card.error.is_some() {
                return true;
            }
            seen += 1;
            seen <= 3
        });
        Ok(cards)
    }

    async fn deploy_cards(
        &self,
        project_id: &str,
        history_limit: Option<usize>,
    ) -> AppResult<Vec<DeployCard>> {
        let project = self
            .repo
            .find(project_id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))?;
        let links = self.db.with(|conn| list_provider_links(conn, project_id))?;
        let providers = self.db.with(|conn| list_providers(conn))?;

        let project_ctx = ProviderProject {
            name: project.name.clone(),
            owner: project.github_owner.clone(),
            repo: project.github_repo.clone(),
        };

        let mut cards = Vec::new();
        for link in links {
            let Ok(provider_id) = link.provider_id.parse::<ProviderId>() else {
                continue;
            };
            if history_limit.is_some()
                && !matches!(
                    provider_id,
                    ProviderId::Vercel | ProviderId::Netlify | ProviderId::Cloudflare
                )
            {
                continue;
            }
            let Some(provider) = provider_for(provider_id) else {
                continue;
            };
            let token = self.secrets.get(&token_key(provider_id))?;

            let config = providers
                .iter()
                .find(|row| row.id == provider_id.as_str())
                .and_then(|row| row.config_json.as_deref())
                .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                .unwrap_or(Value::Null);
            let config = project_provider_config(provider_id, &project.path, config);

            let Some(token) = token else {
                cards.push(DeployCard {
                    provider: provider_id,
                    external_label: link.external_label.clone(),
                    web_url: link.web_url.clone(),
                    state: DeployState::Unknown,
                    deploy_url: None,
                    cancel_id: None,
                    commit_sha: None,
                    commit_message: None,
                    created_at: None,
                    checked_at: None,
                    configured: false,
                    error: None,
                });
                continue;
            };

            let api_link = ApiLink {
                external_id: link.external_id.clone(),
                external_label: link.external_label.clone(),
            };

            match provider
                .resolve(&self.http, &token, &project_ctx, &api_link, &config)
                .await
            {
                Ok(target) => {
                    if let Some(limit) = history_limit {
                        match provider.history(&self.http, &token, &target, limit).await {
                            Ok(snapshots) => {
                                cards.extend(snapshots.into_iter().map(|snapshot| DeployCard {
                                    provider: provider_id,
                                    external_label: Some(target.label.clone()),
                                    web_url: Some(target.web_url.clone()),
                                    state: snapshot.state,
                                    deploy_url: snapshot.deploy_url,
                                    cancel_id: snapshot.cancel_id,
                                    commit_sha: snapshot.commit_sha,
                                    commit_message: snapshot.commit_message,
                                    created_at: snapshot.created_at,
                                    checked_at: None,
                                    configured: true,
                                    error: None,
                                }))
                            }
                            Err(error) => cards.push(error_card(
                                provider_id,
                                Some(target.label),
                                Some(target.web_url),
                                error,
                            )),
                        }
                        continue;
                    }
                    self.db.with(|conn| {
                        update_provider_link_target(
                            conn,
                            &link.id,
                            &target.id,
                            &target.label,
                            &target.web_url,
                        )
                    })?;

                    match provider.status(&self.http, &token, &target, &config).await {
                        Ok(snapshot) => {
                            let checked_at = now_iso();
                            self.db.with(|conn| {
                                upsert_deploy_status(
                                    conn,
                                    &link.id,
                                    snapshot.state.as_str(),
                                    snapshot.deploy_url.as_deref(),
                                    snapshot.commit_sha.as_deref(),
                                    snapshot.commit_message.as_deref(),
                                    snapshot.created_at.as_deref(),
                                    &checked_at,
                                )
                            })?;

                            cards.push(DeployCard {
                                provider: provider_id,
                                external_label: Some(target.label),
                                web_url: Some(target.web_url),
                                state: snapshot.state,
                                deploy_url: snapshot.deploy_url,
                                cancel_id: snapshot.cancel_id,
                                commit_sha: snapshot.commit_sha,
                                commit_message: snapshot.commit_message,
                                created_at: snapshot.created_at,
                                checked_at: Some(checked_at),
                                configured: true,
                                error: None,
                            });
                        }
                        Err(error) => cards.push(error_card(
                            provider_id,
                            Some(target.label),
                            Some(target.web_url),
                            error,
                        )),
                    }
                }
                Err(error) => cards.push(error_card(
                    provider_id,
                    link.external_label.clone(),
                    link.web_url.clone(),
                    error,
                )),
            }
        }

        Ok(cards)
    }

    pub async fn production_env_keys(
        &self,
        project_id: &str,
    ) -> AppResult<Vec<(ProviderId, AppResult<Vec<String>>)>> {
        let project = self
            .repo
            .find(project_id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))?;
        let links = self.db.with(|conn| list_provider_links(conn, project_id))?;
        let providers = self.db.with(|conn| list_providers(conn))?;
        let project_ctx = ProviderProject {
            name: project.name,
            owner: project.github_owner,
            repo: project.github_repo,
        };
        let mut results = Vec::new();
        for link in links {
            let Ok(id @ (ProviderId::Vercel | ProviderId::Netlify | ProviderId::Cloudflare)) =
                link.provider_id.parse::<ProviderId>()
            else {
                continue;
            };
            let result = async {
                let provider = provider_for(id).ok_or_else(unsupported)?;
                let token = self.secrets.get(&token_key(id))?.ok_or_else(|| {
                    AppError::new(
                        ErrorCode::AuthMissing,
                        "configura el token del proveedor en Ajustes",
                    )
                })?;
                let config = providers
                    .iter()
                    .find(|row| row.id == id.as_str())
                    .and_then(|row| row.config_json.as_deref())
                    .and_then(|raw| serde_json::from_str(raw).ok())
                    .unwrap_or(Value::Null);
                let config = project_provider_config(id, &project.path, config);
                let link = ApiLink {
                    external_id: link.external_id,
                    external_label: link.external_label,
                };
                let target = provider
                    .resolve(&self.http, &token, &project_ctx, &link, &config)
                    .await?;
                provider
                    .production_env_keys(&self.http, &token, &target)
                    .await
            }
            .await;
            results.push((id, result));
        }
        Ok(results)
    }

    /// Triggers a deploy on the provider. If the provider has no safe API for
    /// it (Cloudflare/Supabase/Fly), returns the panel URL for a manual deploy.
    pub async fn deploy(
        &self,
        project_id: &str,
        provider_id: ProviderId,
    ) -> AppResult<ProviderDeployResult> {
        let ctx = self.deployment_context(project_id, provider_id)?;
        let provider = provider_for(provider_id).ok_or_else(unsupported)?;
        match provider.deploy(&self.http, &ctx.token, &ctx.project, &ctx.link, &ctx.config, &ctx.source_dir).await {
            Ok(trigger) => Ok(ProviderDeployResult {
                provider: provider_id,
                triggered: true,
                message: trigger.message,
                url: trigger.url,
            }),
            Err(error) if error.code == ErrorCode::ProviderUnsupported => {
                let web_url = match provider.resolve(&self.http, &ctx.token, &ctx.project, &ctx.link, &ctx.config).await {
                    Ok(target) => Some(target.web_url),
                    Err(_) => ctx.panel_url,
                };
                Ok(ProviderDeployResult { provider: provider_id, triggered: false, message: error.message, url: web_url })
            }
            Err(error) => Err(error),
        }
    }

    pub async fn cancel_deployment(&self, project_id: &str, provider_id: ProviderId, deployment_id: &str) -> AppResult<()> {
        if !matches!(provider_id, ProviderId::Vercel | ProviderId::Netlify) {
            return Err(unsupported());
        }
        if deployment_id.is_empty() || !deployment_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')) {
            return Err(AppError::new(ErrorCode::Config, "Identificador de despliegue inválido."));
        }
        let ctx = self.deployment_context(project_id, provider_id)?;
        let provider = provider_for(provider_id).ok_or_else(unsupported)?;
        let target = provider.resolve(&self.http, &ctx.token, &ctx.project, &ctx.link, &ctx.config).await?;
        let recent = provider.history(&self.http, &ctx.token, &target, 20).await?;
        if !recent.iter().any(|deploy| deploy.cancel_id.as_deref() == Some(deployment_id)) {
            return Err(AppError::new(ErrorCode::NotFound, "Ese despliegue ya no está en curso en este proyecto."));
        }
        provider.cancel(&self.http, &ctx.token, &target, deployment_id).await
    }

    fn deployment_context(&self, project_id: &str, provider_id: ProviderId) -> AppResult<DeploymentContext> {
        let project = self
            .repo
            .find(project_id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))?;
        let links = self.db.with(|conn| list_provider_links(conn, project_id))?;
        let link = links
            .iter()
            .find(|link| link.provider_id == provider_id.as_str())
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::NotFound,
                    "el proyecto no tiene ese proveedor detectado",
                )
            })?;

        let token = self.secrets.get(&token_key(provider_id))?.ok_or_else(|| {
            AppError::new(
                ErrorCode::AuthMissing,
                "configura el token del proveedor en Ajustes",
            )
        })?;

        let config = self
            .db
            .with(|conn| list_providers(conn))?
            .iter()
            .find(|row| row.id == provider_id.as_str())
            .and_then(|row| row.config_json.as_deref())
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            .unwrap_or(Value::Null);

        Ok(DeploymentContext {
            project: ProviderProject {
                name: project.name,
                owner: project.github_owner,
                repo: project.github_repo,
            },
            link: ApiLink {
                external_id: link.external_id.clone(),
                external_label: link.external_label.clone(),
            },
            panel_url: link.web_url.clone(),
            token,
            config: project_provider_config(provider_id, &project.path, config),
            source_dir: project.path.into(),
        })
    }
}

fn project_provider_config(id: ProviderId, path: &str, config: Value) -> Value {
    if id == ProviderId::Vercel {
        let file = std::path::Path::new(path)
            .join(".vercel")
            .join("project.json");
        let local = std::fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        if let Some(team) = local
            .as_ref()
            .and_then(|obj| obj.get("orgId"))
            .and_then(Value::as_str)
            .filter(|id| {
                id.starts_with("team_")
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            })
        {
            return serde_json::json!({ "teamId": team });
        }
    }
    config
}

fn unsupported() -> AppError {
    AppError::new(
        ErrorCode::ProviderUnsupported,
        "ese proveedor todavía no está disponible",
    )
}

fn error_card(
    provider: ProviderId,
    external_label: Option<String>,
    web_url: Option<String>,
    error: AppError,
) -> DeployCard {
    DeployCard {
        provider,
        external_label,
        web_url,
        state: DeployState::Unknown,
        deploy_url: None,
        cancel_id: None,
        commit_sha: None,
        commit_message: None,
        created_at: None,
        checked_at: None,
        configured: true,
        error: Some(error.message),
    }
}

#[allow(dead_code)]
fn _assert_trait_object(_: &dyn super::api::DeployProvider) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::NewProject;
    use crate::providers::{Confidence, Detection};
    use crate::secrets::MemoryStore;

    fn service() -> ProviderService {
        let db = Db::open_in_memory().unwrap();
        let repo = ProjectRepo::new(db.clone());
        repo.insert(&NewProject {
            id: "p1".to_string(),
            name: "demo".to_string(),
            path: std::path::PathBuf::from("C:/demo"),
            remote_url: None,
            default_branch: Some("main".to_string()),
            github_owner: Some("mla".to_string()),
            github_repo: Some("demo".to_string()),
            github_id: None,
        })
        .unwrap();
        repo.link_provider(
            "p1",
            &Detection {
                provider: ProviderId::Vercel,
                source_file: "vercel.json".to_string(),
                external_id: Some("prj_1".to_string()),
                external_label: Some("demo".to_string()),
                confidence: Confidence::Exact,
            },
        )
        .unwrap();
        ProviderService::new(db, repo, Arc::new(MemoryStore::default()))
    }

    #[test]
    fn list_reports_all_providers() {
        let service = service();
        let providers = service.list().unwrap();
        assert_eq!(providers.len(), 5);
        let vercel = providers
            .iter()
            .find(|p| p.id == ProviderId::Vercel)
            .unwrap();
        assert!(!vercel.has_token);
    }

    #[test]
    fn deploy_without_token_is_unconfigured() {
        let service = service();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let cards = runtime.block_on(service.deploys("p1")).unwrap();
        assert_eq!(cards.len(), 1);
        assert!(!cards[0].configured);
        assert_eq!(cards[0].state, DeployState::Unknown);
        assert!(cards[0].error.is_none());
    }
}
