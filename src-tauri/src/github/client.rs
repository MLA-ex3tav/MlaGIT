use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::{Method, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::github_api::{
    CheckRun, CreatePullRequest, CreateRelease, PullRequestDetail, PullRequestSummary, RateLimit,
    ReleaseInfo, WorkflowRun,
};

const API_BASE: &str = "https://api.github.com";
const USER_AGENT: &str = "MlaGIT/0.1";
const MAX_PAGES: usize = 10;
/// GitHub rejects release assets larger than 2 GiB.
const MAX_RELEASE_ASSET_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GithubAccount {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AccountDto {
    login: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OrgDto {
    login: String,
}

#[derive(Debug, Clone)]
pub struct CreatedRepo {
    pub owner: String,
    pub name: String,
    pub clone_url: String,
    pub html_url: String,
    pub default_branch: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreatedRepoDto {
    name: String,
    clone_url: String,
    html_url: String,
    owner: AccountDto,
    #[serde(default)]
    default_branch: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RefDto {
    #[serde(rename = "ref")]
    name: String,
    sha: String,
}

#[derive(Debug, Deserialize)]
struct PullDto {
    number: u32,
    title: String,
    body: Option<String>,
    draft: bool,
    updated_at: String,
    html_url: String,
    user: AccountDto,
    head: RefDto,
    base: RefDto,
}

impl From<PullDto> for PullRequestSummary {
    fn from(pull: PullDto) -> Self {
        Self {
            number: pull.number,
            title: pull.title,
            author: pull.user.login,
            head: pull.head.name,
            base: pull.base.name,
            draft: pull.draft,
            updated_at: pull.updated_at,
            url: pull.html_url,
        }
    }
}

#[derive(Debug, Deserialize)]
struct CheckRunsDto {
    #[serde(default)]
    check_runs: Vec<CheckRunDto>,
}

#[derive(Debug, Deserialize)]
struct CheckRunDto {
    name: String,
    status: String,
    conclusion: Option<String>,
    details_url: Option<String>,
    html_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WorkflowRunsDto {
    #[serde(default)]
    workflow_runs: Vec<WorkflowRunDto>,
}

#[derive(Debug, Deserialize)]
struct WorkflowRunDto {
    id: u64,
    name: String,
    display_title: Option<String>,
    status: String,
    conclusion: Option<String>,
    head_branch: Option<String>,
    event: String,
    created_at: String,
    html_url: String,
    run_number: u32,
}

#[derive(Debug, Deserialize)]
struct ReleaseDto {
    tag_name: String,
    name: Option<String>,
    draft: bool,
    prerelease: bool,
    created_at: String,
    #[serde(default)]
    published_at: Option<String>,
    html_url: String,
    body: Option<String>,
    #[serde(default)]
    upload_url: Option<String>,
}

pub struct GithubClient {
    http: reqwest::Client,
    api: String,
    rate: Arc<Mutex<Option<RateLimit>>>,
}

impl Clone for GithubClient {
    fn clone(&self) -> Self {
        Self {
            http: self.http.clone(),
            api: self.api.clone(),
            rate: Arc::clone(&self.rate),
        }
    }
}

impl GithubClient {
    pub fn new() -> AppResult<Self> {
        Self::with_api_base(API_BASE)
    }

    pub fn with_api_base(base: &str) -> AppResult<Self> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|err| {
                AppError::new(ErrorCode::Internal, "no se pudo crear el cliente HTTP")
                    .with_details(err.to_string())
            })?;
        Ok(Self {
            http,
            api: base.trim_end_matches('/').to_string(),
            rate: Arc::new(Mutex::new(None)),
        })
    }

    pub fn rate_limit(&self) -> Option<RateLimit> {
        self.rate.lock().ok().and_then(|guard| *guard)
    }

    fn capture_rate_limit(&self, headers: &reqwest::header::HeaderMap) {
        let read = |name: &str| {
            headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u32>().ok())
        };
        let (Some(limit), Some(remaining), Some(reset_at)) = (
            read("x-ratelimit-limit"),
            read("x-ratelimit-remaining"),
            read("x-ratelimit-reset"),
        ) else {
            return;
        };
        if let Ok(mut slot) = self.rate.lock() {
            *slot = Some(RateLimit {
                limit,
                remaining,
                reset_at,
            });
        }
    }

    async fn request(
        &self,
        method: Method,
        pat: &str,
        url: &str,
        body: Option<Value>,
    ) -> AppResult<Response> {
        let token = pat.trim();
        if token.is_empty() {
            return Err(AppError::new(
                ErrorCode::AuthInvalid,
                "no hay token de GitHub configurado",
            ));
        }

        let mut builder = self
            .http
            .request(method, url)
            .header("authorization", format!("Bearer {token}"))
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28");
        if let Some(body) = body {
            builder = builder.json(&body);
        }

        let response = builder.send().await.map_err(|err| {
            AppError::new(ErrorCode::Network, "no se pudo contactar a GitHub")
                .retryable()
                .with_details(err.to_string())
        })?;

        self.capture_rate_limit(response.headers());

        if response.status().is_success() {
            return Ok(response);
        }

        let status = response.status().as_u16();
        let remaining = response
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string();
        let details = response
            .text()
            .await
            .unwrap_or_default()
            .chars()
            .take(400)
            .collect::<String>();

        Err(api_error(status, &remaining, details))
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        pat: &str,
        url: &str,
    ) -> AppResult<(T, Option<String>)> {
        let response = self.request(Method::GET, pat, url, None).await?;
        let next = response
            .headers()
            .get("link")
            .and_then(|value| value.to_str().ok())
            .and_then(next_link);
        let body = response.text().await.map_err(|err| {
            AppError::new(ErrorCode::Network, "respuesta de GitHub incompleta")
                .retryable()
                .with_details(err.to_string())
        })?;
        let parsed = serde_json::from_str::<T>(&body).map_err(|err| {
            AppError::new(ErrorCode::Network, "respuesta de GitHub inválida")
                .with_details(err.to_string())
        })?;
        Ok((parsed, next))
    }

    async fn get_single<T: DeserializeOwned>(&self, pat: &str, url: &str) -> AppResult<T> {
        Ok(self.get_json(pat, url).await?.0)
    }

    async fn post_json<T: DeserializeOwned>(
        &self,
        pat: &str,
        url: &str,
        body: Value,
    ) -> AppResult<T> {
        let response = self.request(Method::POST, pat, url, Some(body)).await?;
        let text = response.text().await.map_err(|err| {
            AppError::new(ErrorCode::Network, "respuesta de GitHub incompleta")
                .retryable()
                .with_details(err.to_string())
        })?;
        serde_json::from_str::<T>(&text).map_err(|err| {
            AppError::new(ErrorCode::Network, "respuesta de GitHub inválida")
                .with_details(err.to_string())
        })
    }

    pub async fn verify_token(&self, pat: &str) -> AppResult<GithubAccount> {
        let url = format!("{}/user", self.api);
        let user: AccountDto = self.get_single(pat, &url).await?;
        Ok(GithubAccount {
            login: user.login,
            name: user.name,
            avatar_url: user.avatar_url,
        })
    }

    /// Crea un repositorio vacío en la cuenta autenticada.
    pub async fn create_repo(
        &self,
        pat: &str,
        name: &str,
        private: bool,
    ) -> AppResult<CreatedRepo> {
        let url = format!("{}/user/repos", self.api);
        let body = json!({
            "name": name,
            "private": private,
            "auto_init": false,
        });
        let created: CreatedRepoDto = match self.post_json(pat, &url, body).await {
            Ok(created) => created,
            Err(error) => {
                let already_exists = error.details.as_deref().is_some_and(|details| {
                    let lower = details.to_ascii_lowercase();
                    lower.contains("already_exists") || lower.contains("already exists")
                });
                if error.code == ErrorCode::Config && already_exists {
                    return Err(AppError::new(
                        ErrorCode::Config,
                        "ya existe un repositorio con ese nombre en tu cuenta",
                    )
                    .with_details(error.details.unwrap_or_default()));
                }
                return Err(error);
            }
        };
        Ok(CreatedRepo {
            owner: created.owner.login,
            name: created.name,
            clone_url: created.clone_url,
            html_url: created.html_url,
            default_branch: created.default_branch,
        })
    }

    /// Lowercase, sorted, deduplicated org logins. Follows `Link rel="next"`.
    pub async fn list_orgs(&self, pat: &str) -> AppResult<Vec<String>> {
        let mut url = format!("{}/user/orgs?per_page=100", self.api);
        let mut owners = Vec::new();

        for _ in 0..MAX_PAGES {
            let (page, next) = self.get_json::<Vec<OrgDto>>(pat, &url).await?;
            owners.extend(page.into_iter().map(|org| org.login.to_lowercase()));
            match next {
                Some(next_url) => url = next_url,
                None => break,
            }
        }

        owners.sort();
        owners.dedup();
        Ok(owners)
    }

    pub async fn pulls(
        &self,
        pat: &str,
        owner: &str,
        repo: &str,
        state: &str,
    ) -> AppResult<Vec<PullRequestSummary>> {
        let state = match state {
            "closed" => "closed",
            "all" => "all",
            _ => "open",
        };
        let url = format!(
            "{}/repos/{owner}/{repo}/pulls?state={state}&per_page=50",
            self.api
        );
        let pulls: Vec<PullDto> = self.get_single(pat, &url).await?;
        Ok(pulls.into_iter().map(PullRequestSummary::from).collect())
    }

    pub async fn pull_detail(
        &self,
        pat: &str,
        owner: &str,
        repo: &str,
        number: u32,
    ) -> AppResult<PullRequestDetail> {
        let url = format!("{}/repos/{owner}/{repo}/pulls/{number}", self.api);
        let pull: PullDto = self.get_single(pat, &url).await?;

        let checks_url = format!(
            "{}/repos/{owner}/{repo}/commits/{}/check-runs?per_page=100",
            self.api, pull.head.sha
        );
        let checks = self
            .get_single::<CheckRunsDto>(pat, &checks_url)
            .await
            .map(|response| {
                response
                    .check_runs
                    .into_iter()
                    .map(|check| CheckRun {
                        name: check.name,
                        status: check.status,
                        conclusion: check.conclusion,
                        details_url: check.details_url,
                        html_url: check.html_url,
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        Ok(PullRequestDetail {
            number: pull.number,
            title: pull.title.clone(),
            body: pull.body.clone(),
            author: pull.user.login.clone(),
            head: pull.head.name.clone(),
            base: pull.base.name.clone(),
            draft: pull.draft,
            updated_at: pull.updated_at.clone(),
            url: pull.html_url.clone(),
            checks,
        })
    }

    pub async fn create_pull(
        &self,
        pat: &str,
        owner: &str,
        repo: &str,
        input: &CreatePullRequest,
    ) -> AppResult<PullRequestSummary> {
        let url = format!("{}/repos/{owner}/{repo}/pulls", self.api);
        let body = json!({
            "title": input.title,
            "body": input.body,
            "head": input.head,
            "base": input.base,
            "draft": input.draft,
        });
        let pull: PullDto = self.post_json(pat, &url, body).await?;
        Ok(pull.into())
    }

    pub async fn actions(
        &self,
        pat: &str,
        owner: &str,
        repo: &str,
        limit: u32,
    ) -> AppResult<Vec<WorkflowRun>> {
        let limit = limit.clamp(1, 50);
        let url = format!(
            "{}/repos/{owner}/{repo}/actions/runs?per_page={limit}",
            self.api
        );
        let runs: WorkflowRunsDto = self.get_single(pat, &url).await?;
        Ok(runs
            .workflow_runs
            .into_iter()
            .map(|run| WorkflowRun {
                id: run.id.to_string(),
                title: run.display_title.unwrap_or_else(|| run.name.clone()),
                name: run.name,
                status: run.status,
                conclusion: run.conclusion,
                branch: run.head_branch,
                event: run.event,
                created_at: run.created_at,
                url: run.html_url,
                number: run.run_number,
            })
            .collect())
    }

    fn release_info(release: ReleaseDto) -> ReleaseInfo {
        ReleaseInfo {
            tag: release.tag_name,
            name: release.name,
            draft: release.draft,
            prerelease: release.prerelease,
            created_at: release.published_at.unwrap_or(release.created_at),
            url: release.html_url,
            body: release.body,
        }
    }

    pub async fn releases(
        &self,
        pat: &str,
        owner: &str,
        repo: &str,
    ) -> AppResult<Vec<ReleaseInfo>> {
        let url = format!(
            "{}/repos/{owner}/{repo}/releases?per_page=20",
            self.api
        );
        let releases: Vec<ReleaseDto> = self.get_single(pat, &url).await?;
        let mut releases: Vec<ReleaseInfo> =
            releases.into_iter().map(Self::release_info).collect();
        releases.sort_by(|left, right| right.created_at.cmp(&left.created_at));
        Ok(releases)
    }

    /// Returns the release for `tag` when it already exists.
    pub async fn release_by_tag(
        &self,
        pat: &str,
        owner: &str,
        repo: &str,
        tag: &str,
    ) -> AppResult<Option<(ReleaseInfo, Option<String>)>> {
        let url = format!(
            "{}/repos/{owner}/{repo}/releases/tags/{tag}",
            self.api
        );
        let release = match self.get_single::<ReleaseDto>(pat, &url).await {
            Ok(release) => release,
            Err(error) if error.code == ErrorCode::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let upload_url = release.upload_url.clone();
        Ok(Some((Self::release_info(release), upload_url)))
    }

    pub async fn create_release(
        &self,
        pat: &str,
        owner: &str,
        repo: &str,
        input: &CreateRelease,
    ) -> AppResult<ReleaseInfo> {
        let url = format!("{}/repos/{owner}/{repo}/releases", self.api);
        let body = json!({
            "tag_name": input.tag,
            "name": input.name,
            "body": input.body,
            "draft": input.draft,
            "prerelease": false,
        });
        let release: ReleaseDto = self.post_json(pat, &url, body).await?;
        Ok(Self::release_info(release))
    }

    /// Creates a release (and its tag) on the given commitish.
    pub async fn publish_release(
        &self,
        pat: &str,
        owner: &str,
        repo: &str,
        tag: &str,
        name: &str,
        target_commitish: Option<&str>,
    ) -> AppResult<ReleaseInfo> {
        Ok(self
            .publish_release_with_upload_url(
                pat,
                owner,
                repo,
                tag,
                name,
                target_commitish,
            )
            .await?
            .0)
    }

    /// Same as [`publish_release`] but also returns the asset upload URL.
    pub async fn publish_release_with_upload_url(
        &self,
        pat: &str,
        owner: &str,
        repo: &str,
        tag: &str,
        name: &str,
        target_commitish: Option<&str>,
    ) -> AppResult<(ReleaseInfo, Option<String>)> {
        if let Some(existing) = self.release_by_tag(pat, owner, repo, tag).await? {
            return Ok(existing);
        }

        let url = format!("{}/repos/{owner}/{repo}/releases", self.api);
        let base = json!({
            "tag_name": tag,
            "name": name,
            "draft": false,
            "prerelease": false,
        });
        let release: ReleaseDto = match target_commitish.filter(|target| !target.trim().is_empty()) {
            Some(target) => {
                let mut body = base.clone();
                body["target_commitish"] = json!(target);
                match self.post_json(pat, &url, body).await {
                    Ok(release) => release,
                    Err(error) if is_unknown_target(&error) => {
                        // The branch only exists locally; let GitHub use the
                        // repository's default branch for the tag.
                        self.post_json(pat, &url, base).await?
                    }
                    Err(error) => return Err(error),
                }
            }
            None => self.post_json(pat, &url, base).await?,
        };
        let upload_url = release.upload_url.clone();
        Ok((Self::release_info(release), upload_url))
    }

    /// Uploads a file to a release asset URL (`...{?name,label}`) under an
    /// explicit asset name.
    pub async fn upload_asset(
        &self,
        pat: &str,
        upload_url: &str,
        file: &Path,
        name: &str,
    ) -> AppResult<String> {
        let name = name.trim().replace(['/', '\\'], "-");
        if name.is_empty() {
            return Err(AppError::new(
                ErrorCode::Config,
                "nombre de archivo inválido para GitHub",
            ));
        }
        let size = std::fs::metadata(file)?.len();
        if exceeds_asset_limit(size) {
            return Err(AppError::new(
                ErrorCode::Config,
                format!("{name}: el archivo supera los 2 GB"),
            ));
        }

        let base = upload_url.split('{').next().unwrap_or(upload_url);
        let mut url = reqwest::Url::parse(base).map_err(|err| {
            AppError::new(ErrorCode::Config, "URL de subida de GitHub inválida")
                .with_details(err.to_string())
        })?;
        url.query_pairs_mut().append_pair("name", &name);

        let path = file.to_path_buf();
        let bytes = tokio::task::spawn_blocking(move || std::fs::read(path))
            .await
            .map_err(|err| {
                AppError::new(ErrorCode::Internal, "no se pudo leer el artefacto")
                    .with_details(err.to_string())
            })?
            .map_err(|err| {
                AppError::new(ErrorCode::Io, "no se pudo leer el artefacto")
                    .with_details(err.to_string())
            })?;

        let response = self
            .http
            .post(url)
            .bearer_auth(pat.trim())
            .header("user-agent", USER_AGENT)
            .header("content-type", "application/octet-stream")
            .timeout(Duration::from_secs(300))
            .body(bytes)
            .send()
            .await
            .map_err(|err| {
                AppError::new(ErrorCode::Network, "no se pudo subir el archivo a GitHub")
                    .retryable()
                    .with_details(err.to_string())
            })?;

        if response.status().as_u16() == 422 {
            let remaining = response
                .headers()
                .get("x-ratelimit-remaining")
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_string();
            let details = response
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(400)
                .collect::<String>();
            if details.contains("already_exists") {
                // Idempotent retry: the asset is already attached to the release.
                return Ok(name);
            }
            return Err(api_error(422, &remaining, details));
        }

        if !response.status().is_success() {
            let status = response.status().as_u16();
            let remaining = response
                .headers()
                .get("x-ratelimit-remaining")
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_string();
            let details = response
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(400)
                .collect::<String>();
            return Err(api_error(status, &remaining, details));
        }

        let text = response.text().await.unwrap_or_default();
        Ok(serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|value| {
                value
                    .get("name")
                    .and_then(|name| name.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| name.to_string()))
    }
}

fn is_unknown_target(error: &AppError) -> bool {
    error.code == ErrorCode::Config
        && error
            .details
            .as_deref()
            .unwrap_or_default()
            .to_lowercase()
            .contains("target_commitish")
}

fn exceeds_asset_limit(size: u64) -> bool {
    size > MAX_RELEASE_ASSET_BYTES
}

fn api_error(status: u16, remaining: &str, details: String) -> AppError {
    let error = match status {
        401 => AppError::new(ErrorCode::AuthInvalid, "token de GitHub inválido o expirado"),
        403 if remaining == "0" => {
            AppError::new(ErrorCode::RateLimited, "límite de la API de GitHub alcanzado")
                .retryable()
        }
        403 => AppError::new(
            ErrorCode::AuthInvalid,
            "GitHub rechazó el token (permisos insuficientes)",
        ),
        404 => AppError::new(ErrorCode::NotFound, "recurso de GitHub no encontrado"),
        422 => AppError::new(
            ErrorCode::Config,
            "GitHub rechazó la petición (datos inválidos)",
        ),
        429 => AppError::new(
            ErrorCode::RateLimited,
            "demasiadas peticiones a GitHub",
        )
        .retryable(),
        code if code >= 500 => {
            AppError::new(ErrorCode::Network, "GitHub no está disponible").retryable()
        }
        _ => AppError::new(
            ErrorCode::Config,
            format!("respuesta inesperada de GitHub ({status})"),
        ),
    };
    error.with_details(details)
}

fn next_link(header: &str) -> Option<String> {
    header.split(',').find_map(|part| {
        let part = part.trim();
        if !part.contains("rel=\"next\"") {
            return None;
        }
        let start = part.find('<')? + 1;
        let end = part[start..].find('>')? + start;
        Some(part[start..end].to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{body_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn client(server: &MockServer) -> GithubClient {
        GithubClient::with_api_base(&server.uri()).unwrap()
    }

    fn pull_json(number: u32) -> Value {
        json!({
            "number": number,
            "title": "Add feature",
            "body": "Detalles",
            "draft": false,
            "updated_at": "2026-12-01T10:00:00Z",
            "html_url": format!("https://github.com/mla/demo/pull/{number}"),
            "user": { "login": "mla" },
            "head": { "ref": "feature", "sha": "abc123" },
            "base": { "ref": "main", "sha": "def456" }
        })
    }

    #[tokio::test]
    async fn verify_token_returns_account() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/user"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "login": "mla",
                "name": "MLA",
                "avatar_url": null
            })))
            .mount(&server)
            .await;

        let account = client(&server).verify_token("pat").await.unwrap();
        assert_eq!(account.login, "mla");
        assert_eq!(account.name.as_deref(), Some("MLA"));
    }

    #[tokio::test]
    async fn creates_repository_with_expected_body() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/user/repos"))
            .and(body_json(json!({
                "name": "nuevo-proyecto",
                "private": true,
                "auto_init": false
            })))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({
                "name": "nuevo-proyecto",
                "clone_url": "https://github.com/mla/nuevo-proyecto.git",
                "html_url": "https://github.com/mla/nuevo-proyecto",
                "default_branch": "main",
                "owner": { "login": "mla", "name": "MLA", "avatar_url": null }
            })))
            .mount(&server)
            .await;

        let created = client(&server)
            .create_repo("pat", "nuevo-proyecto", true)
            .await
            .unwrap();
        assert_eq!(created.owner, "mla");
        assert_eq!(created.name, "nuevo-proyecto");
        assert_eq!(created.clone_url, "https://github.com/mla/nuevo-proyecto.git");
        assert_eq!(created.html_url, "https://github.com/mla/nuevo-proyecto");
    }

    #[tokio::test]
    async fn create_repo_reports_existing_name_clearly() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/user/repos"))
            .respond_with(ResponseTemplate::new(422).set_body_json(json!({
                "message": "Validation Failed",
                "errors": [{ "resource": "Repository", "code": "custom", "field": "name", "message": "name already exists on this account" }]
            })))
            .mount(&server)
            .await;
        let err = client(&server)
            .create_repo("pat", "demo", false)
            .await
            .unwrap_err();
        assert!(err.message.contains("ya existe un repositorio"));
    }

    #[tokio::test]
    async fn invalid_token_maps_to_auth_invalid() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/user"))
            .respond_with(ResponseTemplate::new(401).set_body_string("Bad credentials"))
            .mount(&server)
            .await;

        let err = client(&server).verify_token("bad").await.unwrap_err();
        assert_eq!(err.code, ErrorCode::AuthInvalid);
        assert!(!err.retryable);
    }

    #[tokio::test]
    async fn pagination_follows_link_header_and_dedups() {
        let server = MockServer::start().await;
        let page_two = format!("{}/user/orgs-page-2", server.uri());

        Mock::given(method("GET"))
            .and(path("/user/orgs-page-2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([
                {"login": "OrgA"},
                {"login": "OrgB"}
            ])))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/user/orgs"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("link", format!("<{page_two}>; rel=\"next\"").as_str())
                    .set_body_json(json!([{"login": "OrgA"}])),
            )
            .mount(&server)
            .await;

        let orgs = client(&server).list_orgs("pat").await.unwrap();
        assert_eq!(orgs, vec!["orga".to_string(), "orgb".to_string()]);
    }

    #[tokio::test]
    async fn server_error_is_retryable_network() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/user"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        let err = client(&server).verify_token("pat").await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Network);
        assert!(err.retryable);
    }

    #[test]
    fn parses_next_link() {
        let header = "<https://api.github.com/user/orgs?page=2>; rel=\"next\", <https://api.github.com/user/orgs?page=5>; rel=\"last\"";
        assert_eq!(
            next_link(header).as_deref(),
            Some("https://api.github.com/user/orgs?page=2")
        );
        assert_eq!(next_link("<x>; rel=\"prev\""), None);
    }

    #[tokio::test]
    async fn lists_open_pulls() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/mla/demo/pulls"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([pull_json(12)])))
            .mount(&server)
            .await;

        let pulls = client(&server)
            .pulls("pat", "mla", "demo", "open")
            .await
            .unwrap();
        assert_eq!(pulls.len(), 1);
        assert_eq!(pulls[0].number, 12);
        assert_eq!(pulls[0].head, "feature");
        assert_eq!(pulls[0].author, "mla");
        assert!(!pulls[0].draft);
    }

    #[tokio::test]
    async fn pull_detail_includes_checks() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/mla/demo/pulls/12"))
            .respond_with(ResponseTemplate::new(200).set_body_json(pull_json(12)))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/repos/mla/demo/commits/abc123/check-runs"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "total_count": 1,
                "check_runs": [{
                    "name": "build",
                    "status": "completed",
                    "conclusion": "success",
                    "details_url": "https://ci.example/1",
                    "html_url": "https://github.com/mla/demo/runs/1"
                }]
            })))
            .mount(&server)
            .await;

        let detail = client(&server)
            .pull_detail("pat", "mla", "demo", 12)
            .await
            .unwrap();
        assert_eq!(detail.checks.len(), 1);
        assert_eq!(detail.checks[0].name, "build");
        assert_eq!(detail.checks[0].conclusion.as_deref(), Some("success"));
    }

    #[tokio::test]
    async fn pull_detail_survives_missing_checks() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/mla/demo/pulls/12"))
            .respond_with(ResponseTemplate::new(200).set_body_json(pull_json(12)))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/repos/mla/demo/commits/abc123/check-runs"))
            .respond_with(ResponseTemplate::new(403).set_body_string("no permission"))
            .mount(&server)
            .await;

        let detail = client(&server)
            .pull_detail("pat", "mla", "demo", 12)
            .await
            .unwrap();
        assert!(detail.checks.is_empty());
        assert_eq!(detail.title, "Add feature");
    }

    #[tokio::test]
    async fn creates_pull_with_expected_body() {
        let server = MockServer::start().await;
        let response = pull_json(13);
        Mock::given(method("POST"))
            .and(path("/repos/mla/demo/pulls"))
            .and(body_json(json!({
                "title": "Nueva",
                "body": "Hola",
                "head": "feature/x",
                "base": "main",
                "draft": true
            })))
            .respond_with(ResponseTemplate::new(201).set_body_json(response))
            .mount(&server)
            .await;

        let created = client(&server)
            .create_pull(
                "pat",
                "mla",
                "demo",
                &CreatePullRequest {
                    title: "Nueva".to_string(),
                    body: Some("Hola".to_string()),
                    head: "feature/x".to_string(),
                    base: "main".to_string(),
                    draft: true,
                },
            )
            .await
            .unwrap();
        assert_eq!(created.number, 13);
    }

    #[tokio::test]
    async fn lists_actions_and_releases() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/mla/demo/actions/runs"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "workflow_runs": [{
                    "id": 12345678901u64,
                    "name": "CI",
                    "display_title": "Fix build",
                    "status": "completed",
                    "conclusion": "success",
                    "head_branch": "main",
                    "event": "push",
                    "created_at": "2026-12-01T10:00:00Z",
                    "html_url": "https://github.com/mla/demo/actions/runs/1",
                    "run_number": 42
                }]
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/repos/mla/demo/releases"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
                "tag_name": "v1.0.0",
                "name": "Uno",
                "draft": false,
                "prerelease": false,
                "created_at": "2026-12-01T10:00:00Z",
                "html_url": "https://github.com/mla/demo/releases/tag/v1.0.0",
                "body": "Notas"
            }])))
            .mount(&server)
            .await;

        let client = client(&server);
        let runs = client.actions("pat", "mla", "demo", 10).await.unwrap();
        assert_eq!(runs[0].id, "12345678901");
        assert_eq!(runs[0].title, "Fix build");
        assert_eq!(runs[0].number, 42);

        let releases = client.releases("pat", "mla", "demo").await.unwrap();
        assert_eq!(releases[0].tag, "v1.0.0");
        assert_eq!(releases[0].name.as_deref(), Some("Uno"));
    }

    #[tokio::test]
    async fn sorts_releases_by_publication_date() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/mla/demo/releases"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([
                {
                    "tag_name": "1.0.3",
                    "name": "1.0.3",
                    "draft": false,
                    "prerelease": false,
                    "created_at": "2026-12-04T18:18:45Z",
                    "published_at": "2026-12-04T18:18:55Z",
                    "html_url": "https://github.com/mla/demo/releases/tag/1.0.3",
                    "body": null
                },
                {
                    "tag_name": "1.0.4",
                    "name": "1.0.4",
                    "draft": false,
                    "prerelease": false,
                    "created_at": "2026-08-10T20:55:05Z",
                    "published_at": "2026-12-07T05:37:45Z",
                    "html_url": "https://github.com/mla/demo/releases/tag/1.0.4",
                    "body": null
                }
            ])))
            .mount(&server)
            .await;

        let releases = client(&server)
            .releases("pat", "mla", "demo")
            .await
            .unwrap();
        assert_eq!(releases[0].tag, "1.0.4");
        assert_eq!(releases[0].created_at, "2026-12-07T05:37:45Z");
        assert_eq!(releases[1].tag, "1.0.3");
    }

    #[tokio::test]
    async fn creates_release() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/repos/mla/demo/releases"))
            .and(body_json(json!({
                "tag_name": "v2.0.0",
                "name": "Dos",
                "body": null,
                "draft": true,
                "prerelease": false
            })))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({
                "tag_name": "v2.0.0",
                "name": "Dos",
                "draft": true,
                "prerelease": false,
                "created_at": "2026-12-01T10:00:00Z",
                "html_url": "https://github.com/mla/demo/releases/tag/v2.0.0",
                "body": null
            })))
            .mount(&server)
            .await;

        let release = client(&server)
            .create_release(
                "pat",
                "mla",
                "demo",
                &CreateRelease {
                    tag: "v2.0.0".to_string(),
                    name: Some("Dos".to_string()),
                    body: None,
                    draft: true,
                },
            )
            .await
            .unwrap();
        assert_eq!(release.tag, "v2.0.0");
        assert!(release.draft);
    }

    #[tokio::test]
    async fn captures_rate_limit_headers() {        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/user"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("x-ratelimit-limit", "5000")
                    .insert_header("x-ratelimit-remaining", "4321")
                    .insert_header("x-ratelimit-reset", "1767225600")
                    .set_body_json(json!({ "login": "mla" })),
            )
            .mount(&server)
            .await;

        let client = client(&server);
        assert!(client.rate_limit().is_none());
        client.verify_token("pat").await.unwrap();
        let rate = client.rate_limit().unwrap();
        assert_eq!(rate.limit, 5000);
        assert_eq!(rate.remaining, 4321);
        assert_eq!(rate.reset_at, 1767225600);
    }

    #[tokio::test]
    async fn publishes_a_release_on_a_target_branch() {        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/repos/mla/demo/releases"))
            .and(body_json(json!({
                "tag_name": "v1.2.3",
                "name": "v1.2.3",
                "draft": false,
                "prerelease": false,
                "target_commitish": "main"
            })))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({
                "tag_name": "v1.2.3",
                "name": "v1.2.3",
                "draft": false,
                "prerelease": false,
                "created_at": "2026-12-01T10:00:00Z",
                "html_url": "https://github.com/mla/demo/releases/tag/v1.2.3",
                "body": null
            })))
            .mount(&server)
            .await;

        let release = client(&server)
            .publish_release("pat", "mla", "demo", "v1.2.3", "v1.2.3", Some("main"))
            .await
            .unwrap();
        assert_eq!(release.tag, "v1.2.3");
    }

    #[tokio::test]
    async fn falls_back_to_the_default_branch_when_the_target_is_missing() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/repos/mla/demo/releases"))
            .and(body_json(json!({
                "tag_name": "v1.2.3",
                "name": "v1.2.3",
                "draft": false,
                "prerelease": false,
                "target_commitish": "master"
            })))
            .respond_with(ResponseTemplate::new(422).set_body_json(json!({
                "message": "Validation Failed",
                "errors": [{ "resource": "Release", "code": "invalid", "field": "target_commitish" }]
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/repos/mla/demo/releases"))
            .and(body_json(json!({
                "tag_name": "v1.2.3",
                "name": "v1.2.3",
                "draft": false,
                "prerelease": false
            })))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({
                "tag_name": "v1.2.3",
                "name": "v1.2.3",
                "draft": false,
                "prerelease": false,
                "created_at": "2026-12-10T00:00:00Z",
                "html_url": "https://github.com/mla/demo/releases/tag/v1.2.3",
                "body": null
            })))
            .mount(&server)
            .await;

        let release = client(&server)
            .publish_release("pat", "mla", "demo", "v1.2.3", "v1.2.3", Some("master"))
            .await
            .unwrap();
        assert_eq!(release.tag, "v1.2.3");
    }

    #[tokio::test]
    async fn uploads_a_release_asset() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/repos/mla/demo/releases/1/assets"))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({
                "name": "app_1.0.0_x64.msi"
            })))
            .mount(&server)
            .await;

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("app_1.0.0_x64.msi");
        std::fs::write(&file, b"installer").unwrap();

        let upload_url = format!(
            "{}/repos/mla/demo/releases/1/assets{{?name,label}}",
            server.uri()
        );
        let name = client(&server)
            .upload_asset("pat", &upload_url, &file, "demo-1.0.0.msi")
            .await
            .unwrap();
        assert_eq!(name, "app_1.0.0_x64.msi");
    }

    #[tokio::test]
    async fn reuses_an_existing_release() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/mla/demo/releases/tags/v1.2.3"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "tag_name": "v1.2.3",
                "name": "v1.2.3",
                "draft": false,
                "prerelease": false,
                "created_at": "2026-08-10T20:55:05Z",
                "published_at": "2026-12-07T05:37:45Z",
                "html_url": "https://github.com/mla/demo/releases/tag/v1.2.3",
                "body": null,
                "upload_url": "https://uploads.github.com/repos/mla/demo/releases/1/assets{?name,label}"
            })))
            .mount(&server)
            .await;

        let (release, upload_url) = client(&server)
            .publish_release_with_upload_url(
                "pat", "mla", "demo", "v1.2.3", "v1.2.3", Some("main"),
            )
            .await
            .unwrap();

        assert_eq!(release.tag, "v1.2.3");
        assert_eq!(release.created_at, "2026-12-07T05:37:45Z");
        assert!(upload_url.is_some());
    }

    #[tokio::test]
    async fn treats_duplicate_assets_as_uploaded() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/repos/mla/demo/releases/1/assets"))
            .respond_with(ResponseTemplate::new(422).set_body_json(json!({
                "message": "Validation Failed",
                "errors": [{ "resource": "ReleaseAsset", "code": "already_exists", "field": "name" }]
            })))
            .mount(&server)
            .await;

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("demo-1.0.0.msi");
        std::fs::write(&file, b"installer").unwrap();
        let upload_url = format!(
            "{}/repos/mla/demo/releases/1/assets{{?name,label}}",
            server.uri()
        );

        let name = client(&server)
            .upload_asset("pat", &upload_url, &file, "demo-1.0.0.msi")
            .await
            .unwrap();
        assert_eq!(name, "demo-1.0.0.msi");
    }

    #[test]
    fn asset_limit_matches_githubs_two_gib() {
        // Installers above 200 MB (e.g. a 291 MB Electron setup) must upload.
        assert!(!exceeds_asset_limit(291_152_727));
        assert!(!exceeds_asset_limit(MAX_RELEASE_ASSET_BYTES));
        assert!(exceeds_asset_limit(MAX_RELEASE_ASSET_BYTES + 1));
    }
}
