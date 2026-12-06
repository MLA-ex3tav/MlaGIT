use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::domain::provider::ProviderId;

#[derive(Debug, Clone)]
pub struct DetectedSecret {
    pub source: &'static str,
    pub token: String,
}

/// Tries the usual config locations of the official CLIs. Token values never
/// leave the Rust process: the frontend only receives source + masked preview.
pub fn provider(id: ProviderId) -> Option<DetectedSecret> {
    match id {
        ProviderId::Vercel => vercel(),
        ProviderId::Netlify => netlify(),
        ProviderId::Cloudflare => cloudflare(),
        ProviderId::Supabase => supabase(),
        ProviderId::Fly => fly(),
    }
}

pub fn github() -> Option<DetectedSecret> {
    if let Some(token) = github_hosts_file() {
        return Some(token);
    }
    github_cli()
}

fn github_hosts_file() -> Option<DetectedSecret> {
    let path = appdata()?.join("GitHub CLI").join("hosts.yml");
    let raw = std::fs::read_to_string(path).ok()?;
    let token = yaml_value(&raw, "oauth_token")?;
    Some(DetectedSecret {
        source: "GitHub CLI",
        token,
    })
}

/// `gh` stores the token in the OS keychain, so `hosts.yml` usually has no
/// token. Asking the CLI is the reliable path; output never leaves Rust.
fn github_cli() -> Option<DetectedSecret> {
    let mut command = std::process::Command::new("gh");
    command.args(["auth", "token"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let token = String::from_utf8(output.stdout).ok()?.trim().to_string();
    valid_token(token).map(|token| DetectedSecret {
        source: "GitHub CLI",
        token,
    })
}

fn vercel() -> Option<DetectedSecret> {
    let candidates = [
        appdata().map(|base| base.join("com.vercel.cli").join("auth.json")),
        home().map(|base| base.join(".local/share/com.vercel.cli/auth.json")),
        home().map(|base| base.join(".vercel/auth.json")),
    ];
    let path = first_existing(&candidates)?;
    let value = read_json(&path)?;
    let token = find_json_string(&value, &["token"])?;
    Some(DetectedSecret {
        source: "Vercel CLI",
        token,
    })
}

fn netlify() -> Option<DetectedSecret> {
    let candidates = [
        appdata().map(|base| base.join("netlify/Config/config.json")),
        appdata().map(|base| base.join("Netlify/Config/config.json")),
        home().map(|base| base.join(".netlify/config.json")),
    ];
    let path = first_existing(&candidates)?;
    let value = read_json(&path)?;
    let token = find_json_string(&value, &["access_token", "token"])?;
    Some(DetectedSecret {
        source: "Netlify CLI",
        token,
    })
}

fn cloudflare() -> Option<DetectedSecret> {
    let candidates = [
        home().map(|base| base.join(".wrangler/config/default.toml")),
        home().map(|base| base.join(".config/.wrangler/config/default.toml")),
        appdata().map(|base| base.join("xdg.config/.wrangler/config/default.toml")),
    ];
    let path = first_existing(&candidates)?;
    let raw = std::fs::read_to_string(path).ok()?;
    let value: toml::Value = toml::from_str(&raw).ok()?;
    let token = ["oauth_token", "api_token", "token"]
        .iter()
        .find_map(|key| value.get(*key).and_then(|item| item.as_str()))
        .map(str::to_string)?;
    Some(DetectedSecret {
        source: "Wrangler",
        token,
    })
}

fn supabase() -> Option<DetectedSecret> {
    let candidates = [
        home().map(|base| base.join(".supabase/access-token")),
        appdata().map(|base| base.join("supabase/access-token")),
    ];
    let path = first_existing(&candidates)?;
    let token = std::fs::read_to_string(path).ok()?.trim().to_string();
    valid_token(token).map(|token| DetectedSecret {
        source: "Supabase CLI",
        token,
    })
}

fn fly() -> Option<DetectedSecret> {
    let candidates = [
        home().map(|base| base.join(".fly/config.yml")),
        appdata().map(|base| base.join("fly/config.yml")),
    ];
    let path = first_existing(&candidates)?;
    let raw = std::fs::read_to_string(path).ok()?;
    let token = yaml_value(&raw, "access_token")?;
    Some(DetectedSecret {
        source: "flyctl",
        token,
    })
}

pub fn mask(token: &str) -> String {
    let chars: Vec<char> = token.chars().collect();
    let tail: String = chars
        .iter()
        .rev()
        .take(4)
        .rev()
        .collect::<String>();
    format!("••••{tail}")
}

fn valid_token(token: String) -> Option<String> {
    if token.len() < 8 || token.chars().any(char::is_whitespace) {
        None
    } else {
        Some(token)
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn appdata() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

fn first_existing(candidates: &[Option<PathBuf>]) -> Option<PathBuf> {
    candidates
        .iter()
        .flatten()
        .find(|path| path.is_file())
        .cloned()
}

fn read_json(path: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn find_json_string(value: &Value, keys: &[&str]) -> Option<String> {
    if let Some(object) = value.as_object() {
        for key in keys {
            if let Some(found) = object.get(*key).and_then(Value::as_str) {
                if let Some(token) = valid_token(found.trim().to_string()) {
                    return Some(token);
                }
            }
        }
        for child in object.values() {
            if let Some(found) = find_json_string(child, keys) {
                return Some(found);
            }
        }
    }
    if let Some(items) = value.as_array() {
        for child in items {
            if let Some(found) = find_json_string(child, keys) {
                return Some(found);
            }
        }
    }
    None
}

fn yaml_value(raw: &str, key: &str) -> Option<String> {
    for line in raw.lines() {
        let trimmed = line.trim().trim_start_matches("- ").trim();
        let Some(rest) = trimmed.strip_prefix(&format!("{key}:")) else {
            continue;
        };
        let value = rest.trim().trim_matches('"').trim_matches('\'');
        if let Some(token) = valid_token(value.to_string()) {
            return Some(token);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_all_but_the_last_four_chars() {
        let masked = mask("ghp_1234567890abcd");
        assert!(masked.ends_with("abcd"));
        assert!(!masked.contains("1234567890"));
        assert_eq!(masked.chars().filter(|c| *c == '•').count(), 4);
    }

    #[test]
    fn parses_yaml_tokens() {
        let raw = "github.com:\n    oauth_token: ghp_abcdefgh1234\n    user: mla\n";
        assert_eq!(
            yaml_value(raw, "oauth_token").as_deref(),
            Some("ghp_abcdefgh1234")
        );
    }

    #[test]
    fn finds_nested_json_tokens() {
        let value: Value = serde_json::from_str(
            r#"{"users":{"abc":{"auth":{"token":"nfp_abcdefgh1234"}}}}"#,
        )
        .unwrap();
        assert_eq!(
            find_json_string(&value, &["access_token", "token"]).as_deref(),
            Some("nfp_abcdefgh1234")
        );
    }

    #[test]
    fn parses_toml_tokens() {
        let raw = "oauth_token = \"cf_abcdefgh1234\"\n";
        let value: toml::Value = toml::from_str(raw).unwrap();
        assert_eq!(
            value.get("oauth_token").and_then(|item| item.as_str()),
            Some("cf_abcdefgh1234")
        );
    }

    #[test]
    fn rejects_short_or_whitespace_tokens() {
        assert!(valid_token("short".to_string()).is_none());
        assert!(valid_token("token con espacio".to_string()).is_none());
        assert!(valid_token("token1234".to_string()).is_some());
    }
}
