use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;

use crate::domain::deploy::DeployState;
use crate::domain::error::AppResult;
use crate::domain::provider::ProviderId;

use super::http::get_json;
use super::{
    DeployProvider, DeploySnapshot, ProviderAccount, ProviderLink, ProviderProject, ResolvedTarget,
};

const API_BASE: &str = "https://api.supabase.com/v1";

pub struct Supabase {
    base: String,
}

impl Supabase {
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
struct ProjectDto {
    id: String,
    name: String,
    status: Option<String>,
}

#[async_trait]
impl DeployProvider for Supabase {
    fn id(&self) -> ProviderId {
        ProviderId::Supabase
    }

    async fn verify(&self, http: &reqwest::Client, token: &str) -> AppResult<ProviderAccount> {
        let url = format!("{}/projects", self.base);
        let projects: Vec<ProjectDto> = get_json(http, token, &url, self.id()).await?;
        Ok(ProviderAccount {
            label: format!("{} proyectos", projects.len()),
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
        let reference = if !link.external_id.is_empty() {
            link.external_id.clone()
        } else if let Some(label) = link.external_label.clone() {
            label
        } else {
            project.name.clone()
        };

        let url = format!("{}/projects/{}", self.base, reference);
        let found: ProjectDto = get_json(http, token, &url, self.id()).await?;

        Ok(ResolvedTarget {
            web_url: format!(
                "https://supabase.com/dashboard/project/{}",
                found.id
            ),
            label: found.name,
            id: found.id,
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
        let url = format!("{}/projects/{}", self.base, target.id);
        let project: ProjectDto = get_json(http, token, &url, self.id()).await?;
        let state = match project.status.unwrap_or_default().to_uppercase().as_str() {
            "ACTIVE_HEALTHY" => DeployState::Success,
            "COMING_UP" | "RESTORING" | "UPGRADING" => DeployState::Building,
            "PAUSED" | "INACTIVE" => DeployState::Canceled,
            "ACTIVE_UNHEALTHY" | "INACCESSIBLE" | "INIT_FAILED" => DeployState::Failed,
            _ => DeployState::Unknown,
        };

        Ok(DeploySnapshot {
            cancel_id: None,
            state,
            deploy_url: Some(target.web_url.clone()),
            commit_sha: None,
            commit_message: None,
            created_at: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn verifies_and_resolves_project() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/projects"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                { "id": "abcd_123", "name": "mi-app", "status": "ACTIVE_HEALTHY" }
            ])))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/projects/abcd_123"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "abcd_123",
                "name": "mi-app",
                "status": "ACTIVE_HEALTHY"
            })))
            .mount(&server)
            .await;

        let provider = Supabase::with_base(&server.uri());
        let account = provider
            .verify(&reqwest::Client::new(), "token")
            .await
            .unwrap();
        assert_eq!(account.label, "1 proyectos");

        let target = provider
            .resolve(
                &reqwest::Client::new(),
                "token",
                &ProviderProject {
                    name: "otro".to_string(),
                    owner: None,
                    repo: None,
                },
                &ProviderLink {
                    external_id: "abcd_123".to_string(),
                    external_label: None,
                },
                &Value::Null,
            )
            .await
            .unwrap();
        assert_eq!(target.id, "abcd_123");
        assert!(target.web_url.contains("supabase.com/dashboard"));
    }

    #[tokio::test]
    async fn maps_project_status() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/projects/abcd_123"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "abcd_123",
                "name": "mi-app",
                "status": "PAUSED"
            })))
            .mount(&server)
            .await;

        let snapshot = Supabase::with_base(&server.uri())
            .status(
                &reqwest::Client::new(),
                "token",
                &ResolvedTarget {
                    id: "abcd_123".to_string(),
                    label: "mi-app".to_string(),
                    web_url: "https://supabase.com/dashboard/project/abcd_123".to_string(),
                    account_id: None,
                },
                &Value::Null,
            )
            .await
            .unwrap();
        assert_eq!(snapshot.state, DeployState::Canceled);
    }
}
