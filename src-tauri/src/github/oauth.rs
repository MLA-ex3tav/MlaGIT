use std::time::Duration;

use serde::Deserialize;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::github_api::DeviceCode;

const GITHUB_WEB: &str = "https://github.com";
const SCOPES: &str = "repo workflow read:org";
const ACCEPT_JSON: &str = "application/json";

#[derive(Debug)]
pub enum TokenPoll {
    Pending,
    SlowDown,
    Expired,
    Denied,
    Error(String),
    Complete(String),
}

#[derive(Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u32,
    interval: u32,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

fn http() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("MlaGIT")
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| {
            AppError::new(ErrorCode::Internal, "no se pudo crear el cliente HTTP")
                .with_details(error.to_string())
        })
}

/// Starts the GitHub Device Flow. `client_id` is the public Client ID of an
/// OAuth App with Device Flow enabled; no client secret is needed.
pub async fn start(client_id: &str) -> AppResult<DeviceCode> {
    start_at(GITHUB_WEB, client_id).await
}

pub async fn start_at(base: &str, client_id: &str) -> AppResult<DeviceCode> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err(AppError::new(
            ErrorCode::Config,
            "falta el Client ID de la OAuth App de GitHub",
        ));
    }

    let response = http()?
        .post(format!("{base}/login/device/code"))
        .header("accept", ACCEPT_JSON)
        .form(&[("client_id", client_id), ("scope", SCOPES)])
        .send()
        .await
        .map_err(|error| {
            AppError::new(
                ErrorCode::Network,
                "no se pudo iniciar el login de GitHub",
            )
            .retryable()
            .with_details(error.to_string())
        })?;

    if !response.status().is_success() {
        let status = response.status().as_u16();
        let details = response.text().await.unwrap_or_default();
        return Err(AppError::new(
            ErrorCode::AuthInvalid,
            format!("GitHub rechazó el inicio de sesión (HTTP {status})"),
        )
        .with_details(details.chars().take(300).collect::<String>()));
    }

    let code: DeviceCodeResponse = response.json().await.map_err(|error| {
        AppError::new(
            ErrorCode::Network,
            "GitHub devolvió una respuesta de login inválida",
        )
        .with_details(error.to_string())
    })?;

    Ok(DeviceCode {
        device_code: code.device_code,
        user_code: code.user_code,
        verification_uri: code.verification_uri,
        expires_in: code.expires_in,
        interval: code.interval,
    })
}

/// Polls the token endpoint. The frontend repeats this call every
/// `interval` seconds while the user authorizes the app.
pub async fn poll(client_id: &str, device_code: &str) -> AppResult<TokenPoll> {
    poll_at(GITHUB_WEB, client_id, device_code).await
}

pub async fn poll_at(
    base: &str,
    client_id: &str,
    device_code: &str,
) -> AppResult<TokenPoll> {
    let client_id = client_id.trim();
    if client_id.is_empty() || device_code.trim().is_empty() {
        return Err(AppError::new(
            ErrorCode::Config,
            "faltan datos del login de GitHub",
        ));
    }

    let response = http()?
        .post(format!("{base}/login/oauth/access_token"))
        .header("accept", ACCEPT_JSON)
        .form(&[
            ("client_id", client_id),
            ("device_code", device_code),
            (
                "grant_type",
                "urn:ietf:params:oauth:grant-type:device_code",
            ),
        ])
        .send()
        .await
        .map_err(|error| {
            AppError::new(
                ErrorCode::Network,
                "no se pudo consultar la autorización de GitHub",
            )
            .retryable()
            .with_details(error.to_string())
        })?;

    let status = response.status().as_u16();
    let text = response.text().await.unwrap_or_default();
    let parsed: TokenResponse = match serde_json::from_str(&text) {
        Ok(parsed) => parsed,
        Err(_) => {
            return Err(AppError::new(
                ErrorCode::Network,
                format!(
                    "GitHub devolvió una respuesta inválida (HTTP {status})"
                ),
            )
            .with_details(text.chars().take(300).collect::<String>()));
        }
    };

    if let Some(token) = parsed.access_token.filter(|token| !token.trim().is_empty()) {
        return Ok(TokenPoll::Complete(token));
    }

    match parsed.error.as_deref() {
        Some("authorization_pending") => Ok(TokenPoll::Pending),
        Some("slow_down") => Ok(TokenPoll::SlowDown),
        Some("expired_token") => Ok(TokenPoll::Expired),
        Some("access_denied") => Ok(TokenPoll::Denied),
        Some(other) => Ok(TokenPoll::Error(
            parsed
                .error_description
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| other.to_string()),
        )),
        None => Ok(TokenPoll::Error(
            parsed
                .error_description
                .unwrap_or_else(|| "respuesta de autorización vacía".to_string()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn starts_the_device_flow() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/login/device/code"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "device_code": "device-123",
                "user_code": "ABCD-1234",
                "verification_uri": "https://github.com/login/device",
                "expires_in": 900,
                "interval": 5
            })))
            .mount(&server)
            .await;

        let code = start_at(&server.uri(), "client-id").await.unwrap();
        assert_eq!(code.user_code, "ABCD-1234");
        assert_eq!(code.interval, 5);
        assert_eq!(code.verification_uri, "https://github.com/login/device");
    }

    #[tokio::test]
    async fn polls_pending_and_complete() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/login/oauth/access_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "error": "authorization_pending",
                "error_description": "Pending"
            })))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/login/oauth/access_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "gho_test",
                "token_type": "bearer",
                "scope": "repo,workflow,read:org"
            })))
            .mount(&server)
            .await;

        let pending = poll_at(&server.uri(), "client-id", "device-123")
            .await
            .unwrap();
        assert!(matches!(pending, TokenPoll::Pending));

        let complete = poll_at(&server.uri(), "client-id", "device-123")
            .await
            .unwrap();
        match complete {
            TokenPoll::Complete(token) => assert_eq!(token, "gho_test"),
            other => panic!("esperaba Complete, recibí {other:?}"),
        }
    }

    #[tokio::test]
    async fn rejects_an_empty_client_id_before_network() {
        let error = start_at("http://127.0.0.1:1", "  ").await.unwrap_err();
        assert_eq!(error.code, ErrorCode::Config);
    }
}
