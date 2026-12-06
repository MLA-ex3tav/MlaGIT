use crate::domain::provider::ProviderId;
use crate::git::RepoScan;

use super::detect::{json_string, json_value, toml_string, toml_value, Confidence, Detection, Detector};

pub struct Cloudflare;
impl Detector for Cloudflare {
    fn provider(&self) -> ProviderId {
        ProviderId::Cloudflare
    }

    fn config_files(&self) -> &'static [&'static str] {
        &["wrangler.toml", "wrangler.jsonc"]
    }

    fn detect(&self, scan: &RepoScan) -> Option<Detection> {
        let (source_file, name) = if let Some(config) = toml_value(scan, "wrangler.toml") {
            (
                "wrangler.toml",
                toml_string(&config, "name").map(str::to_string),
            )
        } else if let Some(config) = json_value(scan, "wrangler.jsonc") {
            (
                "wrangler.jsonc",
                json_string(&config, &["name"]).map(str::to_string),
            )
        } else {
            return None;
        };

        Some(Detection {
            provider: ProviderId::Cloudflare,
            source_file: source_file.to_string(),
            external_id: name.clone(),
            external_label: name,
            confidence: Confidence::NameOnly,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::test_support::scan_with;

    #[test]
    fn detects_name_from_wrangler_toml() {
        let scan = scan_with(&[(
            "wrangler.toml",
            "name = \"mi-pagina\"\naccount_id = \"acc\"\n",
        )]);
        let detection = Cloudflare.detect(&scan).unwrap();
        assert_eq!(detection.external_id.as_deref(), Some("mi-pagina"));
        assert_eq!(detection.confidence, Confidence::NameOnly);
    }

    #[test]
    fn parses_wrangler_jsonc_with_comments() {
        let scan = scan_with(&[(
            "wrangler.jsonc",
            "{\n // comentario\n \"name\": \"mi-pagina\",\n}\n",
        )]);
        let detection = Cloudflare.detect(&scan).unwrap();
        assert_eq!(detection.external_id.as_deref(), Some("mi-pagina"));
    }

    #[test]
    fn ignores_unknown_config() {
        let scan = scan_with(&[("wrangler.toml", "no_name = true")]);
        let detection = Cloudflare.detect(&scan).unwrap();
        assert_eq!(detection.external_id, None);
    }
}
