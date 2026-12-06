use serde::{Deserialize, Serialize};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::secrets::{SecretStore, GITHUB_LOGIN, GITHUB_PAT};

use super::client::{GithubAccount, GithubClient};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Allowlist {
    pub owners: Vec<String>,
}

pub fn is_allowed(owner: &str, allowlist: &[String]) -> bool {
    let needle = owner.trim().to_lowercase();
    allowlist
        .iter()
        .any(|candidate| candidate.trim().to_lowercase() == needle)
}

/// Verifies the token, resolves every org, and only then persists the
/// credentials: a failed request must never leave a half-built allowlist.
pub async fn connect(
    store: &dyn SecretStore,
    client: &GithubClient,
    pat: &str,
) -> AppResult<(GithubAccount, Allowlist)> {
    let token = pat.trim();
    if token.is_empty() {
        return Err(AppError::new(
            ErrorCode::AuthInvalid,
            "el token de GitHub está vacío",
        ));
    }

    let account = client.verify_token(token).await?;
    let mut owners = client.list_orgs(token).await?;
    owners.push(account.login.to_lowercase());
    owners.sort();
    owners.dedup();

    store.set(GITHUB_PAT, token)?;
    store.set(GITHUB_LOGIN, &account.login)?;

    Ok((account, Allowlist { owners }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemoryStore;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn is_allowed_is_case_insensitive() {
        let allowlist = vec!["mla".to_string(), "acme".to_string()];
        assert!(is_allowed("MLA", &allowlist));
        assert!(is_allowed(" Acme ", &allowlist));
        assert!(!is_allowed("otro", &allowlist));
        assert!(!is_allowed("mla", &[]));
    }

    #[tokio::test]
    async fn connect_stores_token_after_success() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/user"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "login": "MLA", "name": null, "avatar_url": null
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/user/orgs"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                {"login": "Acme"}
            ])))
            .mount(&server)
            .await;

        let store = MemoryStore::default();
        let client = GithubClient::with_api_base(&server.uri()).unwrap();
        let (account, allowlist) = connect(&store, &client, " ghp_test ").await.unwrap();

        assert_eq!(account.login, "MLA");
        assert_eq!(allowlist.owners, vec!["acme", "mla"]);
        assert_eq!(store.get(GITHUB_PAT).unwrap().as_deref(), Some("ghp_test"));
        assert_eq!(store.get(GITHUB_LOGIN).unwrap().as_deref(), Some("MLA"));
    }

    #[tokio::test]
    async fn failed_org_lookup_does_not_store_anything() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/user"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "login": "mla", "name": null, "avatar_url": null
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/user/orgs"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        let store = MemoryStore::default();
        let client = GithubClient::with_api_base(&server.uri()).unwrap();
        let result = connect(&store, &client, "ghp_test").await;

        assert!(result.is_err());
        assert_eq!(store.get(GITHUB_PAT).unwrap(), None);
        assert_eq!(store.get(GITHUB_LOGIN).unwrap(), None);
    }

    #[tokio::test]
    async fn empty_token_fails_before_network() {
        let store = MemoryStore::default();
        let client = GithubClient::with_api_base("http://127.0.0.1:1").unwrap();
        let err = connect(&store, &client, "   ").await.unwrap_err();
        assert_eq!(err.code, ErrorCode::AuthInvalid);
    }
}
