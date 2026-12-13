use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::domain::provider::ProviderId;

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentCommands {
    pub dev: Option<String>,
    pub build: Option<String>,
    pub test: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentInfo {
    pub runtime: String,
    pub version: Option<String>,
    pub system_version: Option<String>,
    pub version_mismatch: Option<String>,
    pub package_manager: Option<String>,
    pub commands: EnvironmentCommands,
    pub env: BTreeMap<String, String>,
    pub port: Option<u16>,
    pub auto_port: bool,
    pub manifest_path: Option<String>,
    pub manifest_error: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EnvSessionStatus {
    pub running: bool,
    pub action: Option<String>,
    pub command: Option<String>,
    pub pid: Option<u32>,
    pub log_path: Option<String>,
    pub port: Option<u16>,
    pub started_at: Option<String>,
    pub runtime: Option<String>,
    pub runtime_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BuildInfo {
    pub version: Option<String>,
    pub kind: String,
    pub framework: String,
    pub build_command: Option<String>,
    pub dev_command: Option<String>,
    pub dev_url: Option<String>,
    pub is_web: bool,
    pub web_providers: Vec<ProviderId>,
    pub requires_signing: bool,
    pub signing_configured: bool,
    pub signing_candidates: Vec<SigningCandidate>,
    pub last_compiled_version: Option<String>,
    pub last_compiled_at: Option<String>,
    pub last_compiled_dir: Option<String>,
    pub compiled_versions: Vec<CompiledVersion>,
    pub environment: EnvironmentInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CompiledVersion {
    pub version: String,
    pub built_at: Option<String>,
    pub dir: String,
    pub artifacts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SigningCandidate {
    pub path: String,
    pub public_key: Option<String>,
    pub matches_project: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedSigning {
    pub path: String,
    pub public_key: String,
    pub config_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BuildResult {
    pub success: bool,
    pub command: String,
    pub output: String,
    pub duration_ms: u32,
    pub exit_code: Option<i32>,
    pub artifacts: Vec<String>,
    pub artifacts_dir: Option<String>,
}

/// A file that will be uploaded to a GitHub release under `name`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAsset {
    pub path: std::path::PathBuf,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseFilePreview {
    pub name: String,
    pub size: Option<u32>,
    pub generated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReleasePreview {
    pub tag: String,
    pub files: Vec<ReleaseFilePreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WebPreview {
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DevStatus {
    pub running: bool,
    pub pid: Option<u32>,
    pub log_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDeployResult {
    pub provider: ProviderId,
    pub triggered: bool,
    pub message: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LastVersion {
    pub version: Option<String>,
    pub source: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSimulation {
    pub endpoint: String,
    pub reachable: bool,
    pub current_version: Option<String>,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    pub published_at: Option<String>,
    pub update_available: bool,
    pub platform: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u32>,
    pub signature_key_id: Option<String>,
    pub public_key_id: Option<String>,
    pub key_matches: bool,
    pub signature_valid: bool,
    pub notes: Option<String>,
    pub error: Option<String>,
}
