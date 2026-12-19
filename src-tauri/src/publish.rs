use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use base64::Engine;
use regex::Regex;
use serde::Deserialize;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;
use crate::domain::publish::{
    BuildInfo, BuildResult, BuildTarget, CompiledVersion, ReleaseAsset, SigningCandidate,
    UpdateSimulation,
};

const BUILD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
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
    #[serde(default)]
    build: Option<serde_json::Value>,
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
    let frameworks = detect_frameworks(project_path, package.as_ref());
    let framework = frameworks.first().copied().unwrap_or(UNKNOWN);
    let detected_build_command = build_command(project_path, framework, package.as_ref(), package_manager);
    let detected_dev_command = dev_command(project_path, framework, package.as_ref(), package_manager);
    let detected_dev_url = dev_url(project_path, framework, package.as_ref());
    let detected_port = detected_dev_url
        .as_deref()
        .and_then(crate::env::manifest::port_from_url);
    let environment = crate::env::manifest::resolve(
        project_path,
        detected_dev_command.as_deref(),
        detected_build_command.as_deref(),
        detected_port,
    );
    let final_build_command = environment.commands.build.clone().or(detected_build_command);
    let final_dev_command = environment.commands.dev.clone().or(detected_dev_command);
    let final_dev_url = if let Some(port) = environment.port {
        if detected_port == Some(port) {
            detected_dev_url
        } else {
            Some(format!("http://localhost:{port}"))
        }
    } else {
        detected_dev_url
    };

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
    let builds = compiled_builds(project_path);
    let compiled = builds.first();
    let requires_signing = tauri_requires_signing(project_path);
    // Las claves de firma solo importan en proyectos Tauri: evitar recorrer
    // directorios y leer archivos en webs/Electron/móvil.
    let signing_candidates = if requires_signing || framework.id == "tauri" {
        signing_candidates(project_path)
    } else {
        Vec::new()
    };

    let targets = frameworks
        .iter()
        .map(|candidate| {
            let candidate_build =
                build_command(project_path, *candidate, package.as_ref(), package_manager);
            let candidate_dev =
                dev_command(project_path, *candidate, package.as_ref(), package_manager);
            let candidate_url = dev_url(project_path, *candidate, package.as_ref());
            let candidate_native = matches!(
                candidate.id,
                "tauri" | "electron" | "capacitor" | "expo" | "react-native" | "flutter"
            );
            let candidate_web_framework = matches!(
                candidate.id,
                "next" | "nuxt" | "astro" | "sveltekit" | "remix" | "gatsby" | "vite"
            );
            let candidate_is_web = candidate_web_framework
                || (!candidate_native && (!web_providers.is_empty() || web_config));
            BuildTarget {
                kind: candidate.id.to_string(),
                framework: candidate.label.to_string(),
                build_command: candidate_build,
                dev_command: candidate_dev,
                dev_url: candidate_url,
                is_web: candidate_is_web,
                requires_signing: candidate.id == "tauri" && requires_signing,
            }
        })
        .collect::<Vec<_>>();

    BuildInfo {
        version: package
            .as_ref()
            .and_then(|package| package.version.clone())
            .or_else(|| cargo_version(project_path))
            .or_else(|| pubspec_version(project_path)),
        kind: framework.id.to_string(),
        framework: framework.label.to_string(),
        build_command: final_build_command,
        dev_command: final_dev_command,
        dev_url: final_dev_url,
        is_web,
        web_providers,
        requires_signing,
        signing_configured: false,
        signing_candidates,
        last_compiled_version: compiled.as_ref().map(|build| build.version.clone()),
        last_compiled_at: compiled.as_ref().and_then(|build| build.built_at.clone()),
        last_compiled_dir: compiled
            .as_ref()
            .map(|build| build.directory.to_string_lossy().into_owned()),
        compiled_versions: builds
            .iter()
            .map(|build| CompiledVersion {
                version: build.version.clone(),
                built_at: build.built_at.clone(),
                dir: build.directory.to_string_lossy().into_owned(),
                artifacts: build.artifacts.clone(),
            })
            .collect(),
        environment,
        targets: Some(targets),
    }
}

/// Cambia el `BuildInfo` detectado al target elegido por el usuario (Tauri,
/// Electron, etc.) antes de testear, compilar o publicar.
pub fn apply_target(info: &mut BuildInfo, kind: Option<&str>) -> AppResult<()> {
    let Some(kind) = kind.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(());
    };
    let targets = info.targets.as_deref().unwrap_or(&[]);
    let target = targets
        .iter()
        .find(|target| target.kind == kind)
        .cloned()
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Config,
                format!("el proyecto no tiene la versión '{kind}'"),
            )
        })?;
    info.kind = target.kind;
    info.framework = target.framework;
    info.build_command = target.build_command.clone();
    info.dev_command = target.dev_command.clone();
    info.dev_url = target.dev_url.clone();
    info.is_web = target.is_web;
    info.requires_signing = target.requires_signing;
    info.environment.commands.dev = target.dev_command;
    info.environment.commands.build = target.build_command;
    if let Some(port) = info
        .dev_url
        .as_deref()
        .and_then(crate::env::manifest::port_from_url)
    {
        info.environment.port = Some(port);
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct CompiledBuild {
    pub version: String,
    pub built_at: Option<String>,
    pub directory: std::path::PathBuf,
    pub artifacts: Vec<String>,
}

/// All archived builds under `MlaGIT/<version>/`, newest first.
pub fn compiled_builds(project_path: &Path) -> Vec<CompiledBuild> {
    let Ok(entries) = std::fs::read_dir(project_path.join("MlaGIT")) else {
        return Vec::new();
    };
    let mut builds = Vec::new();

    for entry in entries.flatten() {
        let directory = entry.path();
        if !directory.is_dir() {
            continue;
        }
        if matches!(
            directory.file_name().and_then(|value| value.to_str()),
            Some("logs")
        ) {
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
            });
        let Some(version) = version else {
            continue;
        };
        let built_at = manifest
            .as_ref()
            .and_then(|value| value.get("builtAt"))
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .or_else(|| {
                let modified = directory.metadata().ok()?.modified().ok()?;
                Some(chrono::DateTime::<chrono::Utc>::from(modified).to_rfc3339())
            });
        let artifacts = manifest
            .as_ref()
            .and_then(|value| value.get("artifacts"))
            .and_then(|value| value.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();

        builds.push(CompiledBuild {
            version,
            built_at,
            directory,
            artifacts,
        });
    }

    builds.sort_by(|left, right| {
        right
            .built_at
            .cmp(&left.built_at)
            .then_with(|| match (parse_version(&left.version), parse_version(&right.version)) {
                (Some(a), Some(b)) => b.cmp(&a),
                _ => right.version.cmp(&left.version),
            })
    });
    builds
}

/// Reads the most recent `MlaGIT/<version>/manifest.json`.
pub fn last_compiled(project_path: &Path) -> Option<CompiledBuild> {
    compiled_builds(project_path).into_iter().next()
}

/// Release assets archived for `version` in `MlaGIT/<version>/`, keeping the
/// archived file names (they are already the release names). Empty when that
/// build was never archived.
pub fn archived_release_assets(project_path: &Path, version: &str) -> Vec<ReleaseAsset> {
    archived_release_assets_for(project_path, version, None)
}

/// Como [`archived_release_assets`], pero limitado al target indicado cuando
/// el manifiesto guarda varias versiones (Tauri/Electron) bajo la misma versión.
pub fn archived_release_assets_for(
    project_path: &Path,
    version: &str,
    kind: Option<&str>,
) -> Vec<ReleaseAsset> {
    let clean = version.trim().trim_start_matches('v');
    if clean.is_empty() {
        return Vec::new();
    }
    let directory = project_path.join("MlaGIT").join(clean);
    let manifest = std::fs::read_to_string(directory.join("manifest.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
    let target_names = kind.and_then(|kind| {
        manifest
            .as_ref()?
            .get("targets")?
            .get(kind)?
            .get("artifacts")?
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
    });
    let names: Vec<String> = if let Some(names) = target_names {
        names
    } else if let Some(value) = manifest {
        value
            .get("artifacts")
            .and_then(|items| items.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    } else {
            std::fs::read_dir(&directory)
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|path| path.is_file())
                        .filter(|path| {
                            !matches!(
                                path.file_name().and_then(|name| name.to_str()),
                                Some("manifest.json" | "build.log")
                            )
                        })
                        .filter_map(|path| {
                            path.file_name()
                                .and_then(|name| name.to_str())
                                .map(str::to_string)
                        })
                        .collect()
                })
                .unwrap_or_default()
        };

    names
        .into_iter()
        .filter_map(|name| {
            let path = directory.join(&name);
            path.is_file().then_some(ReleaseAsset { name, path })
        })
        .collect()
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

/// Private keys found in `~/.tauri` and the project, flagged when their public
/// key matches the updater `pubkey` configured by the project.
pub fn signing_candidates(project_path: &Path) -> Vec<SigningCandidate> {
    signing_candidates_in(project_path, home_dir().as_deref())
}

fn signing_candidates_in(project_path: &Path, home: Option<&Path>) -> Vec<SigningCandidate> {
    let target = project_public_key(project_path);
    let mut files = Vec::new();

    if let Some(home) = home {
        collect_key_files(&home.join(".tauri"), &mut files);
    }
    collect_key_files(project_path, &mut files);
    collect_key_files(&project_path.join("src-tauri"), &mut files);

    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    for path in files {
        let key = path.to_string_lossy().into_owned();
        if !seen.insert(key.clone()) {
            continue;
        }
        let public_key = public_key_file(&path).and_then(|raw| public_key_id(&raw));
        let matches_project = matches!((&target, &public_key), (Some(target), Some(public)) if target == public);
        candidates.push(SigningCandidate {
            path: key,
            public_key,
            matches_project,
        });
    }

    candidates.sort_by(|left, right| {
        right
            .matches_project
            .cmp(&left.matches_project)
            .then_with(|| left.path.cmp(&right.path))
    });
    candidates
}

pub fn project_public_key(project_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(project_path.join("src-tauri/tauri.conf.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    value
        .pointer("/plugins/updater/pubkey")
        .or_else(|| value.pointer("/tauri/updater/pubkey"))
        .and_then(|value| value.as_str())
        .and_then(public_key_id)
}

fn public_key_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_else(|| trimmed.to_string());
    let first = decoded.lines().next()?.trim();
    let id = first.rsplit(':').next()?.trim();
    (id.len() >= 8 && id.chars().all(|value| value.is_ascii_hexdigit()))
        .then(|| id.to_ascii_uppercase())
}

fn public_key_file(key_path: &Path) -> Option<String> {
    for candidate in [
        key_path.with_extension("key.pub"),
        PathBuf::from(format!("{}.pub", key_path.display())),
    ] {
        if candidate.is_file() {
            return std::fs::read_to_string(candidate).ok();
        }
    }
    None
}

fn collect_key_files(directory: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = file_name_lower(&path);
        if name.ends_with(".key") && !name.ends_with(".key.pub") {
            out.push(path);
        }
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// Rejects files that are not a Tauri/minisign private key (for example a
/// Google `client_secret.json`) before storing them in the keychain.
pub fn validate_signing_key(content: &str) -> AppResult<()> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorCode::Config,
            "el archivo de la clave está vacío",
        ));
    }

    let lower = trimmed.to_lowercase();
    if lower.starts_with('{')
        || lower.contains("\"client_secret\"")
        || lower.contains("apps.googleusercontent.com")
    {
        return Err(AppError::new(
            ErrorCode::Config,
            "ese archivo es un client_secret de Google/Firebase, no la clave de firma de Tauri",
        ));
    }

    let looks_like_key = lower.starts_with("untrusted comment")
        || lower.starts_with("dw50cnvzdgvk")
        || (trimmed.len() > 80
            && trimmed.chars().all(|value| {
                value.is_ascii_alphanumeric() || matches!(value, '+' | '/' | '=' | '\n' | '\r')
            }));
    if looks_like_key {
        Ok(())
    } else {
        Err(AppError::new(
            ErrorCode::Config,
            "no parece una clave privada de Tauri (minisign). Esperaba un archivo .key generado con `tauri signer generate`.",
        ))
    }
}

/// Path for a new updater key: `~/.tauri/<app>-<timestamp>.key`.
pub fn new_signing_key_path(project_path: &Path) -> AppResult<PathBuf> {
    let home = home_dir().ok_or_else(|| {
        AppError::new(ErrorCode::Config, "no se encontró la carpeta del usuario")
    })?;
    let directory = home.join(".tauri");
    std::fs::create_dir_all(&directory)?;
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    Ok(directory.join(format!("{}-{stamp}.key", app_name(project_path))))
}

/// Replaces the updater `pubkey` in `tauri.conf.json` without reformatting the
/// rest of the file.
pub fn write_public_key(project_path: &Path, public_key: &str) -> AppResult<PathBuf> {
    let path = project_path.join("src-tauri/tauri.conf.json");
    let raw = std::fs::read_to_string(&path)?;
    let value: serde_json::Value = serde_json::from_str(&raw).map_err(|error| {
        AppError::new(ErrorCode::Config, "tauri.conf.json no es un JSON válido")
            .with_details(error.to_string())
    })?;
    let current = value
        .pointer("/plugins/updater/pubkey")
        .or_else(|| value.pointer("/tauri/updater/pubkey"))
        .and_then(|value| value.as_str())
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Config,
                "el proyecto no tiene una pubkey de updater en tauri.conf.json",
            )
        })?;

    std::fs::write(&path, raw.replacen(current, public_key, 1))?;
    Ok(path)
}

pub fn tauri_product_name(project_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(project_path.join("src-tauri/tauri.conf.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    value
        .pointer("/productName")
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

pub fn updater_endpoint(project_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(project_path.join("src-tauri/tauri.conf.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    value
        .pointer("/plugins/updater/endpoints/0")
        .or_else(|| value.pointer("/tauri/updater/endpoints/0"))
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

pub fn updater_public_key(project_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(project_path.join("src-tauri/tauri.conf.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    value
        .pointer("/plugins/updater/pubkey")
        .or_else(|| value.pointer("/tauri/updater/pubkey"))
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

/// Installed app version, read from the Windows uninstall registry.
#[cfg(windows)]
pub fn installed_version(project_path: &Path) -> Option<String> {
    let product = tauri_product_name(project_path)?;
    let escaped = product.replace('\'', "''");
    let script = format!(
        "$paths = @('HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*','HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*','HKLM:\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*'); Get-ItemProperty $paths -ErrorAction SilentlyContinue | Where-Object {{ $_.DisplayName -eq '{escaped}' }} | Select-Object -First 1 -ExpandProperty DisplayVersion"
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!version.is_empty()).then_some(version)
}

#[cfg(not(windows))]
pub fn installed_version(_project_path: &Path) -> Option<String> {
    None
}

pub fn version_is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => latest.trim() != current.trim(),
    }
}

fn decode_base64_text(value: &str) -> String {
    let trimmed = value.trim();
    base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .filter(|text| text.contains("untrusted comment"))
        .unwrap_or_else(|| trimmed.to_string())
}

pub fn signature_key_id(value: &str) -> Option<String> {
    let text = decode_base64_text(value);
    let line = text.lines().nth(1)?;
    let blob = base64::engine::general_purpose::STANDARD
        .decode(line.trim())
        .ok()?;
    if blob.len() < 10 {
        return None;
    }
    let mut id = blob[2..10].to_vec();
    id.reverse();
    Some(id.iter().map(|byte| format!("{byte:02X}")).collect())
}

pub fn verify_update_signature(
    public_key: &str,
    signature: &str,
    data: &[u8],
) -> AppResult<()> {
    let public_text = decode_base64_text(public_key);
    let public = if public_text.starts_with("untrusted comment") {
        minisign_verify::PublicKey::decode(&public_text)
    } else {
        minisign_verify::PublicKey::from_base64(public_key.trim())
    }
    .map_err(|error| {
        AppError::new(ErrorCode::Config, "pubkey de updater inválida")
            .with_details(error.to_string())
    })?;

    let signature_text = decode_base64_text(signature);
    let signature = minisign_verify::Signature::decode(&signature_text).map_err(|error| {
        AppError::new(ErrorCode::Config, "firma de actualización inválida")
            .with_details(error.to_string())
    })?;

    public.verify(data, &signature, true).map_err(|error| {
        AppError::new(
            ErrorCode::Config,
            "la firma no verifica con la pubkey del proyecto",
        )
        .with_details(error.to_string())
    })
}

#[derive(Clone, Deserialize)]
struct PlatformEntry {
    signature: String,
    url: String,
}

#[derive(Deserialize)]
struct LatestManifest {
    version: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    pub_date: Option<String>,
    #[serde(default)]
    platforms: HashMap<String, PlatformEntry>,
}

fn select_platform(
    platforms: &HashMap<String, PlatformEntry>,
) -> Option<(String, PlatformEntry)> {
    let preferred: &[&str] = if cfg!(windows) {
        &["windows-x86_64", "windows-x86_64-msi"]
    } else if cfg!(target_os = "macos") {
        &["darwin-aarch64", "darwin-x86_64"]
    } else {
        &["linux-x86_64"]
    };

    for key in preferred {
        if let Some(entry) = platforms.get(*key) {
            return Some(((*key).to_string(), entry.clone()));
        }
    }
    platforms
        .iter()
        .next()
        .map(|(key, entry)| (key.clone(), entry.clone()))
}

/// End-to-end check of the updater: fetches `latest.json`, compares the
/// installed version, downloads the installer and verifies its signature with
/// the project pubkey. It never installs anything.
pub async fn simulate_update(
    project_path: &Path,
    endpoint: &str,
    current_version: Option<&str>,
    installed_version: Option<&str>,
) -> UpdateSimulation {
    let mut report = UpdateSimulation {
        endpoint: endpoint.to_string(),
        current_version: current_version.map(str::to_string),
        installed_version: installed_version.map(str::to_string),
        ..UpdateSimulation::default()
    };

    let client = match reqwest::Client::builder()
        .user_agent("MlaGIT-update-simulator")
        .timeout(Duration::from_secs(120))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            report.error = Some(format!("no se pudo crear el cliente HTTP: {error}"));
            return report;
        }
    };

    let response = match client.get(endpoint).send().await {
        Ok(response) => response,
        Err(error) => {
            report.error = Some(format!("no se pudo leer latest.json: {error}"));
            return report;
        }
    };
    if !response.status().is_success() {
        report.error = Some(format!(
            "latest.json respondió HTTP {}",
            response.status().as_u16()
        ));
        return report;
    }
    let manifest: LatestManifest = match response.json().await {
        Ok(manifest) => manifest,
        Err(error) => {
            report.error = Some(format!("latest.json no es válido: {error}"));
            return report;
        }
    };

    report.reachable = true;
    report.latest_version = Some(manifest.version.clone());
    report.notes = manifest.notes;
    report.published_at = manifest.pub_date;

    let baseline = installed_version.or(current_version);
    report.update_available = baseline
        .map(|version| version_is_newer(&manifest.version, version))
        .unwrap_or(true);

    let Some((platform, entry)) = select_platform(&manifest.platforms) else {
        report.error = Some("latest.json no incluye una plataforma para este sistema".to_string());
        return report;
    };
    report.platform = Some(platform);
    report.asset_url = Some(entry.url.clone());

    let project_public_key = updater_public_key(project_path);
    report.public_key_id = project_public_key.as_deref().and_then(public_key_id);
    report.signature_key_id = signature_key_id(&entry.signature);
    report.key_matches = matches!(
        (&report.public_key_id, &report.signature_key_id),
        (Some(public), Some(signature)) if public == signature
    );

    let asset = match client.get(&entry.url).send().await {
        Ok(asset) => asset,
        Err(error) => {
            report.error = Some(format!("no se pudo descargar el instalador: {error}"));
            return report;
        }
    };
    if !asset.status().is_success() {
        report.error = Some(format!(
            "el instalador respondió HTTP {}",
            asset.status().as_u16()
        ));
        return report;
    }
    let bytes = match asset.bytes().await {
        Ok(bytes) => bytes,
        Err(error) => {
            report.error = Some(format!("no se pudo leer el instalador: {error}"));
            return report;
        }
    };
    report.asset_size = Some(bytes.len() as u32);

    match project_public_key {
        Some(public_key) => {
            match verify_update_signature(&public_key, &entry.signature, &bytes) {
                Ok(()) => report.signature_valid = true,
                Err(error) => {
                    let details = error.details.filter(|value| !value.is_empty());
                    report.error = Some(match details {
                        Some(details) => format!("la firma no verifica: {details}"),
                        None => format!("la firma no verifica: {}", error.message),
                    });
                }
            }
        }
        None => report.error = Some("el proyecto no tiene pubkey de updater".to_string()),
    }

    report
}

fn detect_frameworks(
    project_path: &Path,
    package: Option<&PackageJson>,
) -> Vec<Framework> {
    if has_flutter(project_path) {
        return vec![FLUTTER];
    }

    let mut frameworks = Vec::new();
    if project_path.join("src-tauri/tauri.conf.json").is_file() {
        frameworks.push(TAURI);
    }
    if package.is_some_and(|package| is_electron_project(package)) {
        frameworks.push(ELECTRON);
    }
    if !frameworks.is_empty() {
        return frameworks;
    }

    if let Some(package) = package {
        if has_dep(package, "@capacitor/core") || has_capacitor_config(project_path) {
            return vec![CAPACITOR];
        }
        if has_dep(package, "expo") {
            return vec![EXPO];
        }
        if has_dep(package, "react-native") {
            return vec![REACT_NATIVE];
        }
        if has_dep(package, "next") {
            return vec![NEXT];
        }
        if has_dep(package, "nuxt") {
            return vec![NUXT];
        }
        if has_dep(package, "astro") {
            return vec![ASTRO];
        }
        if has_dep(package, "@sveltejs/kit") {
            return vec![SVELTEKIT];
        }
        if has_dep(package, "@remix-run/dev") || has_dep(package, "remix") {
            return vec![REMIX];
        }
        if has_dep(package, "gatsby") {
            return vec![GATSBY];
        }
        if has_dep(package, "vite") {
            return vec![VITE];
        }
        return vec![NODE];
    }

    if project_path.join("Cargo.toml").is_file() {
        vec![RUST]
    } else {
        vec![UNKNOWN]
    }
}

fn is_electron_project(package: &PackageJson) -> bool {
    has_dep(package, "electron")
        || has_dep(package, "electron-builder")
        || has_dep(package, "@electron-forge/cli")
        || package.scripts.keys().any(|name| {
            name == "electron" || name.starts_with("electron:") || name.starts_with("electron-")
        })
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
        "capacitor" => capacitor_build(project_path, package, package_manager),
        "expo" | "react-native" => android_gradle(project_path, None).or_else(|| {
            package.and_then(|package| {
                package
                    .scripts
                    .contains_key("build")
                    .then(|| format!("{package_manager} run build"))
            })
        }),
        "electron" => package.and_then(|package| {
            first_script(
                package,
                &[
                    "electron:build",
                    "electron-build",
                    "electron:dist",
                    "electron:package",
                    "build:electron",
                    "dist:electron",
                    "dist",
                    "make",
                    "package",
                    "build:win",
                    "build",
                ],
            )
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

/// Command that opens the project in development mode, without packaging an
/// installer. Returned for the **Testear** button.
fn dev_command(
    _project_path: &Path,
    framework: Framework,
    package: Option<&PackageJson>,
    package_manager: &str,
) -> Option<String> {
    let script = |names: &[&str]| {
        package.and_then(|package| {
            first_script(package, names).map(|script| format!("{package_manager} run {script}"))
        })
    };

    match framework.id {
        "tauri" => Some(
            if package.is_some_and(|package| package.scripts.contains_key("tauri")) {
                format!("{package_manager} run tauri dev")
            } else {
                "cargo tauri dev".to_string()
            },
        ),
        "electron" => script(&[
            "electron:dev",
            "electron-dev",
            "dev:electron",
            "dev:desktop",
            "dev",
            "start",
            "electron",
        ])
        .or_else(|| Some("npx electron .".to_string())),
        "flutter" => Some("flutter run".to_string()),
        "capacitor" => Some("npx cap run android".to_string()),
        "expo" => script(&["start", "dev"]).or_else(|| Some("npx expo start".to_string())),
        "react-native" => {
            script(&["start", "dev"]).or_else(|| Some("npx react-native start".to_string()))
        }
        "rust" => Some("cargo run".to_string()),
        _ => script(&["dev", "start"]).or_else(|| {
            package
                .filter(|package| package.scripts.contains_key("serve"))
                .map(|_| format!("{package_manager} run serve"))
        }),
    }
    .filter(|command| !command.trim().is_empty())
}

/// URL where the development server listens, used by the web viewer.
fn dev_url(
    project_path: &Path,
    framework: Framework,
    package: Option<&PackageJson>,
) -> Option<String> {
    if framework.id == "tauri" {
        if let Ok(raw) = std::fs::read_to_string(project_path.join("src-tauri/tauri.conf.json")) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(url) = value.pointer("/build/devUrl").and_then(|url| url.as_str()) {
                    if !url.trim().is_empty() {
                        return Some(url.trim().to_string());
                    }
                }
            }
        }
    }

    let port_from_script = package.and_then(|package| {
        [
            "electron:dev",
            "electron-dev",
            "dev:electron",
            "dev",
            "start",
            "serve",
        ]
        .iter()
        .find_map(|name| package.scripts.get(*name))
        .and_then(|script| port_in_text(script))
    });
    if let Some(port) = port_from_script {
        return Some(format!("http://localhost:{port}"));
    }

    for config in [
        "vite.config.ts",
        "vite.config.js",
        "vite.config.mjs",
        "nuxt.config.ts",
        "astro.config.mjs",
    ] {
        if let Ok(raw) = std::fs::read_to_string(project_path.join(config)) {
            if raw.contains("server") || raw.contains("devServer") {
                if let Some(port) = port_in_text(&raw) {
                    return Some(format!("http://localhost:{port}"));
                }
            }
        }
    }

    let port = match framework.id {
        "next" | "nuxt" | "remix" => 3000,
        "astro" => 4321,
        "gatsby" => 8000,
        "vite" | "sveltekit" => 5173,
        "capacitor" => 5173,
        _ => return None,
    };
    Some(format!("http://localhost:{port}"))
}

fn port_in_text(raw: &str) -> Option<u16> {
    let pattern = Regex::new(r"(?:--port[ =]?|-p[ =]?|PORT=|port\s*:\s*)(\d{2,5})")
        .expect("dev port regex");
    pattern
        .captures(raw)
        .and_then(|captures| captures.get(1))
        .and_then(|value| value.as_str().parse::<u16>().ok())
}

fn capacitor_build(
    project_path: &Path,
    package: Option<&PackageJson>,
    package_manager: &str,
) -> Option<String> {
    let web = package.and_then(|package| {
        package
            .scripts
            .contains_key("build")
            .then(|| format!("{package_manager} run build"))
    });

    if !project_path.join("android").is_dir() {
        return web;
    }

    let sync = "npx cap sync android".to_string();
    let prefix = match web {
        Some(web) => format!("{web} && {sync}"),
        None => sync,
    };
    android_gradle(project_path, Some(prefix))
}

/// Builds an Android APK when the project has a Gradle wrapper. Release APKs
/// are only used when the project has a signing config; otherwise a debug APK
/// is produced (installable, but not store-ready).
fn android_gradle(project_path: &Path, prefix: Option<String>) -> Option<String> {
    let wrapper = if cfg!(windows) {
        "android/gradlew.bat"
    } else {
        "android/gradlew"
    };
    if !project_path.join(wrapper).is_file() {
        return None;
    }

    let executable = if cfg!(windows) {
        ".\\gradlew.bat"
    } else {
        "./gradlew"
    };
    let task = if android_signed(project_path) {
        "assembleRelease"
    } else {
        "assembleDebug"
    };
    let gradle = format!("cd android && {executable} {task}");
    Some(match prefix {
        Some(prefix) => format!("{prefix} && {gradle}"),
        None => gradle,
    })
}

fn android_signed(project_path: &Path) -> bool {
    ["android/app/build.gradle", "android/app/build.gradle.kts"]
        .iter()
        .filter_map(|file| std::fs::read_to_string(project_path.join(file)).ok())
        .any(|raw| raw.contains("signingConfigs") && raw.contains("storeFile"))
}

fn first_script(package: &PackageJson, candidates: &[&str]) -> Option<String> {
    candidates
        .iter()
        .find(|script| package.scripts.contains_key(**script))
        .map(|script| (*script).to_string())
}

pub(crate) fn capacitor_web_command(path: &Path) -> Option<String> {
    let package = read_package_json(path)?;
    let manager = package_manager(path);
    for name in ["dev", "start", "serve"] {
        if let Some(script) = package.scripts.get(name) {
            if !script.contains("cap run") && !script.contains("capacitor run") {
                return Some(format!("{manager} run {name}"));
            }
        }
    }
    has_dep(&package, "vite").then(|| "npx --no-install vite".to_string())
}

/// Typecheck and lint commands worth running before a web deploy.
pub fn extra_checks(project_path: &Path) -> Vec<(String, String)> {
    let Some(package) = read_package_json(project_path) else {
        return Vec::new();
    };
    let package_manager = package_manager(project_path);
    let mut checks = Vec::new();

    if let Some(script) = first_script(&package, &["typecheck", "type-check"]) {
        checks.push((
            "Tipos".to_string(),
            format!("{package_manager} run {script}"),
        ));
    } else if project_path.join("tsconfig.json").is_file() {
        let command = match package_manager {
            "pnpm" => "pnpm exec tsc --noEmit",
            "yarn" => "yarn tsc --noEmit",
            "bun" => "bunx tsc --noEmit",
            _ => "npx tsc --noEmit",
        };
        checks.push(("Tipos".to_string(), command.to_string()));
    }

    if let Some(script) = first_script(&package, &["lint"]) {
        checks.push(("Lint".to_string(), format!("{package_manager} run {script}")));
    }

    checks
}

fn flutter_build(project_path: &Path) -> Option<String> {
    if project_path.join("android").is_dir() {
        return Some("flutter build apk --release".to_string());
    }

    let targets: &[&str] = if cfg!(windows) {
        &["windows", "web"]
    } else if cfg!(target_os = "macos") {
        &["macos", "ios", "web"]
    } else {
        &["linux", "web"]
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

pub struct BuildProgressState {
    percent: u8,
    stage: String,
    detail: Option<String>,
    crates_compiled: u32,
    gradle_tasks: u32,
    lines_seen: u32,
}

impl BuildProgressState {
    fn new() -> Self {
        Self {
            percent: 16,
            stage: "Compilando proyecto…".to_string(),
            detail: None,
            crates_compiled: 0,
            gradle_tasks: 0,
            lines_seen: 0,
        }
    }

    fn feed(&mut self, line: &str) -> bool {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return false;
        }
        self.lines_seen = self.lines_seen.saturating_add(1);
        let prev = (self.percent, self.stage.clone(), self.detail.clone());
        let lower = trimmed.to_ascii_lowercase();

        if lower.contains("transforming") || lower.contains("building client environment") || lower.contains("creating an optimized production build") {
            self.percent = self.percent.max(24);
            self.stage = "Compilando frontend…".to_string();
            self.detail = Some(trimmed.chars().take(120).collect());
        } else if lower.contains("rendering chunks") || lower.contains("computing gzip") || lower.contains("collecting page data") {
            self.percent = self.percent.max(36);
            self.stage = "Empaquetando frontend…".to_string();
            self.detail = Some(trimmed.chars().take(120).collect());
        } else if lower.contains("built in ") || lower.contains("compiled successfully") {
            self.percent = self.percent.max(44);
            self.stage = "Frontend compilado".to_string();
            self.detail = Some(trimmed.chars().take(120).collect());
        } else if trimmed.starts_with("Compiling ") {
            self.crates_compiled = self.crates_compiled.saturating_add(1);
            let next = (46 + (self.crates_compiled / 2).min(36)).min(82) as u8;
            self.percent = self.percent.max(next);
            self.stage = format!("Compilando Rust ({})…", self.crates_compiled);
            self.detail = Some(trimmed.chars().take(120).collect());
        } else if trimmed.starts_with("Finished ") {
            self.percent = self.percent.max(85);
            self.stage = "Binario compilado".to_string();
            self.detail = Some(trimmed.chars().take(120).collect());
        } else if lower.contains("bundling ")
            || lower.contains("running makensis")
            || lower.contains("running candle")
            || lower.contains("running light")
            || lower.contains("signing ")
            || lower.contains("creating updater")
        {
            self.percent = self.percent.max(90);
            self.stage = "Generando instaladores…".to_string();
            self.detail = Some(trimmed.chars().take(120).collect());
        } else if trimmed.starts_with("> Task :") {
            self.gradle_tasks = self.gradle_tasks.saturating_add(1);
            let next = (24 + (self.gradle_tasks * 2).min(64)).min(88) as u8;
            self.percent = self.percent.max(next);
            self.stage = "Compilando app móvil…".to_string();
            self.detail = Some(trimmed.chars().take(120).collect());
        } else if self.lines_seen % 12 == 0 && self.percent < 78 {
            self.percent = (self.percent + 2).min(78);
        }

        prev.0 != self.percent || prev.1 != self.stage || prev.2 != self.detail
    }
}

pub fn run(
    project_path: &Path,
    command: &str,
    env: &[(String, String)],
) -> AppResult<BuildResult> {
    run_with_progress(project_path, command, env, |_, _, _| {})
}

pub fn run_with_progress<F>(
    project_path: &Path,
    command: &str,
    env: &[(String, String)],
    on_progress: F,
) -> AppResult<BuildResult>
where
    F: Fn(u8, &str, Option<&str>),
{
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
        .stderr(Stdio::from(stderr))
        .envs(env.iter().map(|(key, value)| (key.as_str(), value.as_str())));

    let started = Instant::now();
    let mut child = process.spawn().map_err(|err| {
        AppError::new(ErrorCode::Config, "no se pudo iniciar la compilación")
            .with_details(err.to_string())
    })?;

    let mut progress = BuildProgressState::new();
    let mut read_offset: u64 = 0;
    let mut partial = String::new();
    on_progress(progress.percent, &progress.stage, progress.detail.as_deref());

    let drain_log = |offset: &mut u64,
                     buf_str: &mut String,
                     state: &mut BuildProgressState| {
        let Ok(mut file) = std::fs::File::open(&log_path) else {
            return;
        };
        use std::io::{Read, Seek, SeekFrom};
        if file.seek(SeekFrom::Start(*offset)).is_err() {
            return;
        }
        let mut chunk = Vec::new();
        if let Ok(n) = file.read_to_end(&mut chunk) {
            if n == 0 {
                return;
            }
            *offset += n as u64;
            buf_str.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(pos) = buf_str.find(['\n', '\r']) {
                let line = buf_str[..pos].to_string();
                buf_str.drain(..=pos);
                if state.feed(&line) {
                    on_progress(state.percent, &state.stage, state.detail.as_deref());
                }
            }
        }
    };

    let status = loop {
        drain_log(&mut read_offset, &mut partial, &mut progress);
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > BUILD_TIMEOUT => {
                kill_process_tree(&mut child);
                let _ = std::fs::remove_file(&log_path);
                return Err(AppError::new(
                    ErrorCode::Config,
                    "la compilación superó los 30 minutos",
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(err) => {
                kill_process_tree(&mut child);
                let _ = std::fs::remove_file(&log_path);
                return Err(AppError::new(
                    ErrorCode::Config,
                    "no se pudo esperar a la compilación",
                )
                .with_details(err.to_string()));
            }
        }
    };
    drain_log(&mut read_offset, &mut partial, &mut progress);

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

/// `child.kill()` on Windows only kills `cmd.exe`; the build keeps running in
/// the background and can lock the next build. Kill the whole tree instead.
fn kill_process_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .output();
    }
    #[cfg(not(windows))]
    {
        let _ = child.kill();
    }
    let _ = child.wait();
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

/// Final asset name used on GitHub: `<app>-<version>.<ext>` (for example
/// `FicaTostadoresAPPv2-1.0.3.msi`). Signature files keep their installer
/// extension (`...exe.sig`).
pub fn release_name(app: &str, version: &str, path: &Path) -> String {
    let version = version.trim().trim_start_matches('v');
    let version = if version.is_empty() { "0.0.0" } else { version };
    let lower = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("asset")
        .to_lowercase();
    let extension = if let Some(installer) = lower.strip_suffix(".sig") {
        let inner = Path::new(installer)
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("bin");
        // The Windows updater only needs one signature; keep it as
        // `<app>-<version>.sig` (as published) and prefix the rest.
        if inner == "exe" {
            "sig".to_string()
        } else {
            format!("{inner}.sig")
        }
    } else if lower.ends_with(".app.tar.gz") {
        "app.tar.gz".to_string()
    } else {
        Path::new(&lower)
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("bin")
            .to_string()
    };
    format!("{app}-{version}.{extension}")
}

/// Name used as the prefix of release assets: the project folder without
/// spaces (`FicaTostadoresAPPv2`), falling back to `app`.
pub fn app_name(project_path: &Path) -> String {
    let raw = project_path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("app");
    let cleaned: String = raw
        .chars()
        .filter(|value| value.is_ascii_alphanumeric() || matches!(value, '-' | '_' | '.'))
        .collect();
    if cleaned.is_empty() {
        "app".to_string()
    } else {
        cleaned
    }
}

fn is_mobile(kind: &str) -> bool {
    matches!(kind, "capacitor" | "expo" | "react-native" | "flutter")
}

/// Collects the files that a release should upload and assigns them their
/// GitHub name (`<app>-<version>.<ext>`).
pub fn release_assets(
    project_path: &Path,
    kind: &str,
    version: Option<&str>,
    include_signatures: bool,
) -> Vec<ReleaseAsset> {
    let raw_version = version.filter(|value| !value.trim().is_empty());
    let version = sanitize_version(raw_version);
    let app = app_name(project_path);

    let files = if is_mobile(kind) {
        find_apks(project_path)
    } else if kind == "electron" {
        // electron-builder names the installer and latest.yml itself; the
        // updater depends on those exact names, so don't rename them.
        return find_electron_installers(project_path, Some(version.as_str()))
            .into_iter()
            .map(|path| ReleaseAsset {
                name: path
                    .file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or("asset")
                    .to_string(),
                path,
            })
            .collect();
    } else {
        find_artifacts(project_path, raw_version, include_signatures)
    };

    files
        .into_iter()
        .map(|path| ReleaseAsset {
            name: release_name(&app, &version, &path),
            path,
        })
        .collect()
}

/// Newest APK produced by Capacitor, React Native, Expo or Flutter.
fn find_apks(project_path: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for directory in [
        "android/app/build/outputs/apk/release",
        "android/app/build/outputs/apk/debug",
        "build/app/outputs/flutter-apk",
        "build/app/outputs/apk/release",
        "build/app/outputs/apk/debug",
    ] {
        collect_files(&project_path.join(directory), &mut files);
    }

    files.retain(|path| {
        path.extension()
            .and_then(|value| value.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("apk"))
    });
    sort_newest_first(&mut files);
    files.truncate(1);
    files
}

fn electron_output_dirs(project_path: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(package) = read_package_json(project_path) {
        if let Some(output) = package
            .build
            .as_ref()
            .and_then(|build| build.pointer("/directories/output"))
            .and_then(|value| value.as_str())
        {
            dirs.push(project_path.join(output));
        }
    }
    for fallback in ["dist", "release", "out", "dist_electron"] {
        let path = project_path.join(fallback);
        if !dirs.contains(&path) {
            dirs.push(path);
        }
    }
    dirs
}

fn yaml_version(path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    raw.lines().find_map(|line| {
        line.trim()
            .strip_prefix("version:")
            .map(|value| value.trim().trim_matches('"').trim_matches('\'').to_string())
    })
}

fn is_electron_installer(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_lowercase()
            .as_str(),
        "exe" | "msi" | "dmg" | "appimage" | "deb" | "rpm" | "zip"
    )
}

fn find_electron_installers(
    project_path: &Path,
    version: Option<&str>,
) -> Vec<std::path::PathBuf> {
    let target = version
        .map(|value| value.trim().trim_start_matches('v').to_lowercase())
        .filter(|value| !value.is_empty());
    let mut candidates = Vec::new();
    let mut manifests = Vec::new();

    for directory in electron_output_dirs(project_path) {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = file_name_lower(&path);
            if name.ends_with(".blockmap") {
                continue;
            }
            if name.starts_with("latest") && name.ends_with(".yml") {
                if let Some(target) = &target {
                    let file_version = yaml_version(&path).map(|value| value.to_lowercase());
                    if file_version.as_deref() != Some(target.as_str()) {
                        continue;
                    }
                }
                manifests.push(path);
                continue;
            }
            if !is_electron_installer(&path)
                || name.contains("uninstall")
                || name.contains("elevate")
            {
                continue;
            }
            if let Some(target) = &target {
                if !name.contains(target) {
                    continue;
                }
            }
            candidates.push(path);
        }
    }

    // Prefer the real installer over portable/unpacked executables.
    let has_setup = candidates.iter().any(|path| {
        let name = file_name_lower(path);
        name.contains("setup") || name.contains("installer")
    });
    if has_setup {
        candidates.retain(|path| {
            let name = file_name_lower(path);
            name.contains("setup") || name.contains("installer")
        });
    }

    let mut assets = candidates.clone();
    for installer in &candidates {
        let blockmap = PathBuf::from(format!("{}.blockmap", installer.display()));
        if blockmap.is_file() {
            assets.push(blockmap);
        }
    }
    assets.extend(manifests);

    let mut seen = HashSet::new();
    assets.retain(|path| seen.insert(path.clone()));
    sort_newest_first(&mut assets);
    assets.truncate(MAX_ARTIFACTS);
    assets
}

fn sort_newest_first(files: &mut [std::path::PathBuf]) {
    files.sort_by(|left, right| {
        let left_time = std::fs::metadata(left)
            .and_then(|meta| meta.modified())
            .ok();
        let right_time = std::fs::metadata(right)
            .and_then(|meta| meta.modified())
            .ok();
        right_time.cmp(&left_time)
    });
}

/// Manifest consumed by the mobile app updater (`latest.json` in the release).
pub fn mobile_manifest(
    tag: &str,
    release_url: &str,
    published_at: &str,
    owner: &str,
    repo: &str,
    assets: &[ReleaseAsset],
) -> (String, Vec<u8>) {
    let entries: Vec<serde_json::Value> = assets
        .iter()
        .filter(|asset| asset.name.to_lowercase().ends_with(".apk"))
        .map(|asset| {
            let size = std::fs::metadata(&asset.path)
                .map(|meta| meta.len())
                .unwrap_or(0);
            serde_json::json!({
                "name": asset.name,
                "browser_download_url": format!(
                    "https://github.com/{owner}/{repo}/releases/download/{tag}/{}",
                    asset.name
                ),
                "size": size,
            })
        })
        .collect();

    let manifest = serde_json::json!({
        "tag_name": tag,
        "name": tag,
        "body": "Publicado con MlaGIT",
        "html_url": release_url,
        "published_at": published_at,
        "assets": entries,
    });
    (
        "latest.json".to_string(),
        serde_json::to_vec_pretty(&manifest).unwrap_or_default(),
    )
}

/// Builds the `latest.json` manifest used by the Tauri updater. Returns
/// `None` when there are no signed installers to advertise.
pub fn latest_manifest(
    tag: &str,
    owner: &str,
    repo: &str,
    assets: &[ReleaseAsset],
) -> Option<(String, Vec<u8>)> {
    let version = tag.trim().trim_start_matches('v').to_string();
    let mut platforms = serde_json::Map::new();

    for installer in assets {
        let Some(platform) = installer_platform(&installer.name) else {
            continue;
        };
        let Some(signature) = signature_for(assets, installer) else {
            continue;
        };
        let url = format!(
            "https://github.com/{owner}/{repo}/releases/download/{tag}/{}",
            installer.name
        );
        platforms.insert(
            platform.to_string(),
            serde_json::json!({ "signature": signature, "url": url }),
        );
    }

    if platforms.is_empty() {
        return None;
    }

    let manifest = serde_json::json!({
        "version": version,
        "notes": "Publicado con MlaGIT",
        "pub_date": chrono::Utc::now().to_rfc3339(),
        "platforms": platforms,
    });
    Some((
        "latest.json".to_string(),
        serde_json::to_vec_pretty(&manifest).ok()?,
    ))
}

fn signature_for(assets: &[ReleaseAsset], installer: &ReleaseAsset) -> Option<String> {
    let specific = format!("{}.sig", installer.name);
    let generic = installer
        .name
        .strip_suffix(".exe")
        .map(|stem| format!("{stem}.sig"));

    let asset = assets
        .iter()
        .find(|candidate| candidate.name == specific)
        .or_else(|| {
            generic
                .as_ref()
                .and_then(|name| assets.iter().find(|candidate| &candidate.name == name))
        })?;
    std::fs::read_to_string(&asset.path)
        .ok()
        .map(|value| value.trim().to_string())
}

fn installer_platform(asset_name: &str) -> Option<&'static str> {
    let name = asset_name.to_lowercase();
    if name.ends_with(".exe") {
        Some("windows-x86_64")
    } else if name.ends_with(".msi") {
        Some("windows-x86_64-msi")
    } else if name.ends_with(".app.tar.gz") {
        Some(if name.contains("aarch64") || name.contains("arm64") {
            "darwin-aarch64"
        } else {
            "darwin-x86_64"
        })
    } else if name.ends_with(".appimage") {
        Some("linux-x86_64")
    } else {
        None
    }
}

/// Copies the built artifacts into `<project>/MlaGIT/<version>/` using their
/// release names together with the build log and a manifest, and keeps that
/// folder out of git status.
pub fn archive_artifacts(
    project_path: &Path,
    version: Option<&str>,
    assets: &[ReleaseAsset],
    output: &str,
) -> AppResult<std::path::PathBuf> {
    archive_artifacts_for(project_path, version, None, assets, output)
}

/// Archiva los artefactos de un target. Si el proyecto tiene varios (Tauri y
/// Electron), conserva en `MlaGIT/<version>/` los artefactos de los otros
/// targets y registra cada uno en `manifest.json` bajo `targets`.
pub fn archive_artifacts_for(
    project_path: &Path,
    version: Option<&str>,
    kind: Option<&str>,
    assets: &[ReleaseAsset],
    output: &str,
) -> AppResult<std::path::PathBuf> {
    let version = sanitize_version(version);
    let directory = project_path.join("MlaGIT").join(&version);
    let Some(kind) = kind.map(str::trim).filter(|value| !value.is_empty()) else {
        if directory.exists() {
            std::fs::remove_dir_all(&directory)?;
        }
        std::fs::create_dir_all(&directory)?;

        let mut copied = Vec::new();
        for asset in assets {
            if !asset.path.is_file() {
                continue;
            }
            std::fs::copy(&asset.path, directory.join(&asset.name))?;
            copied.push(asset.name.clone());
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
        return Ok(directory);
    };

    let existing = std::fs::read_to_string(directory.join("manifest.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
    let mut targets: serde_json::Map<String, serde_json::Value> = existing
        .as_ref()
        .and_then(|value| value.get("targets"))
        .and_then(|value| value.as_object())
        .cloned()
        .unwrap_or_default();

    if targets.is_empty() && directory.exists() {
        std::fs::remove_dir_all(&directory)?;
    }
    std::fs::create_dir_all(&directory)?;

    let previous_names: Vec<String> = targets
        .get(kind)
        .and_then(|value| value.get("artifacts"))
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let other_names: Vec<String> = targets
        .iter()
        .filter(|(target, _)| target.as_str() != kind)
        .flat_map(|(_, value)| {
            value
                .get("artifacts")
                .and_then(|items| items.as_array())
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
        .collect();
    for name in previous_names {
        if !other_names.contains(&name) {
            let _ = std::fs::remove_file(directory.join(&name));
        }
    }

    let mut copied = Vec::new();
    for asset in assets {
        if !asset.path.is_file() {
            continue;
        }
        std::fs::copy(&asset.path, directory.join(&asset.name))?;
        copied.push(asset.name.clone());
    }

    let built_at = chrono::Utc::now().to_rfc3339();
    targets.insert(
        kind.to_string(),
        serde_json::json!({
            "builtAt": built_at,
            "artifacts": copied,
        }),
    );
    let mut all_artifacts: Vec<String> = Vec::new();
    for value in targets.values() {
        if let Some(items) = value.get("artifacts").and_then(|items| items.as_array()) {
            for item in items.iter().filter_map(|item| item.as_str()) {
                if !all_artifacts.iter().any(|name| name == item) {
                    all_artifacts.push(item.to_string());
                }
            }
        }
    }

    std::fs::write(directory.join("build.log"), output)?;
    let manifest = serde_json::json!({
        "version": version,
        "builtAt": built_at,
        "artifacts": all_artifacts,
        "targets": targets,
    });
    std::fs::write(
        directory.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;

    ensure_git_excluded(project_path, "MlaGIT/")?;
    Ok(directory)
}

pub fn valid_version(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

/// Writes `version` into the project manifests before a build. Returns the
/// files that changed (relative to the project).
pub fn set_project_version(project_path: &Path, version: &str) -> AppResult<Vec<String>> {
    let version = version.trim().trim_start_matches('v');
    if !valid_version(version) {
        return Err(AppError::new(
            ErrorCode::Config,
            "versión inválida: usa solo letras, números, punto, guion o +",
        ));
    }
    let base = version.split('+').next().unwrap_or(version);
    let mut changed = Vec::new();

    for file in ["package.json", "src-tauri/tauri.conf.json"] {
        let path = project_path.join(file);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(updated) = replace_json_version(&raw, base) {
            if updated != raw {
                std::fs::write(&path, updated)?;
                changed.push(file.to_string());
            }
        }
    }

    let cargo = project_path.join("src-tauri/Cargo.toml");
    if let Ok(raw) = std::fs::read_to_string(&cargo) {
        let pattern = Regex::new(r#"(?m)^(version\s*=\s*")[^"]*(")"#).expect("cargo regex");
        let updated = pattern
            .replacen(&raw, 1, format!("${{1}}{base}${{2}}"))
            .to_string();
        if updated != raw {
            std::fs::write(&cargo, updated)?;
            changed.push("src-tauri/Cargo.toml".to_string());
        }
    }

    for file in ["android/app/build.gradle", "android/app/build.gradle.kts"] {
        let path = project_path.join(file);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let updated = bump_android_version(&raw, base);
        if updated != raw {
            std::fs::write(&path, updated)?;
            changed.push(file.to_string());
        }
    }

    let pubspec = project_path.join("pubspec.yaml");
    if let Ok(raw) = std::fs::read_to_string(&pubspec) {
        let pattern = Regex::new(r"(?m)^version:\s*\S+").expect("pubspec regex");
        let value = if version.contains('+') {
            version.to_string()
        } else {
            format!("{base}+{}", numeric_code(base))
        };
        let updated = pattern
            .replacen(&raw, 1, format!("version: {value}"))
            .to_string();
        if updated != raw {
            std::fs::write(&pubspec, updated)?;
            changed.push("pubspec.yaml".to_string());
        }
    }

    for file in ["src/lib/app-info.ts", "src/app-info.ts", "app-info.ts"] {
        let path = project_path.join(file);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let pattern = Regex::new(r#"(?m)^(\s*version\s*:\s*")[^"]*(")"#).expect("app-info regex");
        let updated = pattern
            .replacen(&raw, 1, format!("${{1}}{base}${{2}}"))
            .to_string();
        if updated != raw {
            std::fs::write(&path, updated)?;
            changed.push(file.to_string());
        }
    }

    Ok(changed)
}

fn replace_json_version(raw: &str, version: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let pattern =
        Regex::new(r#"(?m)^(\s*"version"\s*:\s*")[^"]*(")"#).expect("json version regex");

    if value.get("version").is_some() {
        return Some(
            pattern
                .replacen(raw, 1, format!("${{1}}{version}${{2}}"))
                .to_string(),
        );
    }

    let index = raw.find('{')? + 1;
    let mut updated = String::with_capacity(raw.len() + version.len() + 16);
    updated.push_str(&raw[..index]);
    updated.push_str(&format!("\n  \"version\": \"{version}\","));
    updated.push_str(&raw[index..]);
    Some(updated)
}

fn bump_android_version(raw: &str, version: &str) -> String {
    let name = Regex::new(r#"versionName(\s*=\s*|\s+)"[^"]*""#).expect("versionName regex");
    let updated = name
        .replacen(raw, 1, format!("versionName${{1}}\"{version}\""))
        .to_string();
    let code = Regex::new(r"versionCode(\s*=\s*|\s+)\d+").expect("versionCode regex");
    code.replacen(&updated, 1, format!("versionCode${{1}}{}", numeric_code(version)))
        .to_string()
}

fn numeric_code(version: &str) -> u32 {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = core.split('.').map(|part| part.parse::<u32>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    major * 10_000 + minor * 100 + patch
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
    fn detects_tauri_and_electron_targets_in_the_same_folder() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            package_with(
                "",
                r#""electron":"1","vite":"1""#,
                r#""tauri":"tauri","electron:dev":"electron .","electron:build":"electron-builder","build":"vite build""#,
            ),
        )
        .unwrap();
        fs::create_dir_all(dir.path().join("src-tauri")).unwrap();
        fs::write(
            dir.path().join("src-tauri/tauri.conf.json"),
            r#"{"build":{"devUrl":"http://localhost:1420"}}"#,
        )
        .unwrap();

        let mut info = detect(dir.path(), &[]);
        assert_eq!(info.kind, "tauri");
        let targets = info.targets.clone().unwrap();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].kind, "tauri");
        assert_eq!(targets[0].dev_command.as_deref(), Some("npm run tauri dev"));
        assert_eq!(targets[0].dev_url.as_deref(), Some("http://localhost:1420"));
        assert_eq!(targets[1].kind, "electron");
        assert_eq!(
            targets[1].build_command.as_deref(),
            Some("npm run electron:build")
        );
        assert_eq!(
            targets[1].dev_command.as_deref(),
            Some("npm run electron:dev")
        );
        assert!(!targets[1].is_web);

        apply_target(&mut info, Some("electron")).unwrap();
        assert_eq!(info.kind, "electron");
        assert_eq!(
            info.build_command.as_deref(),
            Some("npm run electron:build")
        );
        assert_eq!(
            info.environment.commands.dev.as_deref(),
            Some("npm run electron:dev")
        );
        assert!(!info.requires_signing);

        apply_target(&mut info, Some("tauri")).unwrap();
        assert_eq!(info.kind, "tauri");
        assert_eq!(info.build_command.as_deref(), Some("npm run tauri build"));
        assert!(apply_target(&mut info, Some("desconocido")).is_err());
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
        assert_eq!(
            info.build_command.as_deref(),
            Some("flutter build apk --release")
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
    fn names_release_assets_after_the_project_and_version() {
        assert_eq!(
            app_name(Path::new("C:/Project/Fica TostadoresAPPv2")),
            "FicaTostadoresAPPv2"
        );
        assert_eq!(
            release_name(
                "FicaTostadoresAPPv2",
                "v1.0.3",
                Path::new("bundle/nsis/Fica Tostadores_1.0.3_x64-setup.exe")
            ),
            "FicaTostadoresAPPv2-1.0.3.exe"
        );
        assert_eq!(
            release_name(
                "FicaTostadoresAPPv2",
                "1.0.3",
                Path::new("bundle/nsis/Fica Tostadores_1.0.3_x64-setup.exe.sig")
            ),
            "FicaTostadoresAPPv2-1.0.3.sig"
        );
        assert_eq!(
            release_name(
                "Demo",
                "1.0.3",
                Path::new("bundle/msi/demo_1.0.3_x64_en-US.msi")
            ),
            "Demo-1.0.3.msi"
        );
    }

    #[test]
    fn builds_latest_json_for_signed_tauri_assets() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Demo-1.0.3.exe");
        let exe_sig = dir.path().join("Demo-1.0.3.sig");
        let msi = dir.path().join("Demo-1.0.3.msi");
        let msi_sig = dir.path().join("Demo-1.0.3.msi.sig");
        fs::write(&exe, "exe").unwrap();
        fs::write(&exe_sig, "exe-signature").unwrap();
        fs::write(&msi, "msi").unwrap();
        fs::write(&msi_sig, "msi-signature").unwrap();

        let assets = vec![
            ReleaseAsset {
                path: exe,
                name: "Demo-1.0.3.exe".to_string(),
            },
            ReleaseAsset {
                path: exe_sig,
                name: "Demo-1.0.3.sig".to_string(),
            },
            ReleaseAsset {
                path: msi,
                name: "Demo-1.0.3.msi".to_string(),
            },
            ReleaseAsset {
                path: msi_sig,
                name: "Demo-1.0.3.msi.sig".to_string(),
            },
        ];

        let (name, bytes) = latest_manifest("v1.0.3", "mla", "demo", &assets).unwrap();
        assert_eq!(name, "latest.json");
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["version"], "1.0.3");
        assert_eq!(
            json["platforms"]["windows-x86_64"]["signature"],
            "exe-signature"
        );
        assert_eq!(
            json["platforms"]["windows-x86_64"]["url"],
            "https://github.com/mla/demo/releases/download/v1.0.3/Demo-1.0.3.exe"
        );
        assert_eq!(
            json["platforms"]["windows-x86_64-msi"]["signature"],
            "msi-signature"
        );

        let unsigned = vec![ReleaseAsset {
            path: dir.path().join("Demo-1.0.3.exe"),
            name: "Demo-1.0.3.exe".to_string(),
        }];
        assert!(latest_manifest("v1.0.3", "mla", "demo", &unsigned).is_none());
    }

    #[test]
    fn capacitor_builds_the_web_app_then_the_android_apk() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            package_with(
                r#""@capacitor/core":"1","@capacitor/android":"1""#,
                r#""vite":"1""#,
                r#""build":"vite build""#,
            ),
        )
        .unwrap();
        fs::create_dir_all(dir.path().join("android")).unwrap();
        fs::write(dir.path().join("android/gradlew.bat"), "").unwrap();
        fs::write(dir.path().join("android/gradlew"), "").unwrap();

        let info = detect(dir.path(), &[]);
        let command = info.build_command.unwrap();
        assert!(command.contains("npm run build"));
        assert!(command.contains("npx cap sync android"));
        assert!(command.ends_with("assembleDebug"));

        fs::create_dir_all(dir.path().join("android/app")).unwrap();
        fs::write(
            dir.path().join("android/app/build.gradle"),
            "android { signingConfigs { release { storeFile file('x.jks') } } }",
        )
        .unwrap();
        let signed = detect(dir.path(), &[]).build_command.unwrap();
        assert!(signed.ends_with("assembleRelease"));
    }

    #[test]
    fn finds_the_newest_apk_for_mobile_projects() {
        let dir = tempfile::tempdir().unwrap();
        let apk = dir
            .path()
            .join("android/app/build/outputs/apk/debug/app-debug.apk");
        fs::create_dir_all(apk.parent().unwrap()).unwrap();
        fs::write(&apk, "apk").unwrap();

        let assets = release_assets(dir.path(), "capacitor", Some("1.0.3"), false);
        assert_eq!(assets.len(), 1);
        assert_eq!(
            assets[0].name,
            format!("{}-1.0.3.apk", app_name(dir.path()))
        );
        assert_eq!(assets[0].path, apk);
    }

    #[test]
    fn builds_the_mobile_latest_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let apk = dir.path().join("App-1.0.5.apk");
        fs::write(&apk, "apk").unwrap();

        let (name, bytes) = mobile_manifest(
            "1.0.5",
            "https://github.com/mla/demo/releases/tag/1.0.5",
            "2026-12-07T10:00:00Z",
            "mla",
            "demo",
            &[ReleaseAsset {
                path: apk,
                name: "App-1.0.5.apk".to_string(),
            }],
        );

        assert_eq!(name, "latest.json");
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["tag_name"], "1.0.5");
        assert_eq!(json["assets"][0]["name"], "App-1.0.5.apk");
        assert_eq!(json["assets"][0]["size"], 3);
        assert_eq!(
            json["assets"][0]["browser_download_url"],
            "https://github.com/mla/demo/releases/download/1.0.5/App-1.0.5.apk"
        );
    }

    #[test]
    fn collects_electron_setup_blockmap_and_latest_yml() {
        let dir = tempfile::tempdir().unwrap();
        let dist = dir.path().join("dist");
        std::fs::create_dir_all(dist.join("win-unpacked/resources")).unwrap();
        std::fs::write(dist.join("MLA-POS-Setup-1.0.6.exe"), "installer").unwrap();
        std::fs::write(dist.join("MLA-POS-Setup-1.0.6.exe.blockmap"), "blockmap").unwrap();
        std::fs::write(
            dist.join("latest.yml"),
            "version: 1.0.6\npath: MLA-POS-Setup-1.0.6.exe\n",
        )
        .unwrap();
        std::fs::write(dist.join("MLA-POS-Setup-1.0.5.exe"), "old").unwrap();
        std::fs::write(dist.join("win-unpacked/resources/elevate.exe"), "elevate").unwrap();
        std::fs::write(dist.join("win-unpacked/MLA POS.exe"), "app").unwrap();
        std::fs::write(
            dist.join("MLA-POS-Setup-1.0.6.__uninstaller.exe"),
            "uninstaller",
        )
        .unwrap();

        let assets = release_assets(dir.path(), "electron", Some("1.0.6"), false);
        let names: Vec<String> = assets.iter().map(|asset| asset.name.clone()).collect();

        assert_eq!(assets.len(), 3);
        assert!(names.contains(&"MLA-POS-Setup-1.0.6.exe".to_string()));
        assert!(names.contains(&"MLA-POS-Setup-1.0.6.exe.blockmap".to_string()));
        assert!(names.contains(&"latest.yml".to_string()));
        assert!(!names.iter().any(|name| name.contains("1.0.5")));
        assert!(!names.iter().any(|name| name.contains("elevate")));
        assert!(!names.iter().any(|name| name.contains("uninstaller")));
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
            &[ReleaseAsset {
                path: artifact.clone(),
                name: "demo-1.0.3.msi".to_string(),
            }],
            "build output",
        )
        .unwrap();

        assert!(archived.ends_with("MlaGIT/1.0.3"));
        assert_eq!(
            std::fs::read_to_string(archived.join("demo-1.0.3.msi")).unwrap(),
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

        std::fs::write(archived.join("stale-old-name.exe"), "old").unwrap();
        archive_artifacts(
            dir.path(),
            Some("1.0.3"),
            &[ReleaseAsset {
                path: artifact,
                name: "demo-1.0.3.msi".to_string(),
            }],
            "again",
        )
        .unwrap();
        assert!(!archived.join("stale-old-name.exe").exists());
        let exclude =
            std::fs::read_to_string(dir.path().join(".git/info/exclude")).unwrap();
        assert_eq!(exclude.matches("MlaGIT/").count(), 1);
    }

    #[test]
    fn keeps_both_targets_artifacts_under_the_same_version() {
        let dir = tempfile::tempdir().unwrap();
        let tauri_asset = dir.path().join("tauri-installer.exe");
        let electron_asset = dir.path().join("electron-installer.exe");
        fs::write(&tauri_asset, "tauri").unwrap();
        fs::write(&electron_asset, "electron").unwrap();

        let archived = archive_artifacts_for(
            dir.path(),
            Some("1.2.0"),
            Some("tauri"),
            &[ReleaseAsset {
                path: tauri_asset,
                name: "app-1.2.0.exe".to_string(),
            }],
            "tauri build",
        )
        .unwrap();
        archive_artifacts_for(
            dir.path(),
            Some("1.2.0"),
            Some("electron"),
            &[ReleaseAsset {
                path: electron_asset,
                name: "App-Setup-1.2.0.exe".to_string(),
            }],
            "electron build",
        )
        .unwrap();

        assert!(archived.join("app-1.2.0.exe").is_file());
        assert!(archived.join("App-Setup-1.2.0.exe").is_file());
        let tauri = archived_release_assets_for(dir.path(), "1.2.0", Some("tauri"));
        assert_eq!(tauri.len(), 1);
        assert_eq!(tauri[0].name, "app-1.2.0.exe");
        let electron = archived_release_assets_for(dir.path(), "1.2.0", Some("electron"));
        assert_eq!(electron.len(), 1);
        assert_eq!(electron[0].name, "App-Setup-1.2.0.exe");
    }

    #[test]
    fn skips_signing_key_scan_for_non_tauri_projects() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("demo.key"), "private").unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            package_with(r#""vite":"1""#, "", r#""build":"vite build""#),
        )
        .unwrap();

        let web = detect(dir.path(), &[]);
        assert!(!web.requires_signing);
        assert!(web.signing_candidates.is_empty());

        std::fs::create_dir_all(dir.path().join("src-tauri")).unwrap();
        std::fs::write(dir.path().join("src-tauri/tauri.conf.json"), "{}").unwrap();
        let tauri = detect(dir.path(), &[]);
        assert!(tauri
            .signing_candidates
            .iter()
            .any(|candidate| candidate.path.ends_with("demo.key")));
    }

    #[test]
    fn detects_the_dev_command_for_each_framework() {
        let tauri = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tauri.path().join("src-tauri")).unwrap();
        std::fs::write(
            tauri.path().join("src-tauri/tauri.conf.json"),
            r#"{"build":{"devUrl":"http://localhost:1420"}}"#,
        )
        .unwrap();
        std::fs::write(
            tauri.path().join("package.json"),
            package_with("", "", r#""tauri":"tauri""#),
        )
        .unwrap();
        assert_eq!(
            detect(tauri.path(), &[]).dev_command.as_deref(),
            Some("npm run tauri dev")
        );
        assert_eq!(
            detect(tauri.path(), &[]).dev_url.as_deref(),
            Some("http://localhost:1420")
        );

        let electron = tempfile::tempdir().unwrap();
        std::fs::write(
            electron.path().join("package.json"),
            package_with(
                r#""electron":"1""#,
                "",
                r#""dev":"electron . --dev","start":"electron .""#,
            ),
        )
        .unwrap();
        assert_eq!(
            detect(electron.path(), &[]).dev_command.as_deref(),
            Some("npm run dev")
        );

        let web = tempfile::tempdir().unwrap();
        std::fs::write(
            web.path().join("package.json"),
            package_with(
                r#""vite":"1""#,
                "",
                r#""dev":"vite","build":"vite build""#,
            ),
        )
        .unwrap();
        assert_eq!(
            detect(web.path(), &[]).dev_command.as_deref(),
            Some("npm run dev")
        );
        assert_eq!(
            detect(web.path(), &[]).dev_url.as_deref(),
            Some("http://localhost:5173")
        );

        let flutter = tempfile::tempdir().unwrap();
        std::fs::write(
            flutter.path().join("pubspec.yaml"),
            "name: demo\ndependencies:\n  flutter:\n    sdk: flutter\n",
        )
        .unwrap();
        std::fs::create_dir_all(flutter.path().join("android")).unwrap();
        assert_eq!(
            detect(flutter.path(), &[]).dev_command.as_deref(),
            Some("flutter run")
        );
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
    fn lists_every_compiled_build_and_its_archived_assets() {
        let dir = tempfile::tempdir().unwrap();
        for (version, built_at, asset) in [
            ("1.0.3", "2026-12-01T10:00:00Z", "app-1.0.3.exe"),
            ("1.0.4", "2026-12-06T10:00:00Z", "app-1.0.4.exe"),
        ] {
            let folder = dir.path().join("MlaGIT").join(version);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(asset), "installer").unwrap();
            fs::write(
                folder.join("manifest.json"),
                format!(
                    r#"{{"version":"{version}","builtAt":"{built_at}","artifacts":["{asset}"]}}"#
                ),
            )
            .unwrap();
        }

        let builds = compiled_builds(dir.path());
        assert_eq!(builds.len(), 2);
        assert_eq!(builds[0].version, "1.0.4");
        assert_eq!(builds[0].artifacts, vec!["app-1.0.4.exe".to_string()]);
        assert_eq!(builds[1].version, "1.0.3");

        let old = archived_release_assets(dir.path(), "v1.0.3");
        assert_eq!(old.len(), 1);
        assert_eq!(old[0].name, "app-1.0.3.exe");
        assert!(old[0].path.ends_with("MlaGIT/1.0.3/app-1.0.3.exe"));
        assert!(archived_release_assets(dir.path(), "9.9.9").is_empty());
    }

    #[test]
    fn reads_public_key_ids() {
        let raw = base64::engine::general_purpose::STANDARD.encode(
            "untrusted comment: minisign public key: A746B033CD82247D\nRWQ=\n",
        );
        assert_eq!(public_key_id(&raw).as_deref(), Some("A746B033CD82247D"));
        assert_eq!(
            public_key_id("untrusted comment: minisign public key: 704373B4C0D4BF53")
                .as_deref(),
            Some("704373B4C0D4BF53")
        );
        assert_eq!(public_key_id("hola"), None);
    }

    #[test]
    fn rejects_google_client_secrets_and_accepts_tauri_keys() {
        let key = format!("dW50cnVzdGVk{}", "A".repeat(120));
        assert!(validate_signing_key(&key).is_ok());
        assert!(validate_signing_key("untrusted comment: minisign encrypted secret key").is_ok());

        let google = r#"{"web":{"client_secret":"GOCSPX-x","project_id":"demo"}}"#;
        let error = validate_signing_key(google).unwrap_err();
        assert!(error.message.contains("client_secret"));
        assert!(validate_signing_key("hola").is_err());
    }

    #[test]
    fn finds_matching_signing_keys_in_home_and_project() {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let public = base64::engine::general_purpose::STANDARD.encode(
            "untrusted comment: minisign public key: A746B033CD82247D\nRWQ=\n",
        );

        std::fs::create_dir_all(project.path().join("src-tauri")).unwrap();
        std::fs::write(
            project.path().join("src-tauri/tauri.conf.json"),
            format!(r#"{{"plugins":{{"updater":{{"pubkey":"{public}"}}}}}}"#),
        )
        .unwrap();

        let directory = home.path().join(".tauri");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("fica.key"), "private").unwrap();
        std::fs::write(directory.join("fica.key.pub"), &public).unwrap();
        std::fs::write(project.path().join("other.key"), "private").unwrap();

        let candidates = signing_candidates_in(project.path(), Some(home.path()));
        let matching = candidates
            .iter()
            .find(|candidate| candidate.matches_project)
            .expect("matching key");
        assert!(matching.path.ends_with("fica.key"));
        assert_eq!(
            matching.public_key.as_deref(),
            Some("A746B033CD82247D")
        );
        assert!(
            candidates
                .iter()
                .any(|candidate| candidate.path.ends_with("other.key") && !candidate.matches_project)
        );
    }

    #[test]
    fn updates_the_pubkey_without_reformatting_the_config() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src-tauri")).unwrap();
        let config = dir.path().join("src-tauri/tauri.conf.json");
        std::fs::write(
            &config,
            "{\n  \"productName\": \"Demo\",\n  \"plugins\": {\n    \"updater\": {\n      \"pubkey\": \"OLD\",\n      \"endpoints\": [\"https://example.test/latest.json\"]\n    }\n  }\n}\n",
        )
        .unwrap();

        let path = write_public_key(dir.path(), "NEW").unwrap();
        let raw = std::fs::read_to_string(path).unwrap();
        assert!(raw.contains("\"pubkey\": \"NEW\""));
        assert!(raw.contains("\"productName\": \"Demo\""));
        assert!(raw.contains("https://example.test/latest.json"));

        std::fs::write(&config, "{\"productName\":\"Demo\"}").unwrap();
        assert!(write_public_key(dir.path(), "NEW").is_err());
    }

    #[test]
    fn bumps_the_project_version_in_every_manifest() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            "{\n  \"name\": \"demo\",\n  \"version\": \"1.0.3\"\n}\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("src-tauri")).unwrap();
        std::fs::write(
            dir.path().join("src-tauri/tauri.conf.json"),
            "{\n  \"productName\": \"Demo\",\n  \"version\": \"1.0.3\"\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("src-tauri/Cargo.toml"),
            "[package]\nname = \"tauri-app\"\nversion = \"1.0.3\"\nedition = \"2021\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("android/app")).unwrap();
        std::fs::write(
            dir.path().join("android/app/build.gradle"),
            "android {\n  defaultConfig {\n    versionCode 10003\n    versionName \"1.0.3\"\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("pubspec.yaml"),
            "name: demo\nversion: 1.0.3+10003\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("src/lib")).unwrap();
        std::fs::write(
            dir.path().join("src/lib/app-info.ts"),
            "export const APP_INFO = {\n  version: \"1.0.3\",\n  repo: \"mla/demo\",\n};\n",
        )
        .unwrap();

        let changed = set_project_version(dir.path(), "v1.0.4").unwrap();
        assert_eq!(changed.len(), 6);

        let package: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("package.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(package["version"], "1.0.4");
        assert_eq!(package["name"], "demo");

        let tauri: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("src-tauri/tauri.conf.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(tauri["version"], "1.0.4");

        let cargo = std::fs::read_to_string(dir.path().join("src-tauri/Cargo.toml")).unwrap();
        assert!(cargo.contains("version = \"1.0.4\""));
        assert!(cargo.contains("name = \"tauri-app\""));

        let gradle =
            std::fs::read_to_string(dir.path().join("android/app/build.gradle")).unwrap();
        assert!(gradle.contains("versionCode 10004"));
        assert!(gradle.contains("versionName \"1.0.4\""));

        let pubspec = std::fs::read_to_string(dir.path().join("pubspec.yaml")).unwrap();
        assert!(pubspec.contains("version: 1.0.4+10004"));

        let app_info = std::fs::read_to_string(dir.path().join("src/lib/app-info.ts")).unwrap();
        assert!(app_info.contains("version: \"1.0.4\""));
        assert!(app_info.contains("repo: \"mla/demo\""));

        assert!(set_project_version(dir.path(), "1.0.4/../x").is_err());
    }

    #[test]
    fn compares_update_versions() {
        assert!(version_is_newer("1.0.4", "1.0.3"));
        assert!(version_is_newer("v2.0.0", "1.9.9"));
        assert!(version_is_newer("1.1.0", "1.0.9"));
        assert!(!version_is_newer("1.0.4", "1.0.4"));
        assert!(!version_is_newer("1.0.3", "1.0.4"));
    }

    #[test]
    fn verifies_a_minisign_signature() {
        let public_key =
            "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        let signature = "untrusted comment: signature from minisign secret key
RWQf6LRCGA9i59SLOFxz6NxvASXDJeRtuZykwQepbDEGt87ig1BNpWaVWuNrm73YiIiJbq71Wi+dP9eKL8OC351vwIasSSbXxwA=
trusted comment: timestamp:1555779966\tfile:test
QtKMXWyYcwdpZAlPF7tE2ENJkRd1ujvKjlj1m9RtHTBnZPa5WKU5uWRs5GoP5M/VqE81QFuMKI5k/SfNQUaOAA==";

        let result = verify_update_signature(public_key, signature, b"test");
        assert!(result.is_ok(), "{result:?}");
        assert!(verify_update_signature(public_key, signature, b"other").is_err());
        assert!(signature_key_id(signature).is_some());
        assert_eq!(signature_key_id(signature).unwrap().len(), 16);
    }

    #[test]
    fn reads_updater_settings_from_tauri_conf() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src-tauri")).unwrap();
        std::fs::write(
            dir.path().join("src-tauri/tauri.conf.json"),
            r#"{"productName":"Demo","plugins":{"updater":{"pubkey":"PUB","endpoints":["https://example.test/latest.json"]}}}"#,
        )
        .unwrap();

        assert_eq!(tauri_product_name(dir.path()).as_deref(), Some("Demo"));
        assert_eq!(
            updater_endpoint(dir.path()).as_deref(),
            Some("https://example.test/latest.json")
        );
        assert_eq!(updater_public_key(dir.path()).as_deref(), Some("PUB"));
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
