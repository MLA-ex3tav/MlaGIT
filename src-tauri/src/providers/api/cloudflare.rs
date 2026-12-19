use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::domain::deploy::DeployState;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;

use super::http::get_json;
use super::{
    DeployProvider, DeploySnapshot, ProviderAccount, ProviderLink, ProviderProject, ResolvedTarget,
};

const API_BASE: &str = "https://api.cloudflare.com/client/v4";

pub struct Cloudflare {
    base: String,
}

impl Cloudflare {
    pub fn new() -> Self {
        Self {
            base: API_BASE.to_string(),
        }
    }

    #[cfg(test)]
    pub fn with_base(base: &str) -> Self {
        Self {
            base: base.to_string(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct VerifyResponse {
    result: VerifyResult,
}

#[derive(Debug, Deserialize)]
struct VerifyResult {
    status: String,
}

#[derive(Debug, Deserialize)]
struct AccountsResponse {
    result: Vec<AccountDto>,
}

#[derive(Debug, Deserialize)]
struct AccountDto {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct ProjectResponse {
    result: ProjectDto,
}

#[derive(Debug, Deserialize)]
struct ProjectDto {
    name: String,
    subdomain: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeploymentsResponse {
    result: Vec<DeploymentDto>,
}

#[derive(Deserialize)]
struct EnvResponse {
    result: EnvProject,
}

#[derive(Deserialize)]
struct EnvProject {
    deployment_configs: EnvConfigs,
}

#[derive(Deserialize)]
struct EnvConfigs {
    production: EnvConfig,
}

#[derive(Deserialize)]
struct EnvConfig {
    env_vars: Option<std::collections::BTreeMap<String, serde::de::IgnoredAny>>,
}

#[derive(Debug, Deserialize)]
struct DeploymentDto {
    id: String,
    url: Option<String>,
    created_on: Option<String>,
    latest_stage: Option<StageDto>,
    deployment_trigger: Option<TriggerDto>,
}

#[derive(Debug, Deserialize)]
struct StageDto {
    status: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TriggerDto {
    metadata: Option<MetadataDto>,
}

#[derive(Debug, Deserialize)]
struct MetadataDto {
    commit_hash: Option<String>,
    commit_message: Option<String>,
}

#[async_trait]
impl DeployProvider for Cloudflare {
    fn id(&self) -> ProviderId {
        ProviderId::Cloudflare
    }

    async fn verify(&self, http: &reqwest::Client, token: &str) -> AppResult<ProviderAccount> {
        let verify_url = format!("{}/user/tokens/verify", self.base);
        let verified: VerifyResponse = get_json(http, token, &verify_url, self.id()).await?;
        if !verified.result.status.eq_ignore_ascii_case("active") {
            return Err(AppError::new(
                ErrorCode::AuthInvalid,
                "Cloudflare: el token no está activo",
            ));
        }

        let accounts_url = format!("{}/accounts", self.base);
        let accounts: AccountsResponse = get_json(http, token, &accounts_url, self.id()).await?;
        let account = accounts.result.into_iter().next();

        Ok(match account {
            Some(account) => ProviderAccount {
                label: account.name.clone(),
                config: Some(json!({
                    "accountId": account.id,
                    "accountName": account.name,
                })),
            },
            None => ProviderAccount {
                label: "Cloudflare".to_string(),
                config: None,
            },
        })
    }

    async fn resolve(
        &self,
        http: &reqwest::Client,
        token: &str,
        project: &ProviderProject,
        link: &ProviderLink,
        config: &Value,
    ) -> AppResult<ResolvedTarget> {
        let account_id = config
            .get("accountId")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::Config,
                    "Cloudflare: falta el account id; vuelve a conectar el token",
                )
            })?;

        let name = if !link.external_id.is_empty() {
            link.external_id.clone()
        } else if let Some(label) = link.external_label.clone() {
            label
        } else {
            project.name.clone()
        };

        let url = format!(
            "{}/accounts/{}/pages/projects/{}",
            self.base, account_id, name
        );
        let response: ProjectResponse = get_json(http, token, &url, self.id()).await?;
        let web_url = response
            .result
            .subdomain
            .as_deref()
            .map(|subdomain| {
                if subdomain.starts_with("http") {
                    subdomain.to_string()
                } else {
                    format!("https://{subdomain}")
                }
            })
            .unwrap_or_else(|| format!("https://{name}.pages.dev"));

        Ok(ResolvedTarget {
            id: response.result.name,
            label: name,
            web_url,
            account_id: Some(account_id.to_string()),
        })
    }

    async fn status(
        &self,
        http: &reqwest::Client,
        token: &str,
        target: &ResolvedTarget,
        _config: &Value,
    ) -> AppResult<DeploySnapshot> {
        Ok(self
            .history(http, token, target, 1)
            .await?
            .into_iter()
            .next()
            .unwrap_or_default())
    }

    async fn history(
        &self,
        http: &reqwest::Client,
        token: &str,
        target: &ResolvedTarget,
        limit: usize,
    ) -> AppResult<Vec<DeploySnapshot>> {
        let account_id = target
            .account_id
            .as_deref()
            .ok_or_else(|| AppError::new(ErrorCode::Config, "Cloudflare: falta el account id"))?;
        let url = format!(
            "{}/accounts/{}/pages/projects/{}/deployments?per_page={limit}",
            self.base, account_id, target.id
        );
        let response: DeploymentsResponse = get_json(http, token, &url, self.id()).await?;
        Ok(response
            .result
            .into_iter()
            .take(limit)
            .map(|deploy| {
                let state = match deploy
                    .latest_stage
                    .as_ref()
                    .and_then(|stage| stage.status.as_deref())
                    .unwrap_or_default()
                    .to_lowercase()
                    .as_str()
                {
                    "success" => DeployState::Success,
                    "active" => DeployState::Building,
                    "failure" => DeployState::Failed,
                    "canceled" | "cancelled" => DeployState::Canceled,
                    "queued" => DeployState::Queued,
                    _ => DeployState::Unknown,
                };

                let metadata = deploy
                    .deployment_trigger
                    .as_ref()
                    .and_then(|trigger| trigger.metadata.as_ref());

                DeploySnapshot {
                    cancel_id: None,
                    state,
                    deploy_url: deploy.url.map(|url| {
                        if url.starts_with("http") {
                            url
                        } else {
                            format!("https://{url}")
                        }
                    }),
                    commit_sha: metadata.and_then(|meta| meta.commit_hash.clone()),
                    commit_message: metadata.and_then(|meta| meta.commit_message.clone()),
                    created_at: deploy.created_on,
                }
            })
            .collect())
    }

    async fn production_env_keys(
        &self,
        http: &reqwest::Client,
        token: &str,
        target: &ResolvedTarget,
    ) -> AppResult<Vec<String>> {
        let account = target
            .account_id
            .as_deref()
            .ok_or_else(|| AppError::new(ErrorCode::Config, "Cloudflare: falta el account id"))?;
        let url = format!(
            "{}/accounts/{account}/pages/projects/{}",
            self.base, target.id
        );
        let response: EnvResponse = get_json(http, token, &url, self.id()).await?;
        Ok(response
            .result
            .deployment_configs
            .production
            .env_vars
            .unwrap_or_default()
            .into_keys()
            .collect())
    }
}

#[allow(dead_code)]
fn _deployment_id(deploy: &DeploymentDto) -> &str {
    &deploy.id
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn verifies_token_and_extracts_account() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/user/tokens/verify"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "result": { "status": "active" }
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/accounts"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "result": [{ "id": "acc_1", "name": "Mi cuenta" }]
            })))
            .mount(&server)
            .await;

        let account = Cloudflare::with_base(&server.uri())
            .verify(&reqwest::Client::new(), "token")
            .await
            .unwrap();
        assert_eq!(account.label, "Mi cuenta");
        assert_eq!(
            account.config.unwrap()["accountId"],
            Value::String("acc_1".to_string())
        );
    }

    #[tokio::test]
    async fn maps_failed_deployment() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/accounts/acc_1/pages/projects/demo/deployments"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "result": [{
                    "id": "dep_1",
                    "url": "abc.demo.pages.dev",
                    "created_on": "2026-12-01T10:00:00Z",
                    "latest_stage": { "status": "failure" },
                    "deployment_trigger": {
                        "metadata": { "commit_hash": "abc1234", "commit_message": "fix" }
                    }
                }]
            })))
            .mount(&server)
            .await;

        let snapshot = Cloudflare::with_base(&server.uri())
            .status(
                &reqwest::Client::new(),
                "token",
                &ResolvedTarget {
                    id: "demo".to_string(),
                    label: "demo".to_string(),
                    web_url: "https://demo.pages.dev".to_string(),
                    account_id: Some("acc_1".to_string()),
                },
                &Value::Null,
            )
            .await
            .unwrap();
        assert_eq!(snapshot.state, DeployState::Failed);
        assert_eq!(
            snapshot.deploy_url.as_deref(),
            Some("https://abc.demo.pages.dev")
        );
    }

    #[tokio::test]
    async fn resolve_requires_account_id() {
        let error = Cloudflare::with_base("http://127.0.0.1:1")
            .resolve(
                &reqwest::Client::new(),
                "token",
                &ProviderProject {
                    name: "demo".to_string(),
                    owner: None,
                    repo: None,
                },
                &ProviderLink {
                    external_id: "demo".to_string(),
                    external_label: None,
                },
                &Value::Null,
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Config);
    }
}
