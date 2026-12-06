use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::domain::error::{AppError, AppResult, ErrorCode};

const API_BASE: &str = "https://api.github.com";
const USER_AGENT: &str = "MlaGIT/0.1";
const MAX_PAGES: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GithubAccount {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UserDto {
    login: String,
    name: Option<String>,
    avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OrgDto {
    login: String,
}

pub struct GithubClient {
    http: reqwest::Client,
    api: String,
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
        })
    }

    async fn send(&self, pat: &str, url: &str) -> AppResult<reqwest::Response> {
        let token = pat.trim();
        if token.is_empty() {
            return Err(AppError::new(
                ErrorCode::AuthInvalid,
                "no hay token de GitHub configurado",
            ));
        }

        let response = self
            .http
            .get(url)
            .header("authorization", format!("Bearer {token}"))
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28")
            .send()
            .await
            .map_err(|err| {
                AppError::new(ErrorCode::Network, "no se pudo contactar a GitHub")
                    .retryable()
                    .with_details(err.to_string())
            })?;

        if response.status().is_success() {
            return Ok(response);
        }

        let status = response.status();
        let remaining = response
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string();
        let body = response.text().await.unwrap_or_default();
        let details = body.chars().take(400).collect::<String>();

        let error = match status.as_u16() {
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
        Err(error.with_details(details))
    }

    async fn get_json<T: serde::de::DeserializeOwned>(
        &self,
        pat: &str,
        url: &str,
    ) -> AppResult<(T, Option<String>)> {
        let response = self.send(pat, url).await?;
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

    pub async fn verify_token(&self, pat: &str) -> AppResult<GithubAccount> {
        let url = format!("{}/user", self.api);
        let (user, _) = self.get_json::<UserDto>(pat, &url).await?;
        Ok(GithubAccount {
            login: user.login,
            name: user.name,
            avatar_url: user.avatar_url,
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
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn client(server: &MockServer) -> GithubClient {
        GithubClient::with_api_base(&server.uri()).unwrap()
    }

    #[tokio::test]
    async fn verify_token_returns_account() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/user"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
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
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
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
                    .set_body_json(serde_json::json!([{"login": "OrgA"}])),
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
}
