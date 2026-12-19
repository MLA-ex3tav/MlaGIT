use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;

use crate::domain::deploy::DeployState;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;

use super::http::{get_json, post_empty, send_without_body};
use super::{
    DeployProvider, DeploySnapshot, DeployTrigger, ProviderAccount, ProviderLink, ProviderProject,
    ResolvedTarget,
};

const API_BASE: &str = "https://api.netlify.com/api/v1";

pub struct Netlify {
    base: String,
}

impl Netlify {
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
struct UserDto {
    email: Option<String>,
    full_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SiteDto {
    id: String,
    name: String,
    url: Option<String>,
    ssl_url: Option<String>,
    repo_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeployDto {
    id: Option<String>,
    state: String,
    deploy_url: Option<String>,
    deploy_ssl_url: Option<String>,
    ssl_url: Option<String>,
    created_at: Option<String>,
    commit_ref: Option<String>,
    title: Option<String>,
}

#[derive(Deserialize)]
struct EnvKey {
    key: String,
}

#[async_trait]
impl DeployProvider for Netlify {
    fn id(&self) -> ProviderId {
        ProviderId::Netlify
    }

    async fn verify(&self, http: &reqwest::Client, token: &str) -> AppResult<ProviderAccount> {
        let url = format!("{}/user", self.base);
        let user: UserDto = get_json(http, token, &url, self.id()).await?;
        Ok(ProviderAccount {
            label: user
                .email
                .or(user.full_name)
                .unwrap_or_else(|| "Netlify".to_string()),
            config: None,
        })
    }

    async fn resolve(
        &self,
        http: &reqwest::Client,
        token: &str,
        project: &ProviderProject,
        link: &ProviderLink,
        _config: &Value,
    ) -> AppResult<ResolvedTarget> {
        let site = if !link.external_id.is_empty() {
            let url = format!("{}/sites/{}", self.base, link.external_id);
            get_json::<SiteDto>(http, token, &url, self.id()).await?
        } else {
            let url = format!("{}/sites?per_page=100", self.base);
            let sites: Vec<SiteDto> = get_json(http, token, &url, self.id()).await?;
            let matched = sites.into_iter().find(|candidate| {
                let repo_matches = project
                    .repo
                    .as_deref()
                    .zip(project.owner.as_deref())
                    .is_some_and(|(repo, owner)| {
                        let needle = format!("{owner}/{repo}").to_lowercase();
                        candidate
                            .repo_url
                            .as_deref()
                            .is_some_and(|url| url.to_lowercase().contains(&needle))
                    });
                repo_matches || candidate.name.eq_ignore_ascii_case(&project.name)
            });
            let Some(site) = matched else {
                return Err(AppError::new(
                    ErrorCode::NotFound,
                    "Netlify: no se encontró un site vinculado a este repo",
                ));
            };
            site
        };

        Ok(ResolvedTarget {
            web_url: site
                .ssl_url
                .or(site.url)
                .unwrap_or_else(|| "https://app.netlify.com".to_string()),
            id: site.id,
            label: site.name,
            account_id: None,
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
        let url = format!("{}/sites/{}/deploys?per_page={limit}", self.base, target.id);
        let deploys: Vec<DeployDto> = get_json(http, token, &url, self.id()).await?;
        Ok(deploys
            .into_iter()
            .take(limit)
            .map(|deploy| {
                let state = match deploy.state.to_lowercase().as_str() {
                    "ready" => DeployState::Success,
                    "building" | "processing" | "preparing" | "prepared" | "uploading" | "uploaded" => DeployState::Building,
                    "new" | "enqueued" => DeployState::Queued,
                    "error" => DeployState::Failed,
                    "canceled" | "cancelled" | "skipped" => DeployState::Canceled,
                    _ => DeployState::Unknown,
                };

                DeploySnapshot {
                    cancel_id: deploy.id.filter(|_| matches!(state, DeployState::Queued | DeployState::Building)),
                    state,
                    deploy_url: deploy
                        .deploy_ssl_url
                        .or(deploy.deploy_url)
                        .or(deploy.ssl_url),
                    commit_sha: deploy.commit_ref,
                    commit_message: deploy.title,
                    created_at: deploy.created_at,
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
        let url = format!(
            "{}/sites/{}/env?context_name=production",
            self.base, target.id
        );
        let variables: Vec<EnvKey> = get_json(http, token, &url, self.id()).await?;
        Ok(variables.into_iter().map(|var| var.key).collect())
    }

    async fn deploy(
        &self,
        http: &reqwest::Client,
        token: &str,
        project: &ProviderProject,
        link: &ProviderLink,
        config: &Value,
        _source_dir: &std::path::Path,
    ) -> AppResult<DeployTrigger> {
        let target = self.resolve(http, token, project, link, config).await?;
        let url = format!("{}/sites/{}/builds?clear_cache=true", self.base, target.id);
        let _build: Value = post_empty(http, token, &url, self.id()).await?;

        Ok(DeployTrigger {
            message: format!("Build de {} lanzado en Netlify", target.label),
            url: Some(target.web_url),
        })
    }

    async fn cancel(
        &self,
        http: &reqwest::Client,
        token: &str,
        _target: &ResolvedTarget,
        deployment_id: &str,
    ) -> AppResult<()> {
        let url = format!("{}/deploys/{deployment_id}/cancel", self.base);
        send_without_body(http.post(url), token, self.id()).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn target() -> ResolvedTarget {
        ResolvedTarget {
            id: "site_1".to_string(),
            label: "demo".to_string(),
            web_url: "https://demo.netlify.app".to_string(),
            account_id: None,
        }
    }

    #[tokio::test]
    async fn verifies_account() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/user"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "email": "mla@example.com",
                "full_name": "MLA"
            })))
            .mount(&server)
            .await;

        let account = Netlify::with_base(&server.uri())
            .verify(&reqwest::Client::new(), "token")
            .await
            .unwrap();
        assert_eq!(account.label, "mla@example.com");
    }

    #[tokio::test]
    async fn cancels_an_active_deployment() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/sites/site_1/deploys"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                {"id": "deploy_1", "state": "enqueued"},
                {"id": "deploy_2", "state": "ready"}
            ])))
            .mount(&server).await;
        Mock::given(method("POST"))
            .and(path("/deploys/deploy_1/cancel"))
            .respond_with(ResponseTemplate::new(201))
            .expect(1).mount(&server).await;
        let provider = Netlify::with_base(&server.uri());
        let client = reqwest::Client::new();
        let history = provider.history(&client, "token", &target(), 2).await.unwrap();
        assert!(history[1].cancel_id.is_none());
        provider.cancel(&client, "token", &target(), history[0].cancel_id.as_deref().unwrap()).await.unwrap();
    }

    #[tokio::test]
    async fn maps_failed_deploy() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/sites/site_1/deploys"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                    "state": "error",
                    "ssl_url": "https://demo.netlify.app",
                    "created_at": "2026-12-01T10:00:00Z",
                    "commit_ref": "abc1234",
                    "title": "fix: algo"
                }])),
            )
            .mount(&server)
            .await;

        let snapshot = Netlify::with_base(&server.uri())
            .status(&reqwest::Client::new(), "token", &target(), &Value::Null)
            .await
            .unwrap();
        assert_eq!(snapshot.state, DeployState::Failed);
        assert_eq!(snapshot.commit_sha.as_deref(), Some("abc1234"));
    }

    #[tokio::test]
    async fn resolves_by_repo_url() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/sites"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                {
                    "id": "site_1",
                    "name": "demo",
                    "url": "http://demo.netlify.app",
                    "ssl_url": "https://demo.netlify.app",
                    "repo_url": "https://github.com/mla/demo"
                }
            ])))
            .mount(&server)
            .await;

        let resolved = Netlify::with_base(&server.uri())
            .resolve(
                &reqwest::Client::new(),
                "token",
                &ProviderProject {
                    name: "otro".to_string(),
                    owner: Some("mla".to_string()),
                    repo: Some("demo".to_string()),
                },
                &ProviderLink {
                    external_id: String::new(),
                    external_label: None,
                },
                &Value::Null,
            )
            .await
            .unwrap();
        assert_eq!(resolved.id, "site_1");
        assert_eq!(resolved.web_url, "https://demo.netlify.app");
    }

    #[tokio::test]
    async fn triggers_a_build() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/sites/site_1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "site_1",
                "name": "demo",
                "ssl_url": "https://demo.netlify.app"
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/sites/site_1/builds"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "build_1",
                "deploy_id": "dep_1",
                "done": false
            })))
            .mount(&server)
            .await;

        let trigger = Netlify::with_base(&server.uri())
            .deploy(
                &reqwest::Client::new(),
                "token",
                &ProviderProject {
                    name: "demo".to_string(),
                    owner: Some("mla".to_string()),
                    repo: Some("demo".to_string()),
                },
                &ProviderLink {
                    external_id: "site_1".to_string(),
                    external_label: None,
                },
                &Value::Null,
                std::path::Path::new("."),
            )
            .await
            .unwrap();
        assert!(trigger.message.contains("Netlify"));
        assert_eq!(trigger.url.as_deref(), Some("https://demo.netlify.app"));
    }
}
