use serde::{Deserialize, Serialize};

use crate::domain::provider::ProviderId;
use crate::git::RepoScan;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum Confidence {
    Exact,
    NameOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    pub provider: ProviderId,
    pub source_file: String,
    pub external_id: Option<String>,
    pub external_label: Option<String>,
    pub confidence: Confidence,
}

pub trait Detector: Send + Sync {
    fn provider(&self) -> ProviderId;
    fn config_files(&self) -> &'static [&'static str];
    fn detect(&self, scan: &RepoScan) -> Option<Detection>;
}

/// Union of every detector's config files, deduplicated. The scanner reads
/// exactly these paths once per project.
pub fn config_files() -> Vec<&'static str> {
    let mut files: Vec<&'static str> = Vec::new();
    for detector in super::registry() {
        files.extend_from_slice(detector.config_files());
    }
    files.sort_unstable();
    files.dedup();
    files
}

pub fn detect_all(scan: &RepoScan) -> Vec<Detection> {
    let mut found: Vec<Detection> = Vec::new();
    for detector in super::registry() {
        let Some(candidate) = detector.detect(scan) else {
            continue;
        };
        match found.iter_mut().find(|item| item.provider == candidate.provider) {
            Some(existing)
                if existing.confidence == Confidence::NameOnly
                    && candidate.confidence == Confidence::Exact =>
            {
                *existing = candidate;
            }
            Some(_) => {}
            None => found.push(candidate),
        }
    }
    found.sort_by_key(|item| {
        ProviderId::ALL
            .iter()
            .position(|provider| *provider == item.provider)
            .unwrap_or(usize::MAX)
    });
    found
}

/// Parses a JSON file, tolerating JSON5 (comments/trailing commas) for .jsonc.
pub(crate) fn json_value(scan: &RepoScan, path: &str) -> Option<serde_json::Value> {
    let raw = scan.files.get(path)?;
    serde_json::from_str(raw)
        .ok()
        .or_else(|| json5::from_str(raw).ok())
}

pub(crate) fn toml_value(scan: &RepoScan, path: &str) -> Option<toml::Value> {
    toml::from_str(scan.files.get(path)?).ok()
}

pub(crate) fn json_string<'a>(value: &'a serde_json::Value, path: &[&str]) -> Option<&'a str> {
    let mut cursor = value;
    for key in path {
        cursor = cursor.get(*key)?;
    }
    cursor.as_str()
}

pub(crate) fn toml_string<'a>(value: &'a toml::Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(|item| item.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::test_support::scan_with;

    #[test]
    fn corrupt_config_is_ignored_without_panic() {
        let scan = scan_with(&[("vercel.json", "{ no json"), ("firebase.json", "<<<")]);
        assert!(detect_all(&scan).is_empty());
    }

    #[test]
    fn dedupes_per_provider_preferring_exact() {
        let scan = scan_with(&[
            (".vercel/project.json", r#"{"projectId":"prj_1"}"#),
            ("vercel.json", "{}"),
        ]);
        let detections = detect_all(&scan);
        assert_eq!(detections.len(), 1);
        assert_eq!(detections[0].confidence, Confidence::Exact);
        assert_eq!(detections[0].external_id.as_deref(), Some("prj_1"));
    }

    #[test]
    fn returns_detections_in_stable_provider_order() {
        let scan = scan_with(&[
            ("fly.toml", "app = \"demo\""),
            ("vercel.json", "{}"),
            (".firebaserc", r#"{"projects":{"default":"demo"}}"#),
        ]);
        let providers: Vec<_> = detect_all(&scan).into_iter().map(|d| d.provider).collect();
        assert_eq!(
            providers,
            vec![
                ProviderId::Vercel,
                ProviderId::Firebase,
                ProviderId::Fly
            ]
        );
    }

    #[test]
    fn config_files_cover_every_provider() {
        let files = config_files();
        for expected in [
            "vercel.json",
            ".vercel/project.json",
            "firebase.json",
            ".firebaserc",
            "netlify.toml",
            ".netlify/state.json",
            "wrangler.toml",
            "wrangler.jsonc",
            "supabase/config.toml",
            "fly.toml",
        ] {
            assert!(files.contains(&expected), "falta {expected}");
        }
    }
}
