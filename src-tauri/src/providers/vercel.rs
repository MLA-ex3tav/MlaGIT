use crate::domain::provider::ProviderId;
use crate::git::RepoScan;

use super::detect::{json_string, json_value, Confidence, Detection, Detector};

pub struct Vercel;

impl Detector for Vercel {
    fn provider(&self) -> ProviderId {
        ProviderId::Vercel
    }

    fn config_files(&self) -> &'static [&'static str] {
        &[".vercel/project.json", "vercel.json"]
    }

    fn detect(&self, scan: &RepoScan) -> Option<Detection> {
        if let Some(project) = json_value(scan, ".vercel/project.json") {
            let project_id = json_string(&project, &["projectId"]).map(str::to_string);
            return Some(Detection {
                provider: ProviderId::Vercel,
                source_file: ".vercel/project.json".to_string(),
                external_id: project_id.clone(),
                external_label: project_id,
                confidence: if json_string(&project, &["projectId"]).is_some() {
                    Confidence::Exact
                } else {
                    Confidence::NameOnly
                },
            });
        }

        json_value(scan, "vercel.json").map(|_| Detection {
            provider: ProviderId::Vercel,
            source_file: "vercel.json".to_string(),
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
    fn detects_project_from_project_json() {
        let scan = scan_with(&[(
            ".vercel/project.json",
            r#"{"projectId":"prj_1","orgId":"team_1"}"#,
        )]);
        let detection = Vercel.detect(&scan).unwrap();
        assert_eq!(detection.external_id.as_deref(), Some("prj_1"));
        assert_eq!(detection.confidence, Confidence::Exact);
    }

    #[test]
    fn detects_name_only_from_vercel_json() {
        let scan = scan_with(&[("vercel.json", r#"{"builds":[]}"#)]);
        let detection = Vercel.detect(&scan).unwrap();
        assert_eq!(detection.external_id, None);
        assert_eq!(detection.confidence, Confidence::NameOnly);
    }

    #[test]
    fn ignores_corrupt_config() {
        let scan = scan_with(&[("vercel.json", "{ nope")]);
        assert!(Vercel.detect(&scan).is_none());
    }
}
