use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;

use crate::domain::deploy::DeployState;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;

use super::http::{get_json, send_without_body};
use super::vercel_cli::{self, LocalVercelLink};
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
#[serde(rename_all = "camelCase")]
struct ProductionDeployment {
    id: String,
    project_id: String,
    target: Option<String>,
    ready_state: String,
}

#[derive(Deserialize)]
struct DeploymentAliases {
    aliases: Vec<DeploymentAlias>,
}

#[derive(Deserialize)]
struct DeploymentAlias {
    alias: String,
}

#[derive(Deserialize)]
struct ProjectDomains {
    domains: Vec<ProjectDomain>,
    pagination: Option<DomainPagination>,
}

#[derive(Deserialize)]
struct DomainPagination {
    next: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectDomain {
    name: String,
    git_branch: Option<String>,
    custom_environment_id: Option<String>,
    redirect: Option<String>,
    verified: bool,
}

#[derive(Deserialize)]
struct EnvKey {
    key: String,
    #[serde(default)]
    target: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum EnvKeys {
    List(Vec<EnvKey>),
    Wrapped { envs: Vec<EnvKey> },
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
        Ok(ProviderAccount {
            label,
            config: None,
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
        let team = config.get("teamId").and_then(Value::as_str);
        let (id, name) = if !link.external_id.is_empty() {
            let scope = team_query(team, '?');
            let url = format!("{}/v9/projects/{}{scope}", self.base, link.external_id);
            let found: ProjectDto = get_json(http, token, &url, self.id()).await?;
            (found.id, found.name)
        } else {
            let scope = team_query(team, '&');
            let url = format!("{}/v9/projects?limit=100{scope}", self.base);
            let response: ProjectsResponse = get_json(http, token, &url, self.id()).await?;
            let matched = response
                .projects
                .into_iter()
                .find(|candidate| matches_project(candidate, project));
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
            account_id: team.map(str::to_owned),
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
        let scope = team_query(target.account_id.as_deref(), '&');
        let url = format!(
            "{}/v6/deployments?projectId={}&limit={limit}{scope}",
            self.base, target.id
        );
        let response: DeploymentsResponse = get_json(http, token, &url, self.id()).await?;
        Ok(response
            .deployments
            .into_iter()
            .take(limit)
            .map(|deploy| {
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

                DeploySnapshot {
                    cancel_id: matches!(state, DeployState::Queued | DeployState::Building).then_some(deploy.uid),
                    state,
                    deploy_url: Some(format!("https://{}", deploy.url)),
                    commit_sha: deploy
                        .meta
                        .as_ref()
                        .and_then(|meta| meta.github_commit_sha.clone()),
                    commit_message: deploy
                        .meta
                        .as_ref()
                        .and_then(|meta| meta.github_commit_message.clone()),
                    created_at,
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
        let scope = team_query(target.account_id.as_deref(), '&');
        let url = format!(
            "{}/v10/projects/{}/env?decrypt=false{scope}",
            self.base, target.id
        );
        let response: EnvKeys = get_json(http, token, &url, self.id()).await?;
        let variables = match response {
            EnvKeys::List(envs) | EnvKeys::Wrapped { envs } => envs,
        };
        Ok(variables
            .into_iter()
            .filter(|var| var.target.iter().any(|target| target == "production"))
            .map(|var| var.key)
            .collect())
    }

    async fn cancel(
        &self,
        http: &reqwest::Client,
        token: &str,
        target: &ResolvedTarget,
        deployment_id: &str,
    ) -> AppResult<()> {
        let scope = team_query(target.account_id.as_deref(), '?');
        let url = format!("{}/v12/deployments/{deployment_id}/cancel{scope}", self.base);
        send_without_body(http.patch(url), token, self.id()).await?;
        Ok(())
    }

    async fn deploy(
        &self,
        http: &reqwest::Client,
        token: &str,
        _project: &ProviderProject,
        link: &ProviderLink,
        _config: &Value,
        source_dir: &std::path::Path,
    ) -> AppResult<DeployTrigger> {
        let local = LocalVercelLink::read(source_dir)?;
        if !link.external_id.is_empty() && local.project_id != link.external_id {
            return Err(AppError::new(ErrorCode::Config, format!(
                "Vercel: la carpeta está vinculada a {}, pero MlaGIT tiene registrado {}.",
                local.project_id, link.external_id
            )));
        }
        let expected_domains = self.production_domains(http, token, &local).await?;
        let url = vercel_cli::deploy(source_dir, &local, token).await?;
        let aliases = self.verify_production(http, token, &local, &url, &expected_domains).await
            .map_err(|err| AppError::new(err.code, format!("{} Deployment: {url}", err.message))
                .with_details(err.details.unwrap_or_default()))?;
        Ok(DeployTrigger {
            message: format!("Vercel publicó el código local. Dominios confirmados: {}", aliases.join(", ")),
            url: Some(url.to_string()),
        })
    }
}

impl Vercel {
    async fn production_domains(&self, http: &reqwest::Client, token: &str, link: &LocalVercelLink) -> AppResult<Vec<String>> {
        let scope = team_query(link.team_id(), '&');
        let mut domains = Vec::new();
        let mut until = None;
        loop {
            let cursor = until.map(|value| format!("&until={value}")).unwrap_or_default();
            let url = format!("{}/v9/projects/{}/domains?limit=100{scope}{cursor}", self.base, link.project_id);
            let page: ProjectDomains = get_json(http, token, &url, self.id()).await?;
            domains.extend(page.domains.into_iter().filter(|domain| {
                domain.verified && domain.git_branch.is_none() && domain.custom_environment_id.is_none() && domain.redirect.is_none()
            }).map(|domain| domain.name));
            match page.pagination.and_then(|pagination| pagination.next) {
                Some(next) if Some(next) != until => until = Some(next),
                _ => return Ok(domains),
            }
        }
    }

    async fn verify_production(
        &self,
        http: &reqwest::Client,
        token: &str,
        link: &LocalVercelLink,
        url: &reqwest::Url,
        expected_domains: &[String],
    ) -> AppResult<Vec<String>> {
        let host = url.host_str().ok_or_else(|| AppError::new(ErrorCode::Config, "Vercel: URL de despliegue inválida."))?;
        let scope = team_query(link.team_id(), '?');
        let info_url = format!("{}/v13/deployments/{host}{scope}", self.base);
        let deployment: ProductionDeployment = get_json(http, token, &info_url, self.id()).await?;
        if deployment.project_id != link.project_id || deployment.target.as_deref() != Some("production") || deployment.ready_state != "READY" {
            return Err(AppError::new(ErrorCode::Config, "Vercel: el despliegue devuelto no corresponde a producción lista del proyecto vinculado."));
        }

        let aliases_url = format!("{}/v2/deployments/{}/aliases{scope}", self.base, deployment.id);
        let mut missing: Vec<&str> = Vec::new();
        for attempt in 0..8 {
            if attempt > 0 {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
            let assigned: DeploymentAliases = get_json(http, token, &aliases_url, self.id()).await?;
            let aliases: Vec<_> = assigned.aliases.into_iter().map(|item| item.alias).collect();
            missing = expected_domains.iter()
                .filter(|domain| !aliases.iter().any(|alias| alias.eq_ignore_ascii_case(domain)))
                .map(String::as_str)
                .collect();
            if !aliases.is_empty() && missing.is_empty() {
                return Ok(aliases);
            }
        }
        let description = if missing.is_empty() { "ningún alias asignado".into() } else { missing.join(", ") };
        Err(AppError::new(ErrorCode::Config, format!("Vercel: compilación lista, falta confirmar el dominio de producción ({description}).")))
    }
}

fn team_query(team: Option<&str>, separator: char) -> String {
    team.map(|id| format!("{separator}teamId={id}"))
        .unwrap_or_default()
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
    use wiremock::matchers::{method, path, query_param};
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
    async fn cancels_a_build_in_the_projects_team() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v6/deployments"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "deployments": [{"uid": "dpl_1", "url": "demo.vercel.app", "readyState": "BUILDING"}]
            })))
            .mount(&server).await;
        Mock::given(method("PATCH"))
            .and(path("/v12/deployments/dpl_1/cancel"))
            .and(wiremock::matchers::query_param("teamId", "team_1"))
            .respond_with(ResponseTemplate::new(200))
            .expect(1).mount(&server).await;
        let provider = Vercel::with_base(&server.uri());
        let target = ResolvedTarget {
            id: "prj_1".into(), label: "demo".into(), web_url: "https://demo.vercel.app".into(),
            account_id: Some("team_1".into()),
        };
        let client = reqwest::Client::new();
        let history = provider.history(&client, "token", &target, 1).await.unwrap();
        provider.cancel(&client, "token", &target, history[0].cancel_id.as_deref().unwrap()).await.unwrap();
    }

    #[tokio::test]
    async fn maps_deployment_state_and_commit() {
        let server = MockServer::start().await;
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
        assert_eq!(
            snapshot.deploy_url.as_deref(),
            Some("https://demo-abc.vercel.app")
        );
        assert_eq!(snapshot.commit_sha.as_deref(), Some("abc1234"));
        assert!(snapshot.created_at.is_some());
    }

    #[tokio::test]
    async fn lists_recent_deployments_and_compares_production_key_names() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v6/deployments"))
            .and(query_param("limit", "3"))
            .and(query_param("teamId", "team_1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "deployments": [
                    {"uid": "dpl_3", "url": "third.vercel.app", "readyState": "READY"},
                    {"uid": "dpl_2", "url": "second.vercel.app", "readyState": "ERROR"},
                    {"uid": "dpl_1", "url": "first.vercel.app", "readyState": "READY"}
                ]
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v10/projects/prj_1/env"))
            .and(query_param("decrypt", "false"))
            .and(query_param("teamId", "team_1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "envs": [
                    {"key": "DATABASE_URL", "target": ["production"], "value": "secret"},
                    {"key": "PREVIEW_KEY", "target": ["preview"], "value": "secret"}
                ]
            })))
            .mount(&server)
            .await;

        let provider = Vercel::with_base(&server.uri());
        let client = reqwest::Client::new();
        let target = ResolvedTarget {
            id: "prj_1".to_string(),
            label: "demo".to_string(),
            web_url: "https://vercel.com".to_string(),
            account_id: Some("team_1".to_string()),
        };
        let history = provider
            .history(&client, "token", &target, 3)
            .await
            .unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(history[1].state, DeployState::Failed);
        assert_eq!(
            provider
                .production_env_keys(&client, "token", &target)
                .await
                .unwrap(),
            vec!["DATABASE_URL"]
        );
    }

    #[tokio::test]
    async fn rejects_a_folder_linked_to_another_project_before_deploying() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".vercel");
        std::fs::create_dir(&config).unwrap();
        std::fs::write(config.join("project.json"), r#"{"projectId":"prj_other","orgId":"team_1"}"#).unwrap();
        let server = MockServer::start().await;
        let result = Vercel::with_base(&server.uri())
            .deploy(
                &reqwest::Client::new(), "token", &project(),
                &ProviderLink { external_id: "prj_registered".into(), external_label: None },
                &Value::Null, dir.path(),
            ).await;
        assert_eq!(result.err().unwrap().code, ErrorCode::Config);
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn verifies_production_domains_on_the_exact_new_deployment() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v9/projects/prj_1/domains"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "domains": [
                    {"name": "www.example.test", "verified": true},
                    {"name": "preview.example.test", "verified": true, "gitBranch": "next"},
                    {"name": "example.test", "verified": true, "redirect": "www.example.test"}
                ], "pagination": {"next": null}
            })))
            .expect(1).mount(&server).await;
        Mock::given(method("GET"))
            .and(path("/v13/deployments/demo-new.vercel.app"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "dpl_new", "projectId": "prj_1", "target": "production", "readyState": "READY"
            })))
            .expect(1).mount(&server).await;
        Mock::given(method("GET"))
            .and(path("/v2/deployments/dpl_new/aliases"))
            .and(wiremock::matchers::query_param("teamId", "team_1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "aliases": [{"alias": "www.example.test"}]
            })))
            .expect(1).mount(&server).await;

        let vercel = Vercel::with_base(&server.uri());
        let link = LocalVercelLink { project_id: "prj_1".into(), org_id: "team_1".into() };
        let client = reqwest::Client::new();
        let expected = vercel.production_domains(&client, "token", &link).await.unwrap();
        assert_eq!(expected, ["www.example.test"]);
        let url = "https://demo-new.vercel.app".parse().unwrap();
        let aliases = vercel.verify_production(&client, "token", &link, &url, &expected).await.unwrap();
        assert_eq!(aliases, ["www.example.test"]);
    }
}
