use crate::domain::provider::ProviderId;
use crate::git::RepoScan;

use super::detect::{toml_string, toml_value, Confidence, Detection, Detector};

pub struct Fly;

impl Detector for Fly {
    fn provider(&self) -> ProviderId {
        ProviderId::Fly
    }

    fn config_files(&self) -> &'static [&'static str] {
        &["fly.toml"]
    }

    fn detect(&self, scan: &RepoScan) -> Option<Detection> {
        let config = toml_value(scan, "fly.toml")?;
        let app = toml_string(&config, "app");

        Some(Detection {
            provider: ProviderId::Fly,
            source_file: "fly.toml".to_string(),
            external_id: app.map(str::to_string),
            external_label: app.map(str::to_string),
            confidence: if app.is_some() {
                Confidence::Exact
            } else {
                Confidence::NameOnly
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::test_support::scan_with;

    #[test]
    fn detects_app_name() {
        let scan = scan_with(&[("fly.toml", "app = \"mi-api\"\nprimary_region = \"mad\"\n")]);
        let detection = Fly.detect(&scan).unwrap();
        assert_eq!(detection.external_id.as_deref(), Some("mi-api"));
        assert_eq!(detection.confidence, Confidence::Exact);
    }

    #[test]
    fn ignores_invalid_toml() {
        let scan = scan_with(&[("fly.toml", "app = ")]);
        assert!(Fly.detect(&scan).is_none());
    }
}
