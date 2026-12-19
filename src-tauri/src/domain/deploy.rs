use serde::{Deserialize, Serialize};

use crate::domain::provider::ProviderId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum DeployState {
    Success,
    Building,
    Queued,
    Failed,
    Canceled,
    Unknown,
}

impl DeployState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Building => "building",
            Self::Queued => "queued",
            Self::Failed => "failed",
            Self::Canceled => "canceled",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DeployCard {
    pub provider: ProviderId,
    pub external_label: Option<String>,
    pub web_url: Option<String>,
    pub state: DeployState,
    pub deploy_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel_id: Option<String>,
    pub commit_sha: Option<String>,
    pub commit_message: Option<String>,
    pub created_at: Option<String>,
    pub checked_at: Option<String>,
    pub configured: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: ProviderId,
    pub display_name: String,
    pub enabled: bool,
    pub has_token: bool,
    pub account_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProviderHealth {
    pub ok: bool,
    pub account_label: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DetectedCredential {
    pub provider: ProviderId,
    pub source: String,
    pub masked: String,
}
