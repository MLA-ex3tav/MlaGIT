use reqwest::Response;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;

pub async fn get(
    client: &reqwest::Client,
    token: &str,
    url: &str,
    provider: ProviderId,
) -> AppResult<Response> {
    let response = client
        .get(url)
        .bearer_auth(token)
        .header("user-agent", "MlaGIT/0.1")
        .send()
        .await
        .map_err(|err| {
            AppError::new(
                ErrorCode::Network,
                format!("{}: no se pudo contactar con la API", provider.display_name()),
            )
            .retryable()
            .with_details(err.to_string())
        })?;
    ensure_success(response, provider).await
}

pub async fn get_json<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    token: &str,
    url: &str,
    provider: ProviderId,
) -> AppResult<T> {
    let response = get(client, token, url, provider).await?;
    response.json::<T>().await.map_err(|err| {
        AppError::new(
            ErrorCode::Network,
            format!(
                "{}: respuesta de la API inválida",
                provider.display_name()
            ),
        )
        .with_details(err.to_string())
    })
}

pub async fn post_json<T, B>(
    client: &reqwest::Client,
    token: &str,
    url: &str,
    provider: ProviderId,
    body: &B,
) -> AppResult<T>
where
    T: serde::de::DeserializeOwned,
    B: serde::Serialize + ?Sized,
{
    let response = client
        .post(url)
        .bearer_auth(token)
        .header("user-agent", "MlaGIT/0.1")
        .json(body)
        .send()
        .await
        .map_err(|err| {
            AppError::new(
                ErrorCode::Network,
                format!("{}: no se pudo contactar con la API", provider.display_name()),
            )
            .retryable()
            .with_details(err.to_string())
        })?;
    let response = ensure_success(response, provider).await?;
    response.json::<T>().await.map_err(|err| {
        AppError::new(
            ErrorCode::Network,
            format!("{}: respuesta de la API inválida", provider.display_name()),
        )
        .with_details(err.to_string())
    })
}

pub async fn post_empty<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    token: &str,
    url: &str,
    provider: ProviderId,
) -> AppResult<T> {
    let response = send_without_body(client.post(url), token, provider).await?;
    response.json::<T>().await.map_err(|err| {
        AppError::new(
            ErrorCode::Network,
            format!("{}: respuesta de la API inválida", provider.display_name()),
        )
        .with_details(err.to_string())
    })
}

pub async fn send_without_body(
    request: reqwest::RequestBuilder,
    token: &str,
    provider: ProviderId,
) -> AppResult<Response> {
    let response = request
        .bearer_auth(token)
        .header("user-agent", "MlaGIT/0.1")
        .send()
        .await
        .map_err(|err| {
            AppError::new(
                ErrorCode::Network,
                format!("{}: no se pudo contactar con la API", provider.display_name()),
            )
            .retryable()
            .with_details(err.to_string())
        })?;
    ensure_success(response, provider).await
}

async fn ensure_success(
    response: Response,
    provider: ProviderId,
) -> AppResult<Response> {
    if response.status().is_success() {
        return Ok(response);
    }

    let status = response.status().as_u16();
    let details = response
        .text()
        .await
        .unwrap_or_default()
        .chars()
        .take(400)
        .collect::<String>();

    let name = provider.display_name();
    let error = match status {
        401 | 403 => AppError::new(
            ErrorCode::AuthInvalid,
            format!("{name}: token inválido o sin permisos"),
        ),
        404 => AppError::new(
            ErrorCode::NotFound,
            format!("{name}: no se encontró el recurso"),
        ),
        400 | 422 => AppError::new(
            ErrorCode::Config,
            format!("{name}: la API rechazó la petición"),
        ),
        429 => AppError::new(
            ErrorCode::RateLimited,
            format!("{name}: límite de peticiones alcanzado"),
        )
        .retryable(),
        code if code >= 500 => {
            AppError::new(ErrorCode::Network, format!("{name}: servicio no disponible"))
                .retryable()
        }
        _ => AppError::new(
            ErrorCode::Config,
            format!("{name}: respuesta inesperada ({status})"),
        ),
    };
    Err(error.with_details(details))
}
