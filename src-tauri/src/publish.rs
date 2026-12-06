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

pub fn detect(project_path: &Path, links: &[ProviderId]) -> BuildInfo {
    let package = read_package_json(project_path);
    let package_manager = package_manager(project_path);
    let is_tauri = project_path.join("src-tauri/tauri.conf.json").is_file();

    let build_command = if is_tauri {
        if package
            .as_ref()
            .is_some_and(|package| package.scripts.contains_key("tauri"))
        {
            Some(format!("{package_manager} run tauri build"))
        } else {
            Some("cargo tauri build".to_string())
        }
    } else if package
        .as_ref()
        .is_some_and(|package| package.scripts.contains_key("build"))
    {
        Some(format!("{package_manager} run build"))
    } else if project_path.join("Cargo.toml").is_file() {
        Some("cargo build --release".to_string())
    } else {
        None
    };

    let web_providers: Vec<ProviderId> = links
        .iter()
        .copied()
        .filter(|id| WEB_PROVIDERS.contains(id))
        .collect();

    let framework = package
        .as_ref()
        .map(|package| has_web_framework(package))
        .unwrap_or(false);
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

    let is_web = !is_tauri && (!web_providers.is_empty() || framework || web_config);

    let kind = if is_tauri {
        "tauri"
    } else if package.is_some() {
        "node"
    } else if project_path.join("Cargo.toml").is_file() {
        "rust"
    } else {
        "unknown"
    };

    BuildInfo {
        version: package
            .as_ref()
            .and_then(|package| package.version.clone())
            .or_else(|| cargo_version(project_path)),
        kind: kind.to_string(),
        build_command,
        is_web,
        web_providers,
    }
}

pub fn run(project_path: &Path, command: &str) -> AppResult<BuildResult> {
    let log_path = std::env::temp_dir().join(format!(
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
        .stderr(Stdio::from(stderr));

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
    })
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

fn has_web_framework(package: &PackageJson) -> bool {
    const FRAMEWORKS: [&str; 8] = [
        "next",
        "nuxt",
        "astro",
        "@sveltejs/kit",
        "react-scripts",
        "gatsby",
        "@remix-run/dev",
        "vite",
    ];
    FRAMEWORKS.iter().any(|name| {
        package.dependencies.contains_key(*name) || package.dev_dependencies.contains_key(*name)
    })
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

fn read_tail(path: &Path) -> String {
    let Ok(bytes) = std::fs::read(path) else {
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

    #[test]
    fn detects_node_build_and_web_framework() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            r#"{"version":"1.2.3","scripts":{"build":"vite build"},"devDependencies":{"vite":"1"}}"#,
        )
        .unwrap();

        let info = detect(dir.path(), &[]);
        assert_eq!(info.version.as_deref(), Some("1.2.3"));
        assert_eq!(info.build_command.as_deref(), Some("npm run build"));
        assert!(info.is_web);
        assert_eq!(info.kind, "node");
    }

    #[test]
    fn tauri_projects_are_desktop_even_with_vite() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            r#"{"version":"0.1.0","scripts":{"tauri":"tauri","build":"vite build"},"devDependencies":{"vite":"1"}}"#,
        )
        .unwrap();
        fs::create_dir_all(dir.path().join("src-tauri")).unwrap();
        fs::write(dir.path().join("src-tauri/tauri.conf.json"), "{}").unwrap();

        let info = detect(dir.path(), &[ProviderId::Vercel]);
        assert_eq!(info.kind, "tauri");
        assert!(!info.is_web);
        assert_eq!(
            info.build_command.as_deref(),
            Some("npm run tauri build")
        );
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
        let result = run(dir.path(), "echo hola-mlagit").unwrap();
        assert!(result.success);
        assert!(result.output.contains("hola-mlagit"));
        assert_eq!(result.exit_code, Some(0));
    }
}
