use crate::domain::provider::ProviderId;
use crate::git::RepoScan;

use super::detect::{toml_string, toml_value, Confidence, Detection, Detector};

pub struct Supabase;

impl Detector for Supabase {
    fn provider(&self) -> ProviderId {
        ProviderId::Supabase
    }

    fn config_files(&self) -> &'static [&'static str] {
        &["supabase/config.toml"]
    }

    fn detect(&self, scan: &RepoScan) -> Option<Detection> {
        let config = toml_value(scan, "supabase/config.toml")?;
        let project_id = toml_string(&config, "project_id");

        Some(Detection {
            provider: ProviderId::Supabase,
            source_file: "supabase/config.toml".to_string(),
            external_id: project_id.map(str::to_string),
            external_label: project_id.map(str::to_string),
            confidence: if project_id.is_some() {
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
    fn detects_project_id() {
        let scan = scan_with(&[(
            "supabase/config.toml",
            "project_id = \"abcd_123\"\n",
        )]);
        let detection = Supabase.detect(&scan).unwrap();
        assert_eq!(detection.external_id.as_deref(), Some("abcd_123"));
        assert_eq!(detection.confidence, Confidence::Exact);
    }

    #[test]
    fn detects_without_project_id_as_name_only() {
        let scan = scan_with(&[("supabase/config.toml", "[api]\nport = 54321\n")]);
        let detection = Supabase.detect(&scan).unwrap();
        assert_eq!(detection.external_id, None);
        assert_eq!(detection.confidence, Confidence::NameOnly);
    }
}
