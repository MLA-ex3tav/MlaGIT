use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone)]
pub struct SystemRuntime {
    pub version: Option<String>,
    pub bin_dir: Option<PathBuf>,
}

static RUNTIME_CACHE: LazyLock<Mutex<HashMap<String, SystemRuntime>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Detects the installed system runtime version and its executable directory.
/// Cached per runtime kind so repeated `publish_info` calls stay fast.
pub fn resolve_system_runtime(runtime: &str) -> SystemRuntime {
    if !matches!(runtime, "node" | "flutter" | "rust") {
        return SystemRuntime {
            version: None,
            bin_dir: None,
        };
    }

    if let Ok(cache) = RUNTIME_CACHE.lock() {
        if let Some(found) = cache.get(runtime) {
            return found.clone();
        }
    }

    let resolved = probe_system_runtime(runtime);
    if let Ok(mut cache) = RUNTIME_CACHE.lock() {
        cache.insert(runtime.to_string(), resolved.clone());
    }
    resolved
}

fn probe_system_runtime(runtime: &str) -> SystemRuntime {
    let (program, args): (&str, &[&str]) = match runtime {
        "node" => ("node", &["-v"]),
        "flutter" => ("flutter", &["--version"]),
        "rust" => ("rustc", &["--version"]),
        _ => {
            return SystemRuntime {
                version: None,
                bin_dir: None,
            }
        }
    };

    let version = run_version_command(program, args)
        .as_deref()
        .and_then(|raw| parse_runtime_version(runtime, raw));
    let bin_dir = find_executable_dir(program);

    SystemRuntime { version, bin_dir }
}

fn run_version_command(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        (!stderr.is_empty()).then_some(stderr)
    } else {
        Some(text)
    }
}

fn find_executable_dir(program: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let candidates: Vec<String> = if cfg!(windows) {
        vec![
            format!("{program}.exe"),
            format!("{program}.cmd"),
            format!("{program}.bat"),
            program.to_string(),
        ]
    } else {
        vec![program.to_string()]
    };

    for dir in std::env::split_paths(&path_var) {
        for candidate in &candidates {
            if dir.join(candidate).is_file() {
                return Some(dir);
            }
        }
    }
    None
}

/// Builds a `PATH` string with `bin_dir` prepended (deduplicated).
pub fn prepend_to_path(bin_dir: &Path) -> Option<String> {
    let existing = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<PathBuf> = vec![bin_dir.to_path_buf()];
    for entry in std::env::split_paths(&existing) {
        if entry != bin_dir {
            paths.push(entry);
        }
    }
    std::env::join_paths(paths)
        .ok()
        .map(|os| os.to_string_lossy().into_owned())
}

pub fn parse_runtime_version(runtime: &str, raw: &str) -> Option<String> {
    let first_line = raw.lines().next()?.trim();
    match runtime {
        "node" => {
            let clean = first_line.trim_start_matches('v').trim();
            extract_semver(clean)
        }
        "flutter" => {
            // e.g. "Flutter 3.24.3 • channel stable • ..."
            first_line
                .split_whitespace()
                .find_map(extract_semver)
        }
        "rust" => {
            // e.g. "rustc 1.84.0 (9fc6b4312 2025-01-07)"
            first_line
                .split_whitespace()
                .find_map(extract_semver)
        }
        _ => extract_semver(first_line),
    }
}

fn extract_semver(token: &str) -> Option<String> {
    let clean = token.trim_start_matches('v');
    let mut parts = clean.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch_raw = parts.next();
    match patch_raw {
        Some(patch) => {
            let patch_num: String = patch.chars().take_while(|c| c.is_ascii_digit()).collect();
            if patch_num.is_empty() {
                Some(format!("{major}.{minor}"))
            } else {
                Some(format!("{major}.{minor}.{patch_num}"))
            }
        }
        None => Some(format!("{major}.{minor}")),
    }
}

/// Checks whether `system_version` satisfies `expected` (exact, major.minor,
/// major, or simple semver range like `>=20`, `^22.12.0`, `~20.11`).
/// Returns a Spanish warning message when they do not match.
pub fn check_version_mismatch(
    runtime: &str,
    expected: Option<&str>,
    system: Option<&str>,
) -> Option<String> {
    let expected = expected.map(str::trim).filter(|s| !s.is_empty())?;
    let label = runtime_label(runtime);
    let Some(system) = system.map(str::trim).filter(|s| !s.is_empty()) else {
        return Some(format!(
            "No se detectó {label} en el sistema (el proyecto espera {expected})."
        ));
    };

    if version_matches(expected, system) {
        None
    } else {
        Some(format!(
            "El sistema tiene {label} {system}, pero el proyecto espera {expected}."
        ))
    }
}

pub fn runtime_label(runtime: &str) -> &'static str {
    match runtime {
        "node" => "Node",
        "flutter" => "Flutter",
        "rust" => "Rust",
        _ => "Runtime",
    }
}

pub fn version_matches(expected: &str, actual: &str) -> bool {
    let Some(actual_v) = parse_tuple(actual) else {
        return true;
    };

    // Support simple range expressions like ">=20 <23" or ">=18.0.0"
    let tokens: Vec<&str> = expected.split_whitespace().collect();
    if tokens.is_empty() {
        return true;
    }

    for token in tokens {
        if let Some(rest) = token.strip_prefix(">=") {
            if let Some(min) = parse_tuple(rest) {
                if actual_v < min {
                    return false;
                }
            }
        } else if let Some(rest) = token.strip_prefix("<=") {
            if let Some(max) = parse_tuple(rest) {
                if actual_v > max {
                    return false;
                }
            }
        } else if let Some(rest) = token.strip_prefix('>') {
            if let Some(min) = parse_tuple(rest) {
                if actual_v <= min {
                    return false;
                }
            }
        } else if let Some(rest) = token.strip_prefix('<') {
            if let Some(max) = parse_tuple(rest) {
                if actual_v >= max {
                    return false;
                }
            }
        } else if let Some(rest) = token.strip_prefix('^') {
            if let Some(min) = parse_tuple(rest) {
                if actual_v.0 != min.0 || actual_v < min {
                    return false;
                }
            }
        } else if let Some(rest) = token.strip_prefix('~') {
            if let Some(min) = parse_tuple(rest) {
                if actual_v.0 != min.0 || actual_v.1 != min.1 || actual_v < min {
                    return false;
                }
            }
        } else {
            let clean = token.trim_start_matches('=').trim_start_matches('v');
            let parts: Vec<u64> = clean
                .split('.')
                .filter_map(|p| {
                    let digits: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
                    digits.parse::<u64>().ok()
                })
                .collect();
            match parts.as_slice() {
                [maj] => {
                    if actual_v.0 != *maj {
                        return false;
                    }
                }
                [maj, min] => {
                    if actual_v.0 != *maj || actual_v.1 != *min {
                        return false;
                    }
                }
                [maj, min, patch, ..] => {
                    if actual_v != (*maj, *min, *patch) {
                        return false;
                    }
                }
                _ => {}
            }
        }
    }
    true
}

fn parse_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches('v');
    let mut parts = clean.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts
        .next()
        .and_then(|p| {
            let digits: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().ok()
        })
        .unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|p| {
            let digits: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().ok()
        })
        .unwrap_or(0);
    Some((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_runtime_versions() {
        assert_eq!(
            parse_runtime_version("node", "v22.12.0\n"),
            Some("22.12.0".to_string())
        );
        assert_eq!(
            parse_runtime_version("rust", "rustc 1.84.0 (9fc6b4312 2025-01-07)"),
            Some("1.84.0".to_string())
        );
        assert_eq!(
            parse_runtime_version("flutter", "Flutter 3.24.3 • channel stable"),
            Some("3.24.3".to_string())
        );
    }

    #[test]
    fn checks_version_compatibility() {
        assert!(version_matches("22", "22.12.0"));
        assert!(version_matches("22.12", "22.12.0"));
        assert!(version_matches("22.12.0", "22.12.0"));
        assert!(!version_matches("22.12.0", "20.18.0"));
        assert!(version_matches(">=20", "22.12.0"));
        assert!(!version_matches(">=20", "18.19.0"));
        assert!(version_matches("^22.10.0", "22.12.0"));
        assert!(!version_matches("^22.10.0", "23.0.0"));
    }

    #[test]
    fn reports_mismatch_without_blocking() {
        let msg = check_version_mismatch("node", Some("22.12.0"), Some("20.11.0"));
        assert!(msg.is_some());
        assert!(msg.unwrap().contains("20.11.0"));

        let missing = check_version_mismatch("node", Some("22"), None);
        assert!(missing.is_some());

        assert_eq!(
            check_version_mismatch("node", Some("22"), Some("22.12.0")),
            None
        );
    }
}
