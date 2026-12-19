use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::domain::deploy::DeployState;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;

use super::http::post_json;
use super::{
    DeployProvider, DeploySnapshot, ProviderAccount, ProviderLink, ProviderProject, ResolvedTarget,
};

const API_BASE: &str = "https://api.fly.io/graphql";

pub struct Fly {
    base: String,
}

impl Fly {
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
struct GraphQlResponse<T> {
    data: Option<T>,
    errors: Option<Vec<GraphQlError>>,
}

#[derive(Debug, Deserialize)]
struct GraphQlError {
    message: String,
}

#[derive(Debug, Deserialize)]
struct ViewerData {
    viewer: Viewer,
}

#[derive(Debug, Deserialize)]
struct Viewer {
    name: Option<String>,
    email: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AppData {
    app: Option<AppDto>,
}

#[derive(Debug, Deserialize)]
struct AppDto {
    name: String,
}

#[derive(Debug, Deserialize)]
struct ReleasesData {
    app: Option<AppReleases>,
}

#[derive(Debug, Deserialize)]
struct AppReleases {
    releases: Releases,
}

#[derive(Debug, Deserialize)]
struct Releases {
    nodes: Vec<ReleaseNode>,
}

#[derive(Debug, Deserialize)]
struct ReleaseNode {
    status: Option<String>,
    #[serde(rename = "createdAt")]
    created_at: Option<String>,
    #[serde(rename = "version")]
    _version: Option<u32>,
}

fn unwrap_data<T>(response: GraphQlResponse<T>) -> AppResult<T> {
    if let Some(errors) = response.errors {
        if let Some(error) = errors.into_iter().next() {
            return Err(AppError::new(
                ErrorCode::ProviderResolveFailed,
                format!("Fly.io: {}", error.message),
            ));
        }
    }
    response.data.ok_or_else(|| {
        AppError::new(
            ErrorCode::ProviderResolveFailed,
            "Fly.io: respuesta de GraphQL sin datos",
        )
    })
}

#[async_trait]
impl DeployProvider for Fly {
    fn id(&self) -> ProviderId {
        ProviderId::Fly
    }

    async fn verify(&self, http: &reqwest::Client, token: &str) -> AppResult<ProviderAccount> {
        let body = json!({ "query": "query { viewer { name email } }" });
        let response: GraphQlResponse<ViewerData> =
            post_json(http, token, &self.base, self.id(), &body).await?;
        let viewer = unwrap_data(response)?.viewer;
        Ok(ProviderAccount {
            label: viewer
                .name
                .or(viewer.email)
                .unwrap_or_else(|| "Fly.io".to_string()),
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
        let name = if !link.external_id.is_empty() {
            link.external_id.clone()
        } else if let Some(label) = link.external_label.clone() {
            label
        } else {
            project.name.clone()
        };

        let body = json!({
            "query": "query($name: String!) { app(name: $name) { name } }",
            "variables": { "name": name }
        });
        let response: GraphQlResponse<AppData> =
            post_json(http, token, &self.base, self.id(), &body).await?;
        let app = unwrap_data(response)?
            .app
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "Fly.io: app no encontrada"))?;

        Ok(ResolvedTarget {
            web_url: format!("https://{}.fly.dev", app.name),
            label: app.name.clone(),
            id: app.name,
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
        let body = json!({
            "query": "query($name: String!) { app(name: $name) { releases(first: 1) { nodes { status createdAt version } } } }",
            "variables": { "name": target.id }
        });
        let response: GraphQlResponse<ReleasesData> =
            post_json(http, token, &self.base, self.id(), &body).await?;
        let release = unwrap_data(response)?
            .app
            .and_then(|app| app.releases.nodes.into_iter().next());

        let Some(release) = release else {
            return Ok(DeploySnapshot {
                cancel_id: None,
                state: DeployState::Unknown,
                deploy_url: Some(format!("https://{}.fly.dev", target.id)),
                commit_sha: None,
                commit_message: None,
                created_at: None,
            });
        };

        let state = match release
            .status
            .unwrap_or_default()
            .to_lowercase()
            .as_str()
        {
            "succeeded" => DeployState::Success,
            "failed" => DeployState::Failed,
            "pending" | "running" => DeployState::Building,
            _ => DeployState::Unknown,
        };

        Ok(DeploySnapshot {
            cancel_id: None,
            state,
            deploy_url: Some(format!("https://{}.fly.dev", target.id)),
            commit_sha: None,
            commit_message: None,
            created_at: release.created_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn verifies_viewer() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/graphql"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": { "viewer": { "name": "mla", "email": "mla@example.com" } }
            })))
            .mount(&server)
            .await;

        let account = Fly::with_base(&format!("{}/graphql", server.uri()))
            .verify(&reqwest::Client::new(), "token")
            .await
            .unwrap();
        assert_eq!(account.label, "mla");
    }

    #[tokio::test]
    async fn maps_release_status() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/graphql"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": {
                    "app": {
                        "releases": {
                            "nodes": [{
                                "status": "succeeded",
                                "createdAt": "2026-12-01T10:00:00Z",
                                "version": 42
                            }]
                        }
                    }
                }
            })))
            .mount(&server)
            .await;

        let snapshot = Fly::with_base(&format!("{}/graphql", server.uri()))
            .status(
                &reqwest::Client::new(),
                "token",
                &ResolvedTarget {
                    id: "mi-api".to_string(),
                    label: "mi-api".to_string(),
                    web_url: "https://mi-api.fly.dev".to_string(),
                    account_id: None,
                },
                &Value::Null,
            )
            .await
            .unwrap();
        assert_eq!(snapshot.state, DeployState::Success);
        assert_eq!(
            snapshot.deploy_url.as_deref(),
            Some("https://mi-api.fly.dev")
        );
    }

    #[tokio::test]
    async fn graphql_errors_are_reported() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/graphql"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "errors": [{ "message": "app not found" }]
            })))
            .mount(&server)
            .await;

        let error = Fly::with_base(&format!("{}/graphql", server.uri()))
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
        assert_eq!(error.code, ErrorCode::ProviderResolveFailed);
    }
}
