use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::publish;

const KEEP_RECENT_BUILDS: usize = 2;
const MIN_LOGS_BYTES: u64 = 512 * 1024; // 512 KB
const MIN_NODE_MODULES_BYTES: u64 = 50 * 1024 * 1024; // 50 MB

const ROOT_INSTALLER_EXTENSIONS: [&str; 8] = [
    "exe",
    "msi",
    "sig",
    "apk",
    "aab",
    "dmg",
    "appimage",
    "blockmap",
];

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CleanupItem {
    pub id: String,
    /// `"cache" | "artifacts" | "builds" | "config" | "dependency"`
    pub kind: String,
    pub title: String,
    pub description: String,
    pub path: String,
    pub size_bytes: f64,
    pub file_count: u32,
    pub safe: bool,
    pub action_label: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CleanupReport {
    pub items: Vec<CleanupItem>,
    pub total_reclaimable_bytes: f64,
    pub safe_reclaimable_bytes: f64,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResult {
    pub cleaned: Vec<String>,
    pub freed_bytes: f64,
    pub errors: Vec<String>,
    pub report: CleanupReport,
}

struct CacheSpec {
    rel_path: &'static str,
    title: &'static str,
    description: &'static str,
    safe: bool,
    min_bytes: u64,
}

const CACHE_SPECS: &[CacheSpec] = &[
    CacheSpec {
        rel_path: "src-tauri/target",
        title: "Caché de compilación Rust (src-tauri/target)",
        description: "Artefactos intermedios de Cargo/Tauri. Se regeneran en el próximo build.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "target",
        title: "Caché de compilación Rust (target)",
        description: "Artefactos intermedios de Cargo. Se regeneran en el próximo build.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: ".next/cache",
        title: "Caché de Next.js (.next/cache)",
        description: "Caché incremental de compilación e imágenes de Next.js.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: ".next",
        title: "Salida de compilación Next.js (.next)",
        description: "Carpeta generada por Next.js en desarrollo y producción.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: ".nuxt",
        title: "Caché de Nuxt (.nuxt)",
        description: "Archivos temporales generados por Nuxt.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: ".astro",
        title: "Caché de Astro (.astro)",
        description: "Tipos y caché temporal de Astro.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: ".svelte-kit",
        title: "Caché de SvelteKit (.svelte-kit)",
        description: "Archivos generados por SvelteKit.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: ".turbo",
        title: "Caché de Turborepo (.turbo)",
        description: "Caché local de tareas de Turborepo.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: ".parcel-cache",
        title: "Caché de Parcel (.parcel-cache)",
        description: "Caché local del empaquetador Parcel.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: ".vite",
        title: "Caché de Vite (.vite)",
        description: "Dependencias preempaquetadas por Vite.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "node_modules/.cache",
        title: "Caché interna de Node (node_modules/.cache)",
        description: "Cachés de Vite, Webpack, Babel, ESLint o TypeScript.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "dist",
        title: "Carpeta de salida (dist)",
        description: "Bundle compilado del frontend. Se vuelve a generar al compilar.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "dist-electron",
        title: "Salida de Electron (dist-electron)",
        description: "Archivos compilados de Electron.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "release",
        title: "Instaladores de Electron (release)",
        description: "Salida de electron-builder (instaladores desempaquetados y ejecutables).",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "out",
        title: "Salida estática (out)",
        description: "Exportación compilada (Next.js / Electron).",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: ".vercel/output",
        title: "Salida de Vercel (.vercel/output)",
        description: "Build local generado por Vercel CLI.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "coverage",
        title: "Reportes de cobertura (coverage)",
        description: "Archivos generados por pruebas con cobertura.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "android/app/build",
        title: "Build de Android (android/app/build)",
        description: "Intermedios y APKs generados por Gradle.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "android/.gradle",
        title: "Caché de Gradle (android/.gradle)",
        description: "Caché local de tareas Gradle del proyecto Android.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "android/build",
        title: "Build raíz de Android (android/build)",
        description: "Artefactos intermedios de Gradle.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: ".dart_tool",
        title: "Caché de Dart/Flutter (.dart_tool)",
        description: "Caché local de herramientas de Flutter/Dart.",
        safe: true,
        min_bytes: 1,
    },
    CacheSpec {
        rel_path: "MlaGIT/logs",
        title: "Logs antiguos de MlaGIT (MlaGIT/logs)",
        description: "Registros de ejecuciones anteriores de desarrollo y compilación.",
        safe: true,
        min_bytes: MIN_LOGS_BYTES,
    },
    CacheSpec {
        rel_path: "node_modules",
        title: "Dependencias instaladas (node_modules)",
        description: "Requiere volver a instalar dependencias (npm/pnpm install) al abrir o compilar.",
        safe: false,
        min_bytes: MIN_NODE_MODULES_BYTES,
    },
];

/// Scans a project directory for reclaimable caches, loose root installers,
/// old archived builds, unoptimized Cargo profiles, missing `.gitignore` rules,
/// and known orphan/legacy NPM dependencies.
pub fn scan(project_path: &Path) -> AppResult<CleanupReport> {
    if !project_path.is_dir() {
        return Err(AppError::new(
            ErrorCode::Config,
            "La carpeta del proyecto no existe en el disco.",
        ));
    }

    let mut items: Vec<CleanupItem> = Vec::new();
    let has_next_root = project_path.join(".next").is_dir();

    // 1. Caches & build output directories
    for spec in CACHE_SPECS {
        // Avoid double-counting `.next/cache` when `.next` itself is already listed.
        if spec.rel_path == ".next/cache" && has_next_root {
            continue;
        }
        let dir = project_path.join(spec.rel_path);
        if !dir.is_dir() {
            continue;
        }
        let (size, count) = dir_stats(&dir);
        if size < spec.min_bytes || count == 0 {
            continue;
        }
        items.push(CleanupItem {
            id: format!("cache:{}", spec.rel_path),
            kind: "cache".to_string(),
            title: spec.title.to_string(),
            description: spec.description.to_string(),
            path: spec.rel_path.to_string(),
            size_bytes: size as f64,
            file_count: count,
            safe: spec.safe,
            action_label: "Borrar".to_string(),
        });
    }

    // 2. Loose installers / binaries in project root
    let root_installers = find_root_installers(project_path);
    if !root_installers.is_empty() {
        let mut total_size: u64 = 0;
        let mut names: Vec<String> = Vec::new();
        for file in &root_installers {
            if let Ok(meta) = fs::metadata(file) {
                total_size = total_size.saturating_add(meta.len());
            }
            if let Some(name) = file.file_name().and_then(|n| n.to_str()) {
                names.push(name.to_string());
            }
        }
        let preview = if names.len() <= 3 {
            names.join(", ")
        } else {
            format!("{} y {} más", names[..3].join(", "), names.len() - 3)
        };
        items.push(CleanupItem {
            id: "artifacts:root-installers".to_string(),
            kind: "artifacts".to_string(),
            title: "Instaladores sueltos en la raíz".to_string(),
            description: format!("Archivos binarios/instaladores antiguos en la raíz: {preview}."),
            path: preview,
            size_bytes: total_size as f64,
            file_count: root_installers.len() as u32,
            safe: true,
            action_label: "Borrar".to_string(),
        });
    }

    // 3. Old archived builds in MlaGIT/<version>/ (keep the 2 newest)
    let archived = publish::compiled_builds(project_path);
    if archived.len() > KEEP_RECENT_BUILDS {
        let old_builds = &archived[KEEP_RECENT_BUILDS..];
        let mut total_size: u64 = 0;
        let mut total_files: u32 = 0;
        let mut versions: Vec<String> = Vec::new();
        for build in old_builds {
            let (sz, cnt) = dir_stats(&build.directory);
            total_size = total_size.saturating_add(sz);
            total_files = total_files.saturating_add(cnt);
            versions.push(build.version.clone());
        }
        if total_files > 0 {
            items.push(CleanupItem {
                id: "builds:old-archived".to_string(),
                kind: "builds".to_string(),
                title: format!(
                    "Compilaciones guardadas antiguas ({})",
                    old_builds.len()
                ),
                description: format!(
                    "Elimina versiones archivadas anteriores a las {KEEP_RECENT_BUILDS} más recientes ({}).",
                    versions.join(", ")
                ),
                path: "MlaGIT/*".to_string(),
                size_bytes: total_size as f64,
                file_count: total_files,
                safe: true,
                action_label: "Borrar".to_string(),
            });
        }
    }

    // 4. Cargo.toml profile optimization (dev debug tables + release size/strip)
    if let Some((rel_manifest, missing_desc)) = detect_unoptimized_cargo_profiles(project_path) {
        items.push(CleanupItem {
            id: format!("config:cargo-profiles:{rel_manifest}"),
            kind: "config".to_string(),
            title: format!("Optimizar perfiles en {rel_manifest}"),
            description: missing_desc,
            path: rel_manifest,
            size_bytes: 0.0,
            file_count: 1,
            safe: true,
            action_label: "Optimizar".to_string(),
        });
    }

    // 5. Missing installer rules in .gitignore
    let missing_ignores = detect_missing_gitignore_rules(project_path, !root_installers.is_empty());
    if !missing_ignores.is_empty() {
        items.push(CleanupItem {
            id: "config:gitignore-installers".to_string(),
            kind: "config".to_string(),
            title: "Ignorar instaladores en .gitignore".to_string(),
            description: format!(
                "Añade {} a .gitignore para evitar subir ejecutables o APKs por error.",
                missing_ignores.join(", ")
            ),
            path: ".gitignore".to_string(),
            size_bytes: 0.0,
            file_count: 1,
            safe: true,
            action_label: "Añadir reglas".to_string(),
        });
    }

    // 6. Known orphan / legacy NPM dependencies (e.g. `"tauri": "^0.15.0"` alongside `@tauri-apps/*`)
    for (pkg, reason) in detect_orphan_npm_dependencies(project_path) {
        items.push(CleanupItem {
            id: format!("dep:orphan:{pkg}"),
            kind: "dependency".to_string(),
            title: format!("Dependencia huérfana: {pkg}"),
            description: reason,
            path: "package.json".to_string(),
            size_bytes: 0.0,
            file_count: 1,
            safe: true,
            action_label: "Desinstalar".to_string(),
        });
    }

    // Sort: largest reclaimable items first, then config/dependency optimizations
    items.sort_by(|a, b| {
        b.size_bytes
            .partial_cmp(&a.size_bytes)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.title.cmp(&b.title))
    });

    let total_reclaimable_bytes: f64 = items.iter().map(|i| i.size_bytes).sum();
    let safe_reclaimable_bytes: f64 = items
        .iter()
        .filter(|i| i.safe)
        .map(|i| i.size_bytes)
        .sum();

    Ok(CleanupReport {
        items,
        total_reclaimable_bytes,
        safe_reclaimable_bytes,
        scanned_at: chrono::Utc::now().to_rfc3339(),
    })
}

/// Executes cleanup/optimization for the requested `item_ids` and returns a fresh report.
pub fn run(project_path: &Path, item_ids: &[String]) -> AppResult<CleanupResult> {
    if !project_path.is_dir() {
        return Err(AppError::new(
            ErrorCode::Config,
            "La carpeta del proyecto no existe en el disco.",
        ));
    }

    let before = scan(project_path)?;
    let mut cleaned = Vec::new();
    let mut errors = Vec::new();
    let mut freed_bytes: f64 = 0.0;

    for id in item_ids {
        let Some(item) = before.items.iter().find(|entry| &entry.id == id) else {
            continue;
        };

        let outcome = if let Some(rel) = id.strip_prefix("cache:") {
            clean_cache_dir(project_path, rel)
        } else if id == "artifacts:root-installers" {
            clean_root_installers(project_path)
        } else if id == "builds:old-archived" {
            clean_old_archived_builds(project_path)
        } else if let Some(rel_manifest) = id.strip_prefix("config:cargo-profiles:") {
            apply_cargo_profile_optimizations(project_path, rel_manifest)
        } else if id == "config:gitignore-installers" {
            apply_gitignore_rules(project_path)
        } else if let Some(pkg) = id.strip_prefix("dep:orphan:") {
            uninstall_orphan_npm_dependency(project_path, pkg)
        } else {
            Err(format!("Acción desconocida: {id}"))
        };

        match outcome {
            Ok(()) => {
                cleaned.push(item.title.clone());
                freed_bytes += item.size_bytes;
            }
            Err(err) => {
                errors.push(format!("{}: {err}", item.title));
            }
        }
    }

    let report = scan(project_path)?;
    Ok(CleanupResult {
        cleaned,
        freed_bytes,
        errors,
        report,
    })
}

fn dir_stats(dir: &Path) -> (u64, u32) {
    let mut bytes: u64 = 0;
    let mut files: u32 = 0;
    let mut stack = vec![dir.to_path_buf()];

    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                bytes = bytes.saturating_add(meta.len());
                files = files.saturating_add(1);
            }
        }
    }
    (bytes, files)
}

fn find_root_installers(project_path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(project_path) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        if ext
            .as_deref()
            .is_some_and(|e| ROOT_INSTALLER_EXTENSIONS.contains(&e))
        {
            found.push(path);
        }
    }
    found.sort();
    found
}

fn detect_unoptimized_cargo_profiles(project_path: &Path) -> Option<(String, String)> {
    let rel = ["src-tauri/Cargo.toml", "Cargo.toml"]
        .into_iter()
        .find(|candidate| project_path.join(candidate).is_file())?;
    let raw = fs::read_to_string(project_path.join(rel)).ok()?;
    let value = toml::from_str::<toml::Value>(&raw).ok()?;

    let profile = value.get("profile").and_then(toml::Value::as_table);
    let dev_optimized = profile
        .and_then(|p| p.get("dev"))
        .and_then(toml::Value::as_table)
        .and_then(|dev| dev.get("debug"))
        .is_some();
    let release_table = profile
        .and_then(|p| p.get("release"))
        .and_then(toml::Value::as_table);
    let release_optimized = release_table.is_some_and(|rel_t| {
        rel_t.contains_key("lto") && rel_t.contains_key("strip")
    });

    if dev_optimized && release_optimized {
        return None;
    }

    let mut missing = Vec::new();
    if !dev_optimized {
        missing.push("[profile.dev] con debug = \"line-tables-only\" (evita que target/debug crezca a decenas de GB)");
    }
    if !release_optimized {
        missing.push("[profile.release] con opt-level = \"s\", lto = true, strip = true (binarios más livianos)");
    }
    Some((rel.to_string(), format!("Añade {}.", missing.join(" y "))))
}

fn detect_missing_gitignore_rules(project_path: &Path, has_root_installers: bool) -> Vec<&'static str> {
    let is_desktop = project_path.join("src-tauri/tauri.conf.json").is_file()
        || project_path
            .join("package.json")
            .is_file()
            && fs::read_to_string(project_path.join("package.json"))
                .map(|raw| raw.contains("electron"))
                .unwrap_or(false);
    let is_android = project_path.join("android").is_dir();

    if !has_root_installers && !is_desktop && !is_android {
        return Vec::new();
    }

    let gitignore_path = project_path.join(".gitignore");
    let existing = fs::read_to_string(&gitignore_path).unwrap_or_default();
    let lines: Vec<&str> = existing.lines().map(str::trim).collect();
    let has_rule = |rule: &str, alt: &str| lines.iter().any(|l| *l == rule || *l == alt);

    let mut needed = Vec::new();
    if is_desktop || has_root_installers {
        if !has_rule("/*.exe", "*.exe") {
            needed.push("/*.exe");
        }
        if !has_rule("/*.msi", "*.msi") {
            needed.push("/*.msi");
        }
    }
    if is_android {
        if !has_rule("/*.apk", "*.apk") {
            needed.push("/*.apk");
        }
    }
    needed
}

fn detect_orphan_npm_dependencies(project_path: &Path) -> Vec<(String, String)> {
    let Ok(raw) = fs::read_to_string(project_path.join("package.json")) else {
        return Vec::new();
    };
    let Ok(pkg) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let has_dep = |name: &str| {
        ["dependencies", "devDependencies"].iter().any(|group| {
            pkg.get(*group)
                .and_then(|v| v.as_object())
                .is_some_and(|map| map.contains_key(name))
        })
    };

    let mut orphans = Vec::new();
    if has_dep("tauri") && (has_dep("@tauri-apps/api") || has_dep("@tauri-apps/cli")) {
        orphans.push((
            "tauri".to_string(),
            "Paquete NPM obsoleto (v0.x) que convive con @tauri-apps/* y arrastra cientos de paquetes innecesarios en node_modules.".to_string(),
        ));
    }
    if has_dep("electron-prebuilt") && has_dep("electron") {
        orphans.push((
            "electron-prebuilt".to_string(),
            "Paquete heredado reemplazado por 'electron'.".to_string(),
        ));
    }
    orphans
}

fn clean_cache_dir(project_path: &Path, rel: &str) -> Result<(), String> {
    if !CACHE_SPECS.iter().any(|s| s.rel_path == rel) {
        return Err("Ruta de caché no permitida.".to_string());
    }
    let target = project_path.join(rel);
    if !target.exists() {
        return Ok(());
    }
    remove_dir_force(&target).map_err(|e| e.to_string())
}

fn clean_root_installers(project_path: &Path) -> Result<(), String> {
    for file in find_root_installers(project_path) {
        fs::remove_file(&file).map_err(|e| format!("no se pudo borrar {}: {e}", file.display()))?;
    }
    Ok(())
}

fn clean_old_archived_builds(project_path: &Path) -> Result<(), String> {
    let archived = publish::compiled_builds(project_path);
    if archived.len() <= KEEP_RECENT_BUILDS {
        return Ok(());
    }
    for build in &archived[KEEP_RECENT_BUILDS..] {
        remove_dir_force(&build.directory)
            .map_err(|e| format!("no se pudo borrar {}: {e}", build.version))?;
    }
    Ok(())
}

fn apply_cargo_profile_optimizations(project_path: &Path, rel_manifest: &str) -> Result<(), String> {
    if !matches!(rel_manifest, "src-tauri/Cargo.toml" | "Cargo.toml") {
        return Err("Manifiesto Cargo no permitido.".to_string());
    }
    let path = project_path.join(rel_manifest);
    let mut raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let value = toml::from_str::<toml::Value>(&raw).map_err(|e| e.to_string())?;
    let profile = value.get("profile").and_then(toml::Value::as_table);

    let has_dev_profile = profile.and_then(|p| p.get("dev")).is_some();
    let has_release_profile = profile.and_then(|p| p.get("release")).is_some();

    let mut additions = String::new();
    if !has_dev_profile {
        additions.push_str(
            "\n[profile.dev]\ndebug = \"line-tables-only\"\n",
        );
    }
    if !has_release_profile {
        additions.push_str(
            "\n[profile.release]\nopt-level = \"s\"\nlto = true\ncodegen-units = 1\npanic = \"abort\"\nstrip = true\n",
        );
    }

    if additions.is_empty() {
        return Err(
            "Cargo.toml ya define [profile.dev] y [profile.release]; revísalo manualmente para no sobrescribir tus ajustes.".to_string(),
        );
    }

    if !raw.ends_with('\n') {
        raw.push('\n');
    }
    raw.push_str(&additions);
    fs::write(&path, raw).map_err(|e| e.to_string())
}

fn apply_gitignore_rules(project_path: &Path) -> Result<(), String> {
    let has_installers = !find_root_installers(project_path).is_empty();
    let missing = detect_missing_gitignore_rules(project_path, has_installers);
    if missing.is_empty() {
        return Ok(());
    }
    let path = project_path.join(".gitignore");
    let mut content = fs::read_to_string(&path).unwrap_or_default();
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str("\n# Instaladores locales (MlaGIT)\n");
    for rule in missing {
        content.push_str(rule);
        content.push('\n');
    }
    fs::write(&path, content).map_err(|e| e.to_string())
}

fn uninstall_orphan_npm_dependency(project_path: &Path, pkg: &str) -> Result<(), String> {
    if !matches!(pkg, "tauri" | "electron-prebuilt") {
        return Err("Dependencia no permitida para desinstalación automática.".to_string());
    }
    let (program, args): (&str, Vec<&str>) = if project_path.join("pnpm-lock.yaml").is_file() {
        ("pnpm", vec!["remove", pkg])
    } else if project_path.join("yarn.lock").is_file() {
        ("yarn", vec!["remove", pkg])
    } else {
        ("npm", vec!["uninstall", pkg])
    };

    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(program).args(&args);
        c
    } else {
        let mut c = Command::new(program);
        c.args(&args);
        c
    };
    cmd.current_dir(project_path).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr.lines().next().unwrap_or("Error al desinstalar").to_string());
    }
    Ok(())
}

/// Removes a directory tree, clearing read-only flags on Windows if needed.
fn remove_dir_force(path: &Path) -> std::io::Result<()> {
    if fs::remove_dir_all(path).is_ok() {
        return Ok(());
    }
    // Retry after clearing read-only attributes on files inside.
    let mut stack = vec![path.to_path_buf()];
    while let Some(current) = stack.pop() {
        if let Ok(entries) = fs::read_dir(&current) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(meta) = entry.metadata() {
                    let mut perms = meta.permissions();
                    if perms.readonly() {
                        perms.set_readonly(false);
                        let _ = fs::set_permissions(&p, perms);
                    }
                    if meta.is_dir() && !meta.is_symlink() {
                        stack.push(p);
                    }
                }
            }
        }
    }
    fs::remove_dir_all(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn scans_and_cleans_caches_installers_profiles_gitignore_and_orphans() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();

        // 1. Cache: src-tauri/target
        fs::create_dir_all(root.join("src-tauri/target/debug")).unwrap();
        fs::write(root.join("src-tauri/target/debug/app.pdb"), vec![0u8; 4096]).unwrap();
        fs::write(
            root.join("src-tauri/Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"1.0.0\"\n[dependencies]\ntauri = \"2\"\n",
        )
        .unwrap();
        fs::write(root.join("src-tauri/tauri.conf.json"), "{}").unwrap();

        // 2. Loose installers in root
        fs::write(root.join("Demo-1.0.4.exe"), vec![1u8; 2048]).unwrap();
        fs::write(root.join("Demo-1.0.4.msi"), vec![2u8; 1024]).unwrap();

        // 3. Orphan dependency in package.json
        fs::write(
            root.join("package.json"),
            r#"{"dependencies":{"@tauri-apps/api":"^2.0.0","tauri":"^0.15.0"}}"#,
        )
        .unwrap();

        // 4. Archived builds (3 versions -> 1 old)
        for (ver, ts) in [
            ("1.0.1", "2026-12-01T10:00:00Z"),
            ("1.0.2", "2026-12-02T10:00:00Z"),
            ("1.0.3", "2026-12-03T10:00:00Z"),
        ] {
            let bdir = root.join("MlaGIT").join(ver);
            fs::create_dir_all(&bdir).unwrap();
            fs::write(
                bdir.join("manifest.json"),
                format!(r#"{{"version":"{ver}","builtAt":"{ts}","artifacts":["a.exe"]}}"#),
            )
            .unwrap();
            fs::write(bdir.join("a.exe"), vec![3u8; 512]).unwrap();
        }

        let report = scan(root).unwrap();
        let ids: Vec<&str> = report.items.iter().map(|i| i.id.as_str()).collect();
        assert!(ids.contains(&"cache:src-tauri/target"));
        assert!(ids.contains(&"artifacts:root-installers"));
        assert!(ids.contains(&"builds:old-archived"));
        assert!(ids.contains(&"config:cargo-profiles:src-tauri/Cargo.toml"));
        assert!(ids.contains(&"config:gitignore-installers"));
        assert!(ids.contains(&"dep:orphan:tauri"));
        assert!(report.safe_reclaimable_bytes >= 7000.0);

        // Execute all non-npm actions (cache, installers, old builds, cargo profiles, gitignore)
        let to_run: Vec<String> = report
            .items
            .iter()
            .filter(|i| !i.id.starts_with("dep:"))
            .map(|i| i.id.clone())
            .collect();
        let result = run(root, &to_run).unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert!(!root.join("src-tauri/target").exists());
        assert!(!root.join("Demo-1.0.4.exe").exists());
        assert!(!root.join("MlaGIT/1.0.1").exists());
        assert!(root.join("MlaGIT/1.0.2").exists());
        assert!(root.join("MlaGIT/1.0.3").exists());

        let cargo_toml = fs::read_to_string(root.join("src-tauri/Cargo.toml")).unwrap();
        assert!(cargo_toml.contains("[profile.dev]"));
        assert!(cargo_toml.contains("line-tables-only"));
        assert!(cargo_toml.contains("[profile.release]"));
        assert!(cargo_toml.contains("strip = true"));

        let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert!(gitignore.contains("/*.exe"));
        assert!(gitignore.contains("/*.msi"));
    }
}
