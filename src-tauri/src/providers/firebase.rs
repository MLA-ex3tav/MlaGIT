use crate::domain::provider::ProviderId;
use crate::git::RepoScan;

use super::detect::{json_string, json_value, Confidence, Detection, Detector};

pub struct Firebase;

impl Detector for Firebase {
    fn provider(&self) -> ProviderId {
        ProviderId::Firebase
    }

    fn config_files(&self) -> &'static [&'static str] {
        &[".firebaserc", "firebase.json"]
    }

    fn detect(&self, scan: &RepoScan) -> Option<Detection> {
        if let Some(config) = json_value(scan, ".firebaserc") {
            if let Some(project) = json_string(&config, &["projects", "default"]) {
                return Some(Detection {
                    provider: ProviderId::Firebase,
                    source_file: ".firebaserc".to_string(),
                    external_id: Some(project.to_string()),
                    external_label: Some(project.to_string()),
                    confidence: Confidence::Exact,
                });
            }
        }

        json_value(scan, "firebase.json").map(|_| Detection {
            provider: ProviderId::Firebase,
            source_file: "firebase.json".to_string(),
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
    fn detects_default_project_from_firebaserc() {
        let scan = scan_with(&[(
            ".firebaserc",
            r#"{"projects":{"default":"mi-app","prod":"mi-app-prod"}}"#,
        )]);
        let detection = Firebase.detect(&scan).unwrap();
        assert_eq!(detection.external_id.as_deref(), Some("mi-app"));
        assert_eq!(detection.confidence, Confidence::Exact);
    }

    #[test]
    fn falls_back_to_name_only_from_firebase_json() {
        let scan = scan_with(&[("firebase.json", r#"{"hosting":{"public":"dist"}}"#)]);
        let detection = Firebase.detect(&scan).unwrap();
        assert_eq!(detection.confidence, Confidence::NameOnly);
        assert_eq!(detection.external_id, None);
    }

    #[test]
    fn ignores_firebaserc_without_default() {
        let scan = scan_with(&[(".firebaserc", r#"{"projects":{}}"#)]);
        assert!(Firebase.detect(&scan).is_none());
    }
}
