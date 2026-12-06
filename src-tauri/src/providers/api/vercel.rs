use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;

use crate::domain::deploy::DeployState;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;

use super::http::{get_json, post_json};
use super::{
    DeployProvider, DeploySnapshot, DeployTrigger, ProviderAccount, ProviderLink, ProviderProject,
    ResolvedTarget,
};

const API_BASE: &str = "https://api.vercel.com";

pub struct Vercel {
    base: String,
}

impl Vercel {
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
struct UserResponse {
    user: UserDto,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserDto {
    username: Option<String>,
    email: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectDto {
    id: String,
    name: String,
    link: Option<LinkDto>,
}

#[derive(Debug, Deserialize)]
struct LinkDto {
    org: Option<String>,
    repo: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ProjectsResponse {
    projects: Vec<ProjectDto>,
}

#[derive(Debug, Deserialize)]
struct DeploymentsResponse {
    deployments: Vec<DeploymentDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeploymentDto {
    uid: String,
    url: String,
    ready_state: Option<String>,
    state: Option<String>,
    created_at: Option<i64>,
    meta: Option<DeployMetaDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeployMetaDto {
    github_commit_sha: Option<String>,
    github_commit_message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreatedDeployment {
    url: Option<String>,
}

#[async_trait]
impl DeployProvider for Vercel {
    fn id(&self) -> ProviderId {
        ProviderId::Vercel
    }

    async fn verify(&self, http: &reqwest::Client, token: &str) -> AppResult<ProviderAccount> {
        let url = format!("{}/v2/user", self.base);
        let response: UserResponse = get_json(http, token, &url, self.id()).await?;
        let label = response
            .user
            .username
            .or(response.user.email)
            .or(response.user.name)
            .unwrap_or_else(|| "Vercel".to_string());
        Ok(ProviderAccount { label, config: None })
    }

    async fn resolve(
        &self,
        http: &reqwest::Client,
        token: &str,
        project: &ProviderProject,
        link: &ProviderLink,
        _config: &Value,
    ) -> AppResult<ResolvedTarget> {
        let (id, name) = if !link.external_id.is_empty() {
            let url = format!("{}/v9/projects/{}", self.base, link.external_id);
            let found: ProjectDto = get_json(http, token, &url, self.id()).await?;
            (found.id, found.name)
        } else {
            let url = format!("{}/v9/projects?limit=100", self.base);
            let response: ProjectsResponse = get_json(http, token, &url, self.id()).await?;
            let matched = response.projects.into_iter().find(|candidate| {
                matches_project(candidate, project)
            });
            let Some(candidate) = matched else {
                return Err(AppError::new(
                    ErrorCode::NotFound,
                    "Vercel: no se encontró un proyecto vinculado a este repo",
                ));
            };
            (candidate.id, candidate.name)
        };

        Ok(ResolvedTarget {
            id,
            label: name,
            web_url: "https://vercel.com".to_string(),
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
        let url = format!(
            "{}/v6/deployments?projectId={}&limit=1",
            self.base, target.id
        );
        let response: DeploymentsResponse = get_json(http, token, &url, self.id()).await?;
        let Some(deploy) = response.deployments.into_iter().next() else {
            return Ok(DeploySnapshot {
                state: DeployState::Unknown,
                deploy_url: None,
                commit_sha: None,
                commit_message: None,
                created_at: None,
            });
        };

        let state = match deploy
            .ready_state
            .or(deploy.state)
            .unwrap_or_default()
            .to_uppercase()
            .as_str()
        {
            "READY" => DeployState::Success,
            "BUILDING" | "INITIALIZING" => DeployState::Building,
            "QUEUED" => DeployState::Queued,
            "ERROR" => DeployState::Failed,
            "CANCELED" | "CANCELLED" => DeployState::Canceled,
            _ => DeployState::Unknown,
        };

        let created_at = deploy.created_at.and_then(|millis| {
            chrono::DateTime::from_timestamp_millis(millis).map(|date| date.to_rfc3339())
        });

        Ok(DeploySnapshot {
            state,
            deploy_url: Some(format!("https://{}", deploy.url)),
            commit_sha: deploy.meta.as_ref().and_then(|meta| meta.github_commit_sha.clone()),
            commit_message: deploy
                .meta
                .as_ref()
                .and_then(|meta| meta.github_commit_message.clone()),
            created_at,
        })
    }

    async fn deploy(
        &self,
        http: &reqwest::Client,
        token: &str,
        project: &ProviderProject,
        link: &ProviderLink,
        config: &Value,
    ) -> AppResult<DeployTrigger> {
        let target = self.resolve(http, token, project, link, config).await?;

        let url = format!(
            "{}/v6/deployments?projectId={}&limit=1",
            self.base, target.id
        );
        let deployments: DeploymentsResponse = get_json(http, token, &url, self.id()).await?;
        let Some(latest) = deployments.deployments.into_iter().next() else {
            return Err(AppError::new(
                ErrorCode::Config,
                "Vercel: no hay un deploy previo para redesplegar",
            ));
        };

        let body = serde_json::json!({
            "name": target.label,
            "deploymentId": latest.uid,
            "target": "production",
            "withLatestCommit": true,
        });
        let created: CreatedDeployment = post_json(
            http,
            token,
            &format!("{}/v13/deployments?forceNew=1", self.base),
            self.id(),
            &body,
        )
        .await?;

        Ok(DeployTrigger {
            message: format!("Deploy de {} lanzado en Vercel", target.label),
            url: created.url.map(|url| {
                if url.starts_with("http") {
                    url
                } else {
                    format!("https://{url}")
                }
            }),
        })
    }
}

fn matches_project(candidate: &ProjectDto, project: &ProviderProject) -> bool {
    let Some(repo) = project.repo.as_deref() else {
        return candidate.name.eq_ignore_ascii_case(&project.name);
    };
    let Some(link) = &candidate.link else {
        return candidate.name.eq_ignore_ascii_case(&project.name);
    };
    let repo_matches = link
        .repo
        .as_deref()
        .is_some_and(|value| value.eq_ignore_ascii_case(repo));
    let org_matches = match (link.org.as_deref(), project.owner.as_deref()) {
        (Some(org), Some(owner)) => org.eq_ignore_ascii_case(owner),
        _ => true,
    };
    (repo_matches && org_matches) || candidate.name.eq_ignore_ascii_case(&project.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn project() -> ProviderProject {
        ProviderProject {
            name: "demo".to_string(),
            owner: Some("mla".to_string()),
            repo: Some("demo".to_string()),
        }
    }

    #[tokio::test]
    async fn verifies_account() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/user"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "user": { "username": "mla", "email": "mla@example.com" }
            })))
            .mount(&server)
            .await;

        let account = Vercel::with_base(&server.uri())
            .verify(&reqwest::Client::new(), "token")
            .await
            .unwrap();
        assert_eq!(account.label, "mla");
    }

    #[tokio::test]
    async fn resolves_project_by_repo_link() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v9/projects"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "projects": [
                    { "id": "prj_other", "name": "otro", "link": { "org": "otro", "repo": "otro" } },
                    { "id": "prj_1", "name": "demo", "link": { "org": "mla", "repo": "demo" } }
                ]
            })))
            .mount(&server)
            .await;

        let target = Vercel::with_base(&server.uri())
            .resolve(
                &reqwest::Client::new(),
                "token",
                &project(),
                &ProviderLink {
                    external_id: String::new(),
                    external_label: None,
                },
                &Value::Null,
            )
            .await
            .unwrap();
        assert_eq!(target.id, "prj_1");
        assert_eq!(target.label, "demo");
    }

    #[tokio::test]
    async fn maps_deployment_state_and_commit() {        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v6/deployments"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "deployments": [{
                    "uid": "dpl_1",
                    "url": "demo-abc.vercel.app",
                    "readyState": "READY",
                    "createdAt": 1767225600000i64,
                    "meta": {
                        "githubCommitSha": "abc1234",
                        "githubCommitMessage": "fix: algo"
                    }
                }]
            })))
            .mount(&server)
            .await;

        let snapshot = Vercel::with_base(&server.uri())
            .status(
                &reqwest::Client::new(),
                "token",
                &ResolvedTarget {
                    id: "prj_1".to_string(),
                    label: "demo".to_string(),
                    web_url: "https://vercel.com".to_string(),
                    account_id: None,
                },
                &Value::Null,
            )
            .await
            .unwrap();
        assert_eq!(snapshot.state, DeployState::Success);
        assert_eq!(snapshot.deploy_url.as_deref(), Some("https://demo-abc.vercel.app"));
        assert_eq!(snapshot.commit_sha.as_deref(), Some("abc1234"));
        assert!(snapshot.created_at.is_some());
    }

    #[tokio::test]
    async fn redeploys_the_latest_deployment() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v9/projects/prj_1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "prj_1",
                "name": "demo"
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v6/deployments"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "deployments": [{
                    "uid": "dpl_1",
                    "url": "demo-old.vercel.app"
                }]
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/v13/deployments"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "url": "demo-new.vercel.app"
            })))
            .mount(&server)
            .await;

        let trigger = Vercel::with_base(&server.uri())
            .deploy(
                &reqwest::Client::new(),
                "token",
                &project(),
                &ProviderLink {
                    external_id: "prj_1".to_string(),
                    external_label: None,
                },
                &Value::Null,
            )
            .await
            .unwrap();
        assert!(trigger.message.contains("Vercel"));
        assert_eq!(
            trigger.url.as_deref(),
            Some("https://demo-new.vercel.app")
        );
    }
}
