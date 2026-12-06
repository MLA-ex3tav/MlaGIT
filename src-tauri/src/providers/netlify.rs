use crate::domain::provider::ProviderId;
use crate::git::RepoScan;

use super::detect::{json_string, json_value, toml_value, Confidence, Detection, Detector};

pub struct Netlify;

impl Detector for Netlify {
    fn provider(&self) -> ProviderId {
        ProviderId::Netlify
    }

    fn config_files(&self) -> &'static [&'static str] {
        &[".netlify/state.json", "netlify.toml"]
    }

    fn detect(&self, scan: &RepoScan) -> Option<Detection> {
        if let Some(state) = json_value(scan, ".netlify/state.json") {
            if let Some(site_id) = json_string(&state, &["siteId"]) {
                return Some(Detection {
                    provider: ProviderId::Netlify,
                    source_file: ".netlify/state.json".to_string(),
                    external_id: Some(site_id.to_string()),
                    external_label: Some(site_id.to_string()),
                    confidence: Confidence::Exact,
                });
            }
        }

        toml_value(scan, "netlify.toml").map(|_| Detection {
            provider: ProviderId::Netlify,
            source_file: "netlify.toml".to_string(),
            external_id: None,
            external_label: None,
            confidence: Confidence::NameOnly,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::test_support::scan_with;

    #[test]
    fn detects_site_id_from_state_json() {
        let scan = scan_with(&[(".netlify/state.json", r#"{"siteId":"abc-123"}"#)]);
        let detection = Netlify.detect(&scan).unwrap();
        assert_eq!(detection.external_id.as_deref(), Some("abc-123"));
        assert_eq!(detection.confidence, Confidence::Exact);
    }

    #[test]
    fn detects_name_only_from_toml() {
        let scan = scan_with(&[("netlify.toml", "[build]\ncommand = \"npm run build\"\n")]);
        let detection = Netlify.detect(&scan).unwrap();
        assert_eq!(detection.confidence, Confidence::NameOnly);
    }

    #[test]
    fn ignores_invalid_toml() {
        let scan = scan_with(&[("netlify.toml", "[build")]);
        assert!(Netlify.detect(&scan).is_none());
    }
}
