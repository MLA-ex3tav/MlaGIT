use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;
use crate::domain::publish::{BuildInfo, BuildResult};

const BUILD_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_OUTPUT_BYTES: usize = 16_000;
const MAX_ARTIFACTS: usize = 10;
const WEB_PROVIDERS: [ProviderId; 3] = [
    ProviderId::Vercel,
    ProviderId::Netlify,
    ProviderId::Cloudflare,
];

#[derive(Debug, Default, Deserialize)]
struct PackageJson {
    version: Option<String>,
    #[serde(default)]
    scripts: HashMap<String, String>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
    #[serde(default, rename = "devDependencies")]
    dev_dependencies: HashMap<String, String>,
}

#[derive(Clone, Copy)]
struct Framework {
    id: &'static str,
    label: &'static str,
}

const FLUTTER: Framework = Framework {
    id: "flutter",
    label: "Flutter",
};
const TAURI: Framework = Framework {
    id: "tauri",
    label: "Tauri",
};
const ELECTRON: Framework = Framework {
    id: "electron",
    label: "Electron",
};
const CAPACITOR: Framework = Framework {
    id: "capacitor",
    label: "Capacitor",
};
const EXPO: Framework = Framework {
    id: "expo",
    label: "Expo",
};
const REACT_NATIVE: Framework = Framework {
    id: "react-native",
    label: "React Native",
};
const NEXT: Framework = Framework {
    id: "next",
    label: "Next.js",
};
const NUXT: Framework = Framework {
    id: "nuxt",
    label: "Nuxt",
};
const ASTRO: Framework = Framework {
    id: "astro",
    label: "Astro",
};
const SVELTEKIT: Framework = Framework {
    id: "sveltekit",
    label: "SvelteKit",
};
const REMIX: Framework = Framework {
    id: "remix",
    label: "Remix",
};
const GATSBY: Framework = Framework {
    id: "gatsby",
    label: "Gatsby",
};
const VITE: Framework = Framework {
    id: "vite",
    label: "Vite",
};
const NODE: Framework = Framework {
    id: "node",
    label: "Node",
};
const RUST: Framework = Framework {
    id: "rust",
    label: "Rust",
};
const UNKNOWN: Framework = Framework {
    id: "unknown",
    label: "Desconocido",
};

pub fn detect(project_path: &Path, links: &[ProviderId]) -> BuildInfo {
    let package = read_package_json(project_path);
    let package_manager = package_manager(project_path);
    let framework = detect_framework(project_path, package.as_ref());
    let build_command = build_command(project_path, framework, package.as_ref(), package_manager);

    let web_providers: Vec<ProviderId> = links
        .iter()
        .copied()
        .filter(|id| WEB_PROVIDERS.contains(id))
        .collect();

    let native = matches!(
        framework.id,
        "tauri" | "electron" | "capacitor" | "expo" | "react-native" | "flutter"
    );
    let web_framework = matches!(
        framework.id,
        "next" | "nuxt" | "astro" | "sveltekit" | "remix" | "gatsby" | "vite"
    );
    let web_config = [
        "vercel.json",
        "netlify.toml",
        "wrangler.toml",
        "wrangler.jsonc",
        "next.config.js",
        "next.config.mjs",
        "next.config.ts",
        "astro.config.mjs",
        "astro.config.ts",
        "nuxt.config.ts",
        "svelte.config.js",
    ]
    .iter()
    .any(|file| project_path.join(file).is_file());

    let is_web =
        web_framework || (!native && (!web_providers.is_empty() || web_config));
    let compiled = last_compiled(project_path);

    BuildInfo {
        version: package
            .as_ref()
            .and_then(|package| package.version.clone())
            .or_else(|| cargo_version(project_path))
            .or_else(|| pubspec_version(project_path)),
        kind: framework.id.to_string(),
        framework: framework.label.to_string(),
        build_command,
        is_web,
        web_providers,
        requires_signing: tauri_requires_signing(project_path),
        signing_configured: false,
        last_compiled_version: compiled.as_ref().map(|build| build.version.clone()),
        last_compiled_at: compiled.as_ref().and_then(|build| build.built_at.clone()),
        last_compiled_dir: compiled
            .as_ref()
            .map(|build| build.directory.to_string_lossy().into_owned()),
    }
}

#[derive(Debug, Clone)]
pub struct CompiledBuild {
    pub version: String,
    pub built_at: Option<String>,
    pub directory: std::path::PathBuf,
}

/// Reads the most recent `MlaGIT/<version>/manifest.json`.
pub fn last_compiled(project_path: &Path) -> Option<CompiledBuild> {
    let entries = std::fs::read_dir(project_path.join("MlaGIT")).ok()?;
    let mut builds = Vec::new();

    for entry in entries.flatten() {
        let directory = entry.path();
        if !directory.is_dir() {
            continue;
        }

        let manifest = std::fs::read_to_string(directory.join("manifest.json"))
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
        let version = manifest
            .as_ref()
            .and_then(|value| value.get("version"))
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .or_else(|| {
                directory
                    .file_name()
                    .and_then(|value| value.to_str())
                    .map(str::to_string)
            })?;
        let built_at = manifest
            .as_ref()
            .and_then(|value| value.get("builtAt"))
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .or_else(|| {
                let modified = directory.metadata().ok()?.modified().ok()?;
                Some(chrono::DateTime::<chrono::Utc>::from(modified).to_rfc3339())
            });

        builds.push(CompiledBuild {
            version,
            built_at,
            directory,
        });
    }

    builds
        .into_iter()
        .max_by(|left, right| left.built_at.cmp(&right.built_at))
}

fn tauri_requires_signing(project_path: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(project_path.join("src-tauri/tauri.conf.json")) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    match value.pointer("/bundle/createUpdaterArtifacts") {
        Some(serde_json::Value::Bool(enabled)) => *enabled,
        Some(serde_json::Value::String(_)) => true,
        _ => false,
    }
}

fn detect_framework(
    project_path: &Path,
    package: Option<&PackageJson>,
) -> Framework {
    if has_flutter(project_path) {
        return FLUTTER;
    }
    if project_path.join("src-tauri/tauri.conf.json").is_file() {
        return TAURI;
    }

    if let Some(package) = package {
        if has_dep(package, "electron")
            || has_dep(package, "electron-builder")
            || has_dep(package, "@electron-forge/cli")
            || package.scripts.contains_key("electron")
        {
            return ELECTRON;
        }
        if has_dep(package, "@capacitor/core") || has_capacitor_config(project_path) {
            return CAPACITOR;
        }
        if has_dep(package, "expo") {
            return EXPO;
        }
        if has_dep(package, "react-native") {
            return REACT_NATIVE;
        }
        if has_dep(package, "next") {
            return NEXT;
        }
        if has_dep(package, "nuxt") {
            return NUXT;
        }
        if has_dep(package, "astro") {
            return ASTRO;
        }
        if has_dep(package, "@sveltejs/kit") {
            return SVELTEKIT;
        }
        if has_dep(package, "@remix-run/dev") || has_dep(package, "remix") {
            return REMIX;
        }
        if has_dep(package, "gatsby") {
            return GATSBY;
        }
        if has_dep(package, "vite") {
            return VITE;
        }
        return NODE;
    }

    if project_path.join("Cargo.toml").is_file() {
        RUST
    } else {
        UNKNOWN
    }
}

fn build_command(
    project_path: &Path,
    framework: Framework,
    package: Option<&PackageJson>,
    package_manager: &str,
) -> Option<String> {
    match framework.id {
        "tauri" => Some(
            if package.is_some_and(|package| package.scripts.contains_key("tauri")) {
                format!("{package_manager} run tauri build")
            } else {
                "cargo tauri build".to_string()
            },
        ),
        "flutter" => flutter_build(project_path),
        "rust" => Some("cargo build --release".to_string()),
        "electron" => package.and_then(|package| {
            first_script(package, &["dist", "make", "package", "build"])
                .map(|script| format!("{package_manager} run {script}"))
        }),
        _ => package.and_then(|package| {
            package
                .scripts
                .contains_key("build")
                .then(|| format!("{package_manager} run build"))
        }),
    }
}

fn first_script(package: &PackageJson, candidates: &[&str]) -> Option<String> {
    candidates
        .iter()
        .find(|script| package.scripts.contains_key(**script))
        .map(|script| (*script).to_string())
}

fn flutter_build(project_path: &Path) -> Option<String> {
    let targets: &[&str] = if cfg!(windows) {
        &["windows", "android", "web"]
    } else if cfg!(target_os = "macos") {
        &["macos", "ios", "android", "web"]
    } else {
        &["linux", "android", "web"]
    };
    let target = targets
        .iter()
        .find(|dir| project_path.join(dir).is_dir())?;
    Some(format!("flutter build {target} --release"))
}

fn read_package_json(project_path: &Path) -> Option<PackageJson> {
    let raw = std::fs::read_to_string(project_path.join("package.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

fn package_manager(project_path: &Path) -> &'static str {
    if project_path.join("pnpm-lock.yaml").is_file() {
        "pnpm"
    } else if project_path.join("yarn.lock").is_file() {
        "yarn"
    } else if project_path.join("bun.lockb").is_file()
        || project_path.join("bun.lock").is_file()
    {
        "bun"
    } else {
        "npm"
    }
}

fn has_dep(package: &PackageJson, name: &str) -> bool {
    package.dependencies.contains_key(name) || package.dev_dependencies.contains_key(name)
}

fn has_flutter(project_path: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(project_path.join("pubspec.yaml")) else {
        return false;
    };
    raw.contains("sdk: flutter") || raw.lines().any(|line| line.trim() == "flutter:")
}

fn has_capacitor_config(project_path: &Path) -> bool {
    ["capacitor.config.ts", "capacitor.config.js", "capacitor.config.json"]
        .iter()
        .any(|file| project_path.join(file).is_file())
}

fn cargo_version(project_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(project_path.join("Cargo.toml")).ok()?;
    let value: toml::Value = toml::from_str(&raw).ok()?;
    value
        .get("package")
        .and_then(|package| package.get("version"))
        .and_then(|version| version.as_str())
        .map(str::to_string)
}

fn pubspec_version(project_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(project_path.join("pubspec.yaml")).ok()?;
    raw.lines().find_map(|line| {
        line.trim()
            .strip_prefix("version:")
            .map(|value| value.trim().split('+').next().unwrap_or("").to_string())
            .filter(|value| !value.is_empty())
    })
}

pub fn run(
    project_path: &Path,
    command: &str,
    env: &[(String, String)],
) -> AppResult<BuildResult> {    let log_path = std::env::temp_dir().join(format!(
        "mlagit-build-{}.log",
        uuid::Uuid::new_v4()
    ));
    let stdout = std::fs::File::create(&log_path)?;
    let stderr = stdout.try_clone()?;

    let mut process = if cfg!(windows) {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", command]);
        cmd
    } else {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", command]);
        cmd
    };
    process
        .current_dir(project_path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .envs(env.iter().map(|(key, value)| (key.as_str(), value.as_str())));

    let started = Instant::now();
    let mut child = process.spawn().map_err(|err| {
        AppError::new(ErrorCode::Config, "no se pudo iniciar la compilación")
            .with_details(err.to_string())
    })?;

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > BUILD_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&log_path);
                return Err(AppError::new(
                    ErrorCode::Config,
                    "la compilación superó los 10 minutos",
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(err) => {
                let _ = child.kill();
                let _ = std::fs::remove_file(&log_path);
                return Err(AppError::new(
                    ErrorCode::Config,
                    "no se pudo esperar a la compilación",
                )
                .with_details(err.to_string()));
            }
        }
    };

    let output = read_tail(&log_path);
    let _ = std::fs::remove_file(&log_path);

    Ok(BuildResult {
        success: status.success(),
        command: command.to_string(),
        output,
        duration_ms: started.elapsed().as_millis() as u32,
        exit_code: status.code(),
        artifacts: Vec::new(),
        artifacts_dir: None,
    })
}

/// Installers produced for `version` (newest first). Signatures are included
/// only when the build was signed.
pub fn find_artifacts(
    project_path: &Path,
    version: Option<&str>,
    include_signatures: bool,
) -> Vec<std::path::PathBuf> {
    let base = project_path.join("src-tauri/target/release/bundle");
    let mut files = Vec::new();
    collect_files(&base, &mut files);

    files.retain(|path| is_installer(path));
    if !include_signatures {
        files.retain(|path| !is_signature(path));
    }
    if let Some(version) = version {
        let needle = version.trim().trim_start_matches('v').to_lowercase();
        if !needle.is_empty() {
            files.retain(|path| {
                file_name_lower(path).contains(&needle)
            });
        }
    }

    files.sort_by(|left, right| {
        let left_time = std::fs::metadata(left)
            .and_then(|meta| meta.modified())
            .ok();
        let right_time = std::fs::metadata(right)
            .and_then(|meta| meta.modified())
            .ok();
        right_time.cmp(&left_time)
    });
    files.truncate(MAX_ARTIFACTS);
    files
}

/// Copies the built artifacts into `<project>/MlaGIT/<version>/` together with
/// the build log and a manifest, and keeps that folder out of git status.
pub fn archive_artifacts(
    project_path: &Path,
    version: Option<&str>,
    artifacts: &[String],
    output: &str,
) -> AppResult<std::path::PathBuf> {
    let version = sanitize_version(version);
    let directory = project_path.join("MlaGIT").join(&version);
    std::fs::create_dir_all(&directory)?;

    let mut copied = Vec::new();
    for artifact in artifacts {
        let source = Path::new(artifact);
        let Some(name) = source.file_name() else {
            continue;
        };
        std::fs::copy(source, directory.join(name))?;
        copied.push(name.to_string_lossy().into_owned());
    }

    std::fs::write(directory.join("build.log"), output)?;

    let manifest = serde_json::json!({
        "version": version,
        "builtAt": chrono::Utc::now().to_rfc3339(),
        "artifacts": copied,
    });
    std::fs::write(
        directory.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;

    ensure_git_excluded(project_path, "MlaGIT/")?;
    Ok(directory)
}

fn sanitize_version(version: Option<&str>) -> String {
    let raw = version.unwrap_or("sin-version").trim();
    let cleaned: String = raw
        .chars()
        .map(|value| {
            if value.is_ascii_alphanumeric() || matches!(value, '.' | '-' | '_') {
                value
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "sin-version".to_string()
    } else {
        cleaned
    }
}

fn ensure_git_excluded(project_path: &Path, pattern: &str) -> AppResult<()> {
    let info = project_path.join(".git/info");
    if !info.is_dir() {
        return Ok(());
    }
    let exclude = info.join("exclude");
    let current = std::fs::read_to_string(&exclude).unwrap_or_default();
    if current.lines().any(|line| line.trim() == pattern) {
        return Ok(());
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&exclude)?;
    use std::io::Write;
    writeln!(file, "{pattern}")?;
    Ok(())
}

fn file_name_lower(path: &Path) -> String {    path.file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_lowercase()
}

fn is_signature(path: &Path) -> bool {
    file_name_lower(path).ends_with(".sig")
}

fn collect_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn is_installer(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_lowercase();
    if name.ends_with(".sig") {
        return true;
    }
    if name.ends_with(".app.tar.gz") || name.ends_with(".appimage") {
        return true;
    }
    matches!(
        path.extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_lowercase()
            .as_str(),
        "msi" | "exe" | "dmg" | "deb" | "rpm"
    )
}

pub fn latest_local_version(project_path: &Path) -> Option<String> {    let repo = git2::Repository::open(project_path).ok()?;
    let tags = repo.tag_names(None).ok()?;
    let mut best: Option<(Vec<u32>, String)> = None;

    for raw_name in tags.iter() {
        let Some(name) = raw_name.ok().flatten() else {
            continue;
        };
        let Some(parts) = parse_version(name) else {
            continue;
        };
        let better = best
            .as_ref()
            .map(|(current, _)| parts > *current)
            .unwrap_or(true);
        if better {
            best = Some((parts, name.to_string()));
        }
    }

    best.map(|(_, name)| name)
}

fn parse_version(tag: &str) -> Option<Vec<u32>> {
    let trimmed = tag.trim().trim_start_matches('v');
    let core = trimmed.split(['-', '+']).next()?;
    let parts: Vec<u32> = core
        .split('.')
        .map(|part| part.parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?;
    if parts.len() >= 2 {
        Some(parts)
    } else {
        None
    }
}

fn read_tail(path: &Path) -> String {    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if text.len() <= MAX_OUTPUT_BYTES {
        return text;
    }
    let mut start = text.len() - MAX_OUTPUT_BYTES;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn package_with(deps: &str, dev_deps: &str, scripts: &str) -> String {
        format!(
            r#"{{"version":"1.2.3","scripts":{{{scripts}}},"dependencies":{{{deps}}},"devDependencies":{{{dev_deps}}}}}"#
        )
    }

    #[test]
    fn detects_vite_build_and_web_framework() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            package_with("", r#""vite":"1""#, r#""build":"vite build""#),
        )
        .unwrap();

        let info = detect(dir.path(), &[]);
        assert_eq!(info.version.as_deref(), Some("1.2.3"));
        assert_eq!(info.build_command.as_deref(), Some("npm run build"));
        assert!(info.is_web);
        assert_eq!(info.kind, "vite");
        assert_eq!(info.framework, "Vite");
    }

    #[test]
    fn tauri_projects_are_desktop() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            package_with(
                "",
                r#""vite":"1""#,
                r#""tauri":"tauri","build":"vite build""#,
            ),
        )
        .unwrap();
        fs::create_dir_all(dir.path().join("src-tauri")).unwrap();
        fs::write(dir.path().join("src-tauri/tauri.conf.json"), "{}").unwrap();

        let info = detect(dir.path(), &[ProviderId::Vercel]);
        assert_eq!(info.kind, "tauri");
        assert_eq!(info.framework, "Tauri");
        assert!(!info.is_web);
        assert_eq!(
            info.build_command.as_deref(),
            Some("npm run tauri build")
        );
    }

    #[test]
    fn detects_electron_and_uses_the_packaging_script() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            package_with(
                "",
                r#""electron":"1","vite":"1""#,
                r#""make":"electron-forge make","build":"vite build""#,
            ),
        )
        .unwrap();

        let info = detect(dir.path(), &[]);
        assert_eq!(info.kind, "electron");
        assert_eq!(info.framework, "Electron");
        assert!(!info.is_web);
        assert_eq!(info.build_command.as_deref(), Some("npm run make"));
    }

    #[test]
    fn detects_capacitor() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            package_with(
                r#""@capacitor/core":"1""#,
                r#""vite":"1""#,
                r#""build":"vite build""#,
            ),
        )
        .unwrap();

        let info = detect(dir.path(), &[]);
        assert_eq!(info.kind, "capacitor");
        assert_eq!(info.framework, "Capacitor");
        assert!(!info.is_web);
    }

    #[test]
    fn detects_expo_and_react_native() {
        let expo_dir = tempfile::tempdir().unwrap();
        fs::write(
            expo_dir.path().join("package.json"),
            package_with(r#""expo":"1""#, "", ""),
        )
        .unwrap();
        let expo = detect(expo_dir.path(), &[]);
        assert_eq!(expo.kind, "expo");
        assert!(!expo.is_web);

        let rn_dir = tempfile::tempdir().unwrap();
        fs::write(
            rn_dir.path().join("package.json"),
            package_with(r#""react-native":"1""#, "", ""),
        )
        .unwrap();
        let rn = detect(rn_dir.path(), &[]);
        assert_eq!(rn.kind, "react-native");
    }

    #[test]
    fn detects_next_as_web() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            package_with(r#""next":"1""#, "", r#""build":"next build""#),
        )
        .unwrap();

        let info = detect(dir.path(), &[]);
        assert_eq!(info.framework, "Next.js");
        assert!(info.is_web);
    }

    #[test]
    fn detects_flutter_and_picks_a_native_target() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("pubspec.yaml"),
            "name: demo\nversion: 2.0.0+4\ndependencies:\n  flutter:\n    sdk: flutter\n",
        )
        .unwrap();
        fs::create_dir(dir.path().join("android")).unwrap();

        let info = detect(dir.path(), &[]);
        assert_eq!(info.kind, "flutter");
        assert_eq!(info.framework, "Flutter");
        assert_eq!(info.version.as_deref(), Some("2.0.0"));
        assert!(!info.is_web);
        assert!(info
            .build_command
            .as_deref()
            .is_some_and(|command| command.starts_with("flutter build ")));
    }

    #[test]
    fn rust_projects_use_cargo_release() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.4.0\"\n",
        )
        .unwrap();

        let info = detect(dir.path(), &[]);
        assert_eq!(info.version.as_deref(), Some("0.4.0"));
        assert_eq!(info.build_command.as_deref(), Some("cargo build --release"));
        assert_eq!(info.framework, "Rust");
        assert!(!info.is_web);
    }

    #[test]
    fn web_providers_mark_project_as_web() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("package.json"), "{}").unwrap();

        let info = detect(dir.path(), &[ProviderId::Netlify]);
        assert!(info.is_web);
        assert_eq!(info.web_providers, vec![ProviderId::Netlify]);
    }

    #[test]
    fn runs_a_build_command_and_captures_output() {
        let dir = tempfile::tempdir().unwrap();
        let result = run(dir.path(), "echo hola-mlagit", &[]).unwrap();
        assert!(result.success);
        assert!(result.output.contains("hola-mlagit"));
        assert_eq!(result.exit_code, Some(0));
    }

    #[test]
    fn passes_environment_variables_to_the_build() {
        let dir = tempfile::tempdir().unwrap();
        let command = if cfg!(windows) {
            "echo %MLAGIT_TEST%"
        } else {
            "echo $MLAGIT_TEST"
        };
        let result = run(
            dir.path(),
            command,
            &[("MLAGIT_TEST".to_string(), "firma-ok".to_string())],
        )
        .unwrap();
        assert!(result.success);
        assert!(result.output.contains("firma-ok"));
    }

    #[test]
    fn finds_installer_artifacts_for_the_current_version_only() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("src-tauri/target/release/bundle");
        fs::create_dir_all(base.join("msi")).unwrap();
        fs::create_dir_all(base.join("nsis")).unwrap();
        fs::write(base.join("msi/app_1.0.3_x64.msi"), "msi").unwrap();
        fs::write(base.join("nsis/app_1.0.3_x64-setup.exe"), "exe").unwrap();
        fs::write(base.join("nsis/app_1.0.3_x64-setup.exe.sig"), "sig").unwrap();
        fs::write(base.join("msi/app_1.0.2_x64.msi"), "old").unwrap();
        fs::write(base.join("nsis/readme.txt"), "no").unwrap();

        let artifacts = find_artifacts(dir.path(), Some("1.0.3"), false);
        let names: Vec<String> = artifacts
            .iter()
            .map(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(artifacts.len(), 2);
        assert!(names.iter().any(|name| name.ends_with(".msi")));
        assert!(names.iter().any(|name| name.ends_with(".exe")));
        assert!(!names.iter().any(|name| name.ends_with(".sig")));
        assert!(!names.iter().any(|name| name.contains("1.0.2")));

        let signed = find_artifacts(dir.path(), Some("1.0.3"), true);
        assert_eq!(signed.len(), 3);
    }

    #[test]
    fn archives_artifacts_by_version_and_excludes_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git/info")).unwrap();
        let artifact = dir.path().join("installer.msi");
        std::fs::write(&artifact, "msi").unwrap();

        let archived = archive_artifacts(
            dir.path(),
            Some("1.0.3"),
            &[artifact.to_string_lossy().into_owned()],
            "build output",
        )
        .unwrap();

        assert!(archived.ends_with("MlaGIT/1.0.3"));
        assert_eq!(
            std::fs::read_to_string(archived.join("installer.msi")).unwrap(),
            "msi"
        );
        assert_eq!(
            std::fs::read_to_string(archived.join("build.log")).unwrap(),
            "build output"
        );
        assert!(archived.join("manifest.json").is_file());

        let exclude =
            std::fs::read_to_string(dir.path().join(".git/info/exclude")).unwrap();
        assert_eq!(exclude.matches("MlaGIT/").count(), 1);

        archive_artifacts(
            dir.path(),
            Some("1.0.3"),
            &[artifact.to_string_lossy().into_owned()],
            "again",
        )
        .unwrap();
        let exclude =
            std::fs::read_to_string(dir.path().join(".git/info/exclude")).unwrap();
        assert_eq!(exclude.matches("MlaGIT/").count(), 1);
    }

    #[test]
    fn finds_the_last_compiled_version() {
        let dir = tempfile::tempdir().unwrap();
        for (version, built_at) in [
            ("1.0.2", "2026-12-01T10:00:00Z"),
            ("1.0.3", "2026-12-06T10:00:00Z"),
        ] {
            let folder = dir.path().join("MlaGIT").join(version);
            fs::create_dir_all(&folder).unwrap();
            fs::write(
                folder.join("manifest.json"),
                format!(
                    r#"{{"version":"{version}","builtAt":"{built_at}"}}"#
                ),
            )
            .unwrap();
        }

        let last = last_compiled(dir.path()).unwrap();
        assert_eq!(last.version, "1.0.3");
        assert_eq!(last.built_at.as_deref(), Some("2026-12-06T10:00:00Z"));
    }

    #[test]
    fn tauri_signing_is_required_when_updater_artifacts_are_enabled() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src-tauri")).unwrap();
        fs::write(
            dir.path().join("src-tauri/tauri.conf.json"),
            r#"{"bundle":{"createUpdaterArtifacts":true}}"#,
        )
        .unwrap();

        let info = detect(dir.path(), &[]);
        assert!(info.requires_signing);
        assert!(!info.signing_configured);
    }

    #[test]
    fn parses_versions_and_ignores_invalid_tags() {
        assert_eq!(parse_version("v1.0.3"), Some(vec![1, 0, 3]));
        assert_eq!(parse_version("1.2"), Some(vec![1, 2]));
        assert_eq!(parse_version("v2.0.0-beta.1"), Some(vec![2, 0, 0]));
        assert_eq!(parse_version("nightly"), None);
        assert_eq!(parse_version("v1"), None);
    }

    #[test]
    fn finds_the_highest_local_version_tag() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let signature = git2::Signature::now("Test", "test@example.com").unwrap();
        let tree_id = {
            let mut index = repo.index().unwrap();
            let tree_id = index.write_tree().unwrap();
            tree_id
        };
        let tree = repo.find_tree(tree_id).unwrap();
        let oid = repo
            .commit(Some("HEAD"), &signature, &signature, "init", &tree, &[])
            .unwrap();
        let object = repo.find_object(oid, None).unwrap();
        for tag in ["v1.0.3", "v1.1.0", "v2.0.0", "nightly"] {
            repo.tag_lightweight(tag, &object, false).unwrap();
        }

        assert_eq!(
            latest_local_version(dir.path()).as_deref(),
            Some("v2.0.0")
        );
    }
}
