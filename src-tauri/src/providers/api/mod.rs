pub mod cloudflare;
pub mod fly;
pub mod http;
pub mod netlify;
pub mod supabase;
pub mod vercel;

use async_trait::async_trait;
use reqwest::Client;
use serde_json::Value;

use crate::domain::deploy::DeployState;
use crate::domain::error::AppResult;
use crate::domain::provider::ProviderId;

pub struct ProviderProject {
    pub name: String,
    pub owner: Option<String>,
    pub repo: Option<String>,
}

#[derive(Debug)]
pub struct ProviderLink {
    pub external_id: String,
    pub external_label: Option<String>,
}

#[derive(Debug)]
pub struct ResolvedTarget {
    pub id: String,
    pub label: String,
    pub web_url: String,
    pub account_id: Option<String>,
}

#[derive(Debug)]
pub struct DeploySnapshot {
    pub state: DeployState,
    pub deploy_url: Option<String>,
    pub commit_sha: Option<String>,
    pub commit_message: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug)]
pub struct ProviderAccount {
    pub label: String,
    pub config: Option<Value>,
}

#[async_trait]
pub trait DeployProvider: Send + Sync {
    fn id(&self) -> ProviderId;

    async fn verify(&self, http: &Client, token: &str) -> AppResult<ProviderAccount>;

    async fn resolve(
        &self,
        http: &Client,
        token: &str,
        project: &ProviderProject,
        link: &ProviderLink,
        config: &Value,
    ) -> AppResult<ResolvedTarget>;

    async fn status(
        &self,
        http: &Client,
        token: &str,
        target: &ResolvedTarget,
        config: &Value,
    ) -> AppResult<DeploySnapshot>;
}

pub fn provider_for(id: ProviderId) -> Option<Box<dyn DeployProvider>> {
    Some(match id {
        ProviderId::Vercel => Box::new(vercel::Vercel::new()),
        ProviderId::Netlify => Box::new(netlify::Netlify::new()),
        ProviderId::Cloudflare => Box::new(cloudflare::Cloudflare::new()),
        ProviderId::Supabase => Box::new(supabase::Supabase::new()),
        ProviderId::Fly => Box::new(fly::Fly::new()),
    })
}
