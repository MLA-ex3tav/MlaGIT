use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::Path;

use regex::Regex;
use serde::Deserialize;

use crate::domain::publish::{EnvironmentCommands, EnvironmentInfo};
use crate::env::runtime::{check_version_mismatch, resolve_system_runtime};

pub const MANIFEST_FILE: &str = "mlagit.env.json";
const ALLOWED_RUNTIMES: [&str; 3] = ["node", "flutter", "rust"];

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawManifest {
    runtime: Option<String>,
    version: Option<String>,
    package_manager: Option<String>,
    #[allow(dead_code)]
    install: Option<String>,
    #[serde(default)]
    commands: RawCommands,
    #[serde(default)]
    env: HashMap<String, String>,
    #[serde(default)]
    ports: Option<RawPorts>,
}

#[derive(Debug, Default, Deserialize)]
struct RawCommands {
    dev: Option<String>,
    build: Option<String>,
    test: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawPorts {
    dev: Option<serde_json::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackageJsonEnv {
    package_manager: Option<String>,
    #[serde(default)]
    engines: Option<PackageEngines>,
    #[serde(default)]
    scripts: HashMap<String, String>,
}

#[derive(Debug, Default, Deserialize)]
struct PackageEngines {
    node: Option<String>,
}

enum PortSpec {
    Auto,
    Fixed(u16),
    Unspecified,
}

/// Resolves the project's `EnvironmentInfo` by combining `mlagit.env.json`
/// (when present and valid) with automatic detection from project files.
/// An invalid manifest never breaks the panel: it records `manifest_error`
/// and falls back to detected values.
pub fn resolve(
    project_path: &Path,
    detected_dev: Option<&str>,
    detected_build: Option<&str>,
    detected_port: Option<u16>,
) -> EnvironmentInfo {
    let manifest_file = project_path.join(MANIFEST_FILE);
    let has_manifest = manifest_file.is_file();
    let manifest_path = has_manifest.then(|| manifest_file.to_string_lossy().into_owned());

    let mut manifest_error: Option<String> = None;
    let parsed_manifest: Option<RawManifest> = if has_manifest {
        match std::fs::read_to_string(&manifest_file) {
            Ok(raw) => match serde_json::from_str::<RawManifest>(&raw) {
                Ok(manifest) => match validate_manifest(&manifest) {
                    Ok(()) => Some(manifest),
                    Err(err) => {
                        manifest_error = Some(err);
                        None
                    }
                },
                Err(err) => {
                    manifest_error = Some(format!("{MANIFEST_FILE} tiene JSON inválido: {err}"));
                    None
                }
            },
            Err(err) => {
                manifest_error = Some(format!("No se pudo leer {MANIFEST_FILE}: {err}"));
                None
            }
        }
    } else {
        None
    };

    let package = read_package_json(project_path);
    let detected_runtime = detect_runtime(project_path, package.as_ref());
    let detected_pm = detect_package_manager(project_path, package.as_ref(), detected_runtime);
    let detected_version = detect_version(project_path, package.as_ref(), detected_runtime);
    let detected_test = detect_test_command(
        package.as_ref(),
        detected_runtime,
        detected_pm.as_deref(),
    );

    let (source, runtime, version, package_manager, commands, env_map, port, auto_port) =
        if let Some(manifest) = parsed_manifest {
            let runtime = manifest
                .runtime
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
                .unwrap_or_else(|| detected_runtime.to_string());

            let version = clean_opt(manifest.version).or(detected_version);
            let package_manager = clean_opt(manifest.package_manager).or(detected_pm);

            let commands = EnvironmentCommands {
                dev: clean_opt(manifest.commands.dev)
                    .or_else(|| detected_dev.map(str::to_string)),
                build: clean_opt(manifest.commands.build)
                    .or_else(|| detected_build.map(str::to_string)),
                test: clean_opt(manifest.commands.test).or(detected_test),
            };

            let env_map: BTreeMap<String, String> = manifest
                .env
                .into_iter()
                .filter(|(k, _)| !k.trim().is_empty())
                .collect();

            let port_spec = manifest
                .ports
                .and_then(|p| p.dev)
                .map(|v| parse_port_value(&v).unwrap_or(PortSpec::Unspecified))
                .unwrap_or(PortSpec::Unspecified);

            let (port, auto_port) = match port_spec {
                PortSpec::Auto => (detected_port, true),
                PortSpec::Fixed(p) => (Some(p), false),
                PortSpec::Unspecified => (detected_port, false),
            };

            (
                "manifest".to_string(),
                runtime,
                version,
                package_manager,
                commands,
                env_map,
                port,
                auto_port,
            )
        } else {
            let commands = EnvironmentCommands {
                dev: detected_dev.map(str::to_string),
                build: detected_build.map(str::to_string),
                test: detected_test,
            };
            (
                "detected".to_string(),
                detected_runtime.to_string(),
                detected_version,
                detected_pm,
                commands,
                BTreeMap::new(),
                detected_port,
                false,
            )
        };

    let sys = resolve_system_runtime(&runtime);
    let version_mismatch = check_version_mismatch(
        &runtime,
        version.as_deref(),
        sys.version.as_deref(),
    );

    let mut info = EnvironmentInfo {
        runtime,
        version,
        system_version: sys.version,
        version_mismatch,
        package_manager,
        commands,
        env: env_map,
        port,
        auto_port,
        manifest_path,
        manifest_error,
        source,
    };

    // Zero-config: projects without a manifest get one generated from what was
    // detected, so nobody has to create or tune mlagit.env.json by hand.
    if !has_manifest {
        ensure_generated_manifest(project_path, &mut info);
    }
    info
}

/// Writes `mlagit.env.json` from the detected environment when the project has
/// none yet. Never overwrites an existing file; best-effort (a read-only
/// project simply keeps the detected values in memory).
fn ensure_generated_manifest(project_path: &Path, env: &mut EnvironmentInfo) {
    if env.runtime == "unknown"
        || (env.commands.dev.is_none()
            && env.commands.build.is_none()
            && env.commands.test.is_none())
    {
        return;
    }

    let mut object = serde_json::Map::new();
    object.insert("runtime".to_string(), serde_json::json!(env.runtime));
    if let Some(version) = env.version.clone().or_else(|| env.system_version.clone()) {
        object.insert("version".to_string(), serde_json::json!(version));
    }
    if let Some(manager) = &env.package_manager {
        object.insert(
            "packageManager".to_string(),
            serde_json::json!(manager),
        );
    }

    // Commands are intentionally not persisted: they are re-detected on every
    // run, so changes in the project (signing config, scripts) take effect
    // without editing the manifest.

    // A free-port policy only makes sense away from Tauri's fixed devUrl.
    let has_tauri_conf = project_path.join("src-tauri/tauri.conf.json").is_file();
    let auto_port = env.commands.dev.is_some() && env.port.is_some() && !has_tauri_conf;
    if auto_port {
        object.insert("ports".to_string(), serde_json::json!({ "dev": "auto" }));
    }

    let Ok(mut raw) = serde_json::to_string_pretty(&serde_json::Value::Object(object)) else {
        return;
    };
    raw.push('\n');

    let path = project_path.join(MANIFEST_FILE);
    let Ok(mut file) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    else {
        return;
    };
    if file.write_all(raw.as_bytes()).is_err() {
        return;
    }

    env.manifest_path = Some(path.to_string_lossy().into_owned());
    env.source = "manifest".to_string();
    env.auto_port = auto_port;
}

fn validate_manifest(manifest: &RawManifest) -> Result<(), String> {
    if let Some(runtime) = manifest.runtime.as_deref().map(str::trim) {
        if !runtime.is_empty() && !ALLOWED_RUNTIMES.contains(&runtime.to_lowercase().as_str()) {
            return Err(format!(
                "runtime '{runtime}' no soportado en {MANIFEST_FILE} (usa: node, flutter o rust)"
            ));
        }
    }

    if let Some(ports) = &manifest.ports {
        if let Some(dev_port) = &ports.dev {
            parse_port_value(dev_port)?;
        }
    }

    for key in manifest.env.keys() {
        if key.trim().is_empty() || key.contains('=') {
            return Err(format!(
                "variable de entorno inválida '{key}' en {MANIFEST_FILE}"
            ));
        }
    }

    Ok(())
}

fn parse_port_value(value: &serde_json::Value) -> Result<PortSpec, String> {
    match value {
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.eq_ignore_ascii_case("auto") {
                Ok(PortSpec::Auto)
            } else {
                let port = trimmed.parse::<u16>().map_err(|_| {
                    format!("puerto dev inválido '{trimmed}' en {MANIFEST_FILE} (usa un número 1-65535 o \"auto\")")
                })?;
                if port == 0 {
                    return Err(format!(
                        "puerto dev inválido '0' en {MANIFEST_FILE} (usa un número 1-65535 o \"auto\")"
                    ));
                }
                Ok(PortSpec::Fixed(port))
            }
        }
        serde_json::Value::Number(num) => {
            let raw = num.as_u64().ok_or_else(|| {
                format!("puerto dev inválido en {MANIFEST_FILE} (usa un número 1-65535 o \"auto\")")
            })?;
            if raw == 0 || raw > u16::MAX as u64 {
                return Err(format!(
                    "puerto dev fuera de rango ({raw}) en {MANIFEST_FILE}"
                ));
            }
            Ok(PortSpec::Fixed(raw as u16))
        }
        serde_json::Value::Null => Ok(PortSpec::Unspecified),
        _ => Err(format!(
            "puerto dev inválido en {MANIFEST_FILE} (usa un número 1-65535 o \"auto\")"
        )),
    }
}

fn detect_runtime(project_path: &Path, package: Option<&PackageJsonEnv>) -> &'static str {
    if has_flutter(project_path) {
        "flutter"
    } else if package.is_some() || project_path.join("package.json").is_file() {
        "node"
    } else if project_path.join("Cargo.toml").is_file() {
        "rust"
    } else {
        "unknown"
    }
}

fn detect_package_manager(
    project_path: &Path,
    package: Option<&PackageJsonEnv>,
    runtime: &str,
) -> Option<String> {
    if runtime != "node" {
        return None;
    }

    if let Some(pm) = package
        .and_then(|p| p.package_manager.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(pm.to_string());
    }

    if project_path.join("pnpm-lock.yaml").is_file() {
        Some("pnpm".to_string())
    } else if project_path.join("yarn.lock").is_file() {
        Some("yarn".to_string())
    } else if project_path.join("bun.lockb").is_file() || project_path.join("bun.lock").is_file() {
        Some("bun".to_string())
    } else {
        Some("npm".to_string())
    }
}

fn detect_version(
    project_path: &Path,
    package: Option<&PackageJsonEnv>,
    runtime: &str,
) -> Option<String> {
    if runtime != "node" {
        return None;
    }

    for file in [".nvmrc", ".node-version"] {
        if let Ok(raw) = std::fs::read_to_string(project_path.join(file)) {
            if let Some(line) = raw.lines().find(|l| !l.trim().is_empty()) {
                let clean = line.trim().trim_start_matches('v').to_string();
                if !clean.is_empty() {
                    return Some(clean);
                }
            }
        }
    }

    package
        .and_then(|p| p.engines.as_ref())
        .and_then(|e| e.node.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn detect_test_command(
    package: Option<&PackageJsonEnv>,
    runtime: &str,
    package_manager: Option<&str>,
) -> Option<String> {
    match runtime {
        "node" => {
            let pkg = package?;
            let script = pkg.scripts.get("test")?;
            // Ignore npm init's default placeholder test script
            if script.contains("no test specified") {
                return None;
            }
            let pm_name = package_manager
                .unwrap_or("npm")
                .split('@')
                .next()
                .unwrap_or("npm");
            Some(format!("{pm_name} run test"))
        }
        "rust" => Some("cargo test".to_string()),
        "flutter" => Some("flutter test".to_string()),
        _ => None,
    }
}

fn read_package_json(project_path: &Path) -> Option<PackageJsonEnv> {
    let raw = std::fs::read_to_string(project_path.join("package.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

fn has_flutter(project_path: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(project_path.join("pubspec.yaml")) else {
        return false;
    };
    raw.contains("sdk: flutter") || raw.lines().any(|line| line.trim() == "flutter:")
}

fn clean_opt(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Extracts port number from a `http://localhost:PORT` URL.
pub fn port_from_url(url: &str) -> Option<u16> {
    let re = Regex::new(r":(\d{2,5})(?:/|$)").ok()?;
    re.captures(url)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u16>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn detects_node_project_without_manifest() {
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"name":"web","engines":{"node":">=20"},"scripts":{"dev":"next dev","build":"next build","test":"vitest"}}"#,
        )
        .unwrap();
        std::fs::write(dir.path().join("pnpm-lock.yaml"), "lockfileVersion: '9.0'").unwrap();

        let env = resolve(dir.path(), Some("pnpm run dev"), Some("pnpm run build"), Some(3000));
        assert_eq!(env.source, "manifest");
        assert_eq!(env.runtime, "node");
        assert_eq!(env.version.as_deref(), Some(">=20"));
        assert_eq!(env.package_manager.as_deref(), Some("pnpm"));
        assert_eq!(env.commands.dev.as_deref(), Some("pnpm run dev"));
        assert_eq!(env.commands.build.as_deref(), Some("pnpm run build"));
        assert_eq!(env.commands.test.as_deref(), Some("pnpm run test"));
        assert_eq!(env.port, Some(3000));
        assert!(env.auto_port);
        assert!(env.manifest_error.is_none());

        // The manifest was generated automatically from the detection.
        let path = env.manifest_path.clone().expect("generated manifest");
        let generated = std::fs::read_to_string(&path).unwrap();
        assert!(generated.contains("\"runtime\": \"node\""));
        assert!(generated.contains("\"packageManager\": \"pnpm\""));
        assert!(generated.contains("\"dev\": \"auto\""));

        // A second resolve reuses the generated file instead of recreating it.
        let again = resolve(dir.path(), Some("pnpm run dev"), Some("pnpm run build"), Some(3000));
        assert_eq!(again.manifest_path.as_deref(), Some(path.as_str()));
        assert_eq!(
            std::fs::read_to_string(dir.path().join(MANIFEST_FILE)).unwrap(),
            generated
        );
    }

    #[test]
    fn detects_version_from_nvmrc_over_engines() {
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"engines":{"node":">=18"}}"#,
        )
        .unwrap();
        std::fs::write(dir.path().join(".nvmrc"), "v22.12.0\n").unwrap();

        let env = resolve(dir.path(), None, None, None);
        assert_eq!(env.version.as_deref(), Some("22.12.0"));
    }

    #[test]
    fn detects_rust_and_flutter_runtimes() {
        let rust_dir = TempDir::new().unwrap();
        std::fs::write(rust_dir.path().join("Cargo.toml"), "[package]\nname=\"demo\"\n").unwrap();
        let rust_env = resolve(rust_dir.path(), Some("cargo run"), Some("cargo build --release"), None);
        assert_eq!(rust_env.runtime, "rust");
        assert_eq!(rust_env.commands.test.as_deref(), Some("cargo test"));
        assert!(rust_env.package_manager.is_none());

        let flutter_dir = TempDir::new().unwrap();
        std::fs::write(
            flutter_dir.path().join("pubspec.yaml"),
            "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n",
        )
        .unwrap();
        let flutter_env = resolve(flutter_dir.path(), Some("flutter run"), None, None);
        assert_eq!(flutter_env.runtime, "flutter");
        assert_eq!(flutter_env.commands.test.as_deref(), Some("flutter test"));
    }

    #[test]
    fn respects_valid_manifest_overrides() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"scripts":{"dev":"vite"}}"#).unwrap();
        std::fs::write(
            dir.path().join(MANIFEST_FILE),
            r#"{
                "runtime": "node",
                "version": "22.12.0",
                "packageManager": "pnpm@10.4.1",
                "commands": {
                    "dev": "pnpm dev --host",
                    "test": "pnpm test:unit"
                },
                "env": {
                    "NODE_ENV": "development",
                    "API_URL": "http://localhost:4000"
                },
                "ports": {
                    "dev": "auto"
                }
            }"#,
        )
        .unwrap();

        let env = resolve(dir.path(), Some("npm run dev"), Some("npm run build"), Some(5173));
        assert_eq!(env.source, "manifest");
        assert_eq!(env.runtime, "node");
        assert_eq!(env.version.as_deref(), Some("22.12.0"));
        assert_eq!(env.package_manager.as_deref(), Some("pnpm@10.4.1"));
        assert_eq!(env.commands.dev.as_deref(), Some("pnpm dev --host"));
        assert_eq!(env.commands.build.as_deref(), Some("npm run build"));
        assert_eq!(env.commands.test.as_deref(), Some("pnpm test:unit"));
        assert_eq!(env.env.get("NODE_ENV").map(String::as_str), Some("development"));
        assert_eq!(env.env.get("API_URL").map(String::as_str), Some("http://localhost:4000"));
        assert!(env.auto_port);
        assert_eq!(env.port, Some(5173));
        assert!(env.manifest_path.is_some());
        assert!(env.manifest_error.is_none());
    }

    #[test]
    fn handles_fixed_port_in_manifest() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{}"#).unwrap();
        std::fs::write(
            dir.path().join(MANIFEST_FILE),
            r#"{"ports": {"dev": 4567}}"#,
        )
        .unwrap();

        let env = resolve(dir.path(), None, None, Some(3000));
        assert_eq!(env.source, "manifest");
        assert_eq!(env.port, Some(4567));
        assert!(!env.auto_port);
    }

    #[test]
    fn invalid_manifest_reports_error_and_falls_back_to_detected() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"scripts":{"dev":"vite"}}"#).unwrap();
        std::fs::write(dir.path().join(MANIFEST_FILE), "{ broken json").unwrap();

        let env = resolve(dir.path(), Some("npm run dev"), None, Some(5173));
        assert_eq!(env.source, "detected");
        assert_eq!(env.runtime, "node");
        assert_eq!(env.commands.dev.as_deref(), Some("npm run dev"));
        assert!(env.manifest_path.is_some());
        assert!(env.manifest_error.as_deref().unwrap().contains("JSON inválido"));
    }

    #[test]
    fn invalid_runtime_in_manifest_reports_clear_error() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{}"#).unwrap();
        std::fs::write(dir.path().join(MANIFEST_FILE), r#"{"runtime":"cobol"}"#).unwrap();

        let env = resolve(dir.path(), None, None, None);
        assert_eq!(env.source, "detected");
        assert_eq!(env.runtime, "node");
        assert!(env.manifest_error.as_deref().unwrap().contains("cobol"));
    }
}
