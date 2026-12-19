use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};

use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use tokio::io::AsyncReadExt;

use crate::domain::error::{AppError, AppResult, ErrorCode};

pub const PROGRESS_EVENT: &str = "dependencies://progress";

static UPDATES: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
const JS_GROUPS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

struct UpdateSlot(PathBuf);

impl UpdateSlot {
    fn acquire(root: &Path) -> AppResult<Self> {
        let path = root.to_owned();
        let mut pending = UPDATES.lock().map_err(|_| {
            AppError::new(
                ErrorCode::Internal,
                "No se pudo comprobar el estado de la actualización.",
            )
        })?;
        if !pending.insert(path.clone()) {
            return Err(AppError::new(
                ErrorCode::Config,
                "Este proyecto ya tiene una actualización de dependencias en curso.",
            ));
        }
        Ok(Self(path))
    }
}

impl Drop for UpdateSlot {
    fn drop(&mut self) {
        if let Ok(mut pending) = UPDATES.lock() {
            pending.remove(&self.0);
        }
    }
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DependencyReport {
    pub manager: Option<String>,
    pub entries: Vec<ProjectDependency>,
    pub checked: bool,
    pub check_error: Option<String>,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDependency {
    pub name: String,
    pub manifest: String,
    pub group: String,
    pub declared: String,
    pub current: Option<String>,
    pub compatible: Option<String>,
    pub latest: Option<String>,
    pub update_supported: bool,
}

#[derive(Debug, Clone, Serialize, Type, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DependencyProgressItem {
    pub name: String,
    pub version: String,
    pub status: String,
    pub percent: u8,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DependencyUpdateProgress {
    pub project_id: String,
    pub percent: u8,
    pub phase: String,
    pub total: u32,
    pub completed: u32,
    pub current_package: Option<String>,
    pub items: Vec<DependencyProgressItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Manager {
    Npm,
    Pnpm,
}

impl Manager {
    fn detect(name: &str) -> Option<Self> {
        match name {
            "npm" => Some(Self::Npm),
            "pnpm" => Some(Self::Pnpm),
            _ => None,
        }
    }

    fn program(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Outdated {
    current: Option<String>,
    wanted: Option<String>,
    latest: Option<String>,
    depended_by_location: Option<String>,
}

type OutdatedPackages = std::collections::BTreeMap<String, Outdated>;

#[derive(Deserialize)]
#[serde(untagged)]
enum OutdatedEntry {
    One(Outdated),
    Many(Vec<Outdated>),
}

impl OutdatedEntry {
    fn root(self) -> Option<Outdated> {
        let is_root = |entry: &Outdated| {
            entry
                .depended_by_location
                .as_deref()
                .is_none_or(str::is_empty)
        };
        match self {
            Self::One(entry) => is_root(&entry).then_some(entry),
            Self::Many(entries) => entries.into_iter().find(is_root),
        }
    }
}

pub async fn inspect(root: &Path, check_updates: bool) -> AppResult<DependencyReport> {
    let mut report = inventory(root)?;
    if !check_updates {
        return Ok(report);
    }
    let Some(manager) = report.manager.as_deref().and_then(Manager::detect) else {
        return Ok(report);
    };
    if !report
        .entries
        .iter()
        .any(|entry| entry.manifest == "package.json")
    {
        return Ok(report);
    }
    match get_updates(root, manager).await {
        Ok(latest) => {
            for entry in report
                .entries
                .iter_mut()
                .filter(|entry| entry.manifest == "package.json")
            {
                if let Some(found) = latest.get(&entry.name) {
                    entry.current = found.current.clone().or(entry.current.take());
                    entry.latest = newer(entry.current.as_deref(), found.latest.as_deref());
                    entry.compatible = newer(entry.current.as_deref(), found.wanted.as_deref());
                }
            }
            report.checked = true;
        }
        Err(error) => report.check_error = Some(error.message),
    }
    Ok(report)
}

fn inventory(root: &Path) -> AppResult<DependencyReport> {
    let package_path = root.join("package.json");
    let package = if package_path.is_file() {
        Some(serde_json::from_slice::<Value>(&fs::read(&package_path)?)?)
    } else {
        None
    };
    let manager = package.as_ref().map(|value| manager_name(root, value));
    let mut entries = Vec::new();
    if let Some(package) = package {
        let npm_lock = read_json(&root.join("npm-shrinkwrap.json"))
            .or_else(|| read_json(&root.join("package-lock.json")));
        let supports_update = manager.as_deref().and_then(Manager::detect).is_some();
        for group in JS_GROUPS {
            let Some(deps) = package.get(group).and_then(Value::as_object) else {
                continue;
            };
            for (name, spec) in deps {
                let Some(declared) = spec.as_str() else {
                    continue;
                };
                let version = valid_package_name(name)
                    .then(|| root.join("node_modules").join(name).join("package.json"))
                    .and_then(|path| read_json(&path))
                    .and_then(|data| {
                        data.get("version")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    })
                    .or_else(|| {
                        npm_lock.as_ref().and_then(|lock| {
                            lock["packages"][format!("node_modules/{name}")]["version"]
                                .as_str()
                                .or_else(|| lock["dependencies"][name]["version"].as_str())
                                .map(str::to_owned)
                        })
                    });
                entries.push(ProjectDependency {
                    name: name.clone(),
                    manifest: "package.json".into(),
                    group: group.into(),
                    declared: declared.into(),
                    current: version,
                    compatible: None,
                    latest: None,
                    update_supported: supports_update
                        && valid_package_name(name)
                        && group != "peerDependencies"
                        && (group == "optionalDependencies"
                            || package["optionalDependencies"].get(name).is_none())
                        && (group != "devDependencies"
                            || package["dependencies"].get(name).is_none())
                        && registry_spec(declared),
                });
            }
        }
    }
    for manifest in ["Cargo.toml", "src-tauri/Cargo.toml"] {
        let path = root.join(manifest);
        if path.is_file() {
            let lock = path.with_file_name("Cargo.lock");
            let locked = fs::read_to_string(&lock)
                .or_else(|_| fs::read_to_string(root.join("Cargo.lock")))
                .ok();
            append_cargo(
                &mut entries,
                manifest,
                &fs::read_to_string(path)?,
                locked.as_deref(),
            );
        }
    }
    entries.sort_by(|a, b| (&a.manifest, &a.name, &a.group).cmp(&(&b.manifest, &b.name, &b.group)));
    Ok(DependencyReport {
        manager,
        entries,
        checked: false,
        check_error: None,
    })
}

fn manager_name(root: &Path, package: &Value) -> String {
    if let Some(value) = package.get("packageManager").and_then(Value::as_str) {
        return value.split('@').next().unwrap_or_default().to_owned();
    }
    for (file, manager) in [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
    ] {
        if root.join(file).is_file() {
            return manager.into();
        }
    }
    "npm".into()
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn append_cargo(
    entries: &mut Vec<ProjectDependency>,
    manifest: &str,
    text: &str,
    lock: Option<&str>,
) {
    let Ok(value) = toml::from_str::<toml::Value>(text) else {
        return;
    };
    let lock = lock.and_then(|lock| toml::from_str::<toml::Value>(lock).ok());
    for group in ["dependencies", "dev-dependencies", "build-dependencies"] {
        let Some(deps) = value.get(group).and_then(toml::Value::as_table) else {
            continue;
        };
        for (name, spec) in deps {
            let declared = spec
                .as_str()
                .or_else(|| spec.get("version").and_then(toml::Value::as_str))
                .or_else(|| spec.get("path").and_then(toml::Value::as_str))
                .or_else(|| spec.get("git").and_then(toml::Value::as_str))
                .unwrap_or("workspace");
            let actual_name = spec
                .get("package")
                .and_then(toml::Value::as_str)
                .unwrap_or(name);
            let locked_version = lock
                .as_ref()
                .and_then(|lock| lock.get("package"))
                .and_then(toml::Value::as_array)
                .and_then(|packages| {
                    let mut matching = packages.iter().filter(|item| {
                        item.get("name").and_then(toml::Value::as_str) == Some(actual_name)
                    });
                    let first = matching.next()?.get("version")?.as_str()?;
                    matching
                        .all(|item| {
                            item.get("version").and_then(toml::Value::as_str) == Some(first)
                        })
                        .then(|| first.to_owned())
                });
            entries.push(ProjectDependency {
                name: name.clone(),
                manifest: manifest.into(),
                group: group.into(),
                declared: declared.into(),
                current: locked_version,
                compatible: None,
                latest: None,
                update_supported: false,
            });
        }
    }
}

fn valid_package_name(name: &str) -> bool {
    let valid = |part: &str| {
        !part.is_empty()
            && part.as_bytes()[0].is_ascii_alphanumeric()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    };
    if let Some(scoped) = name.strip_prefix('@') {
        scoped
            .split_once('/')
            .is_some_and(|(scope, package)| valid(scope) && valid(package))
    } else {
        valid(name)
    }
}

fn registry_spec(spec: &str) -> bool {
    spec == "latest"
        || (!spec.is_empty()
            && spec.bytes().all(|byte| {
                byte.is_ascii_alphanumeric()
                    || matches!(
                        byte,
                        b'.' | b'-' | b'+' | b'*' | b'^' | b'~' | b'<' | b'>' | b'=' | b'|' | b' '
                    )
            }))
}

fn newer(current: Option<&str>, candidate: Option<&str>) -> Option<String> {
    let version = Version::parse(candidate?.trim_start_matches('v')).ok()?;
    if let Some(current) = current {
        let current = Version::parse(current.trim_start_matches('v')).ok()?;
        if !version.cmp_precedence(&current).is_gt() {
            return None;
        }
    }
    Some(version.to_string())
}

async fn get_updates(root: &Path, manager: Manager) -> AppResult<OutdatedPackages> {
    let args: &[&str] = match manager {
        Manager::Npm => &[
            "outdated",
            "--json",
            "--long",
            "--depth=0",
            "--include=dev",
            "--include=optional",
        ],
        Manager::Pnpm => &["--no-recursive", "outdated", "--format=json"],
    };
    outdated(root, manager, args).await
}

async fn outdated(root: &Path, manager: Manager, args: &[&str]) -> AppResult<OutdatedPackages> {
    let output = run(root, manager, args, Duration::from_secs(90)).await?;
    if output.status.success() && output.stdout.iter().all(u8::is_ascii_whitespace) {
        return Ok(OutdatedPackages::new());
    }
    if let Ok(data) =
        serde_json::from_slice::<std::collections::BTreeMap<String, OutdatedEntry>>(&output.stdout)
    {
        let failed = data.contains_key("error");
        if output.status.success()
            || (output.status.code() == Some(1) && !data.is_empty() && !failed)
        {
            return Ok(data
                .into_iter()
                .filter_map(|(name, entry)| entry.root().map(|value| (name, value)))
                .collect());
        }
    }
    Err(command_error(
        manager,
        "no pudo consultar las versiones",
        &output,
    ))
}

#[derive(Default)]
struct PackageProgressParser {
    fetches: u32,
    phase: &'static str,
    percent: u8,
    detail: String,
}

impl PackageProgressParser {
    fn new() -> Self {
        Self {
            fetches: 0,
            phase: "downloading",
            percent: 8,
            detail: "Resolviendo…".to_string(),
        }
    }

    fn feed(&mut self, line: &str) -> bool {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return false;
        }
        let prev = (self.phase, self.percent, self.detail.clone());

        if let Some((resolved, reused, downloaded, added)) = parse_pnpm_progress(trimmed) {
            let total = resolved.max(1);
            let dl = (reused + downloaded).min(total);
            let inst = added.min(total);
            let dl_pct = (dl as f64 / total as f64) * 48.0;
            let inst_pct = (inst as f64 / total as f64) * 38.0;
            let next_pct = (10.0 + dl_pct + inst_pct).round().clamp(10.0, 95.0) as u8;
            self.percent = self.percent.max(next_pct);
            if added > 0 {
                self.phase = "installing";
                self.detail = format!("Descargado {dl}/{total} · Instalado {inst}/{total}");
            } else {
                self.phase = "downloading";
                self.detail = format!("Descargado {dl}/{total}");
            }
        } else {
            let lower = trimmed.to_ascii_lowercase();
            if lower.contains("http fetch") {
                self.fetches = self.fetches.saturating_add(1);
                if self.phase != "installing" {
                    self.phase = "downloading";
                }
                let next_pct = (12 + (self.fetches * 6).min(52)).min(64) as u8;
                self.percent = self.percent.max(next_pct);
                if self.phase == "downloading" {
                    self.detail = if self.fetches == 1 {
                        "Descargando 1 recurso…".to_string()
                    } else {
                        format!("Descargando ({} recursos)…", self.fetches)
                    };
                }
            } else if lower.contains("reify:unpack")
                || lower.contains("reifynode")
                || lower.contains("extract:")
            {
                self.phase = "installing";
                self.percent = self.percent.max(72);
                self.detail = "Instalando paquetes…".to_string();
            } else if lower.contains("reify:build")
                || lower.contains("builddeps")
                || lower.contains("reify:audit")
            {
                self.phase = "installing";
                self.percent = self.percent.max(85);
                self.detail = "Configurando e instalando…".to_string();
            } else if lower.contains("reify:save")
                || lower.starts_with("added ")
                || lower.starts_with("changed ")
                || lower.starts_with("up to date")
            {
                self.phase = "installing";
                self.percent = self.percent.max(94);
                self.detail = "Guardando cambios…".to_string();
            }
        }

        prev.0 != self.phase || prev.1 != self.percent || prev.2 != self.detail
    }
}

fn parse_pnpm_progress(line: &str) -> Option<(u32, u32, u32, u32)> {
    if !line.contains("resolved ") || !line.contains("downloaded ") {
        return None;
    }
    let find_num = |key: &str| -> Option<u32> {
        let rest = line.split(key).nth(1)?;
        let digits: String = rest
            .chars()
            .take_while(|ch| ch.is_ascii_digit())
            .collect();
        digits.parse::<u32>().ok()
    };
    Some((
        find_num("resolved ")?,
        find_num("reused ").unwrap_or(0),
        find_num("downloaded ")?,
        find_num("added ").unwrap_or(0),
    ))
}

struct ProgressState {
    project_id: String,
    items: Vec<DependencyProgressItem>,
    phase: String,
    current_index: Option<usize>,
}

impl ProgressState {
    fn snapshot(&self, override_percent: Option<u8>) -> DependencyUpdateProgress {
        let total = self.items.len() as u32;
        let completed = self
            .items
            .iter()
            .filter(|item| item.status == "done")
            .count() as u32;
        let current_package = self
            .current_index
            .and_then(|idx| self.items.get(idx))
            .map(|item| item.name.clone());
        let percent = override_percent.unwrap_or_else(|| {
            if self.items.is_empty() {
                return 0;
            }
            let sum: u32 = self.items.iter().map(|item| u32::from(item.percent)).sum();
            let weighted = (sum as f64 / (self.items.len() as f64 * 100.0)) * 92.0;
            (4.0 + weighted).round().clamp(0.0, 96.0) as u8
        });
        DependencyUpdateProgress {
            project_id: self.project_id.clone(),
            percent,
            phase: self.phase.clone(),
            total,
            completed,
            current_package,
            items: self.items.clone(),
        }
    }
}

pub async fn update<F>(
    root: &Path,
    project_id: &str,
    name: &str,
    target: &str,
    change_range: bool,
    on_progress: F,
) -> AppResult<DependencyReport>
where
    F: Fn(DependencyUpdateProgress) + Send + Sync + 'static,
{
    if !valid_package_name(name) || Version::parse(target).is_err() {
        return Err(AppError::new(
            ErrorCode::Config,
            "El paquete o la versión solicitada no son válidos.",
        ));
    }
    let _slot = UpdateSlot::acquire(root)?;
    let reporter = Arc::new(on_progress);
    let state = Arc::new(Mutex::new(ProgressState {
        project_id: project_id.to_string(),
        items: vec![DependencyProgressItem {
            name: name.to_string(),
            version: target.to_string(),
            status: "pending".to_string(),
            percent: 0,
            detail: Some("Comprobando versiones…".to_string()),
        }],
        phase: "checking".to_string(),
        current_index: Some(0),
    }));
    if let Ok(guard) = state.lock() {
        reporter(guard.snapshot(Some(2)));
    }

    let report = inspect(root, true).await?;
    let manager = report
        .manager
        .as_deref()
        .and_then(Manager::detect)
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Config,
                "Este gestor solo admite inventario en MlaGIT.",
            )
        })?;
    if let Some(error) = report.check_error {
        return Err(AppError::new(ErrorCode::Network, error));
    }
    let dependency = report
        .entries
        .iter()
        .find(|item| {
            item.manifest == "package.json"
                && item.name == name
                && item.update_supported
                && (if change_range {
                    item.latest.as_deref()
                } else {
                    item.compatible.as_deref()
                }) == Some(target)
        })
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Config,
                "La actualización seleccionada ya no está disponible. Vuelve a buscar versiones.",
            )
        })?;

    run_package_update(
        root,
        manager,
        dependency,
        target,
        change_range,
        0,
        Arc::clone(&state),
        Arc::clone(&reporter),
    )
    .await?;

    let updated_names = [name];
    sync_tauri_rust_crates(root, &updated_names, &state, &reporter).await?;

    if let Ok(mut guard) = state.lock() {
        guard.phase = "verifying".to_string();
        guard.current_index = None;
        reporter(guard.snapshot(Some(97)));
    }
    let final_report = inspect(root, true).await?;
    if let Ok(mut guard) = state.lock() {
        guard.phase = "done".to_string();
        reporter(guard.snapshot(Some(100)));
    }
    Ok(final_report)
}

/// Updates every outdated package to its latest in-range version, keeping the
/// declared ranges in package.json untouched.
pub async fn update_all<F>(
    root: &Path,
    project_id: &str,
    on_progress: F,
) -> AppResult<DependencyReport>
where
    F: Fn(DependencyUpdateProgress) + Send + Sync + 'static,
{
    let _slot = UpdateSlot::acquire(root)?;
    let reporter = Arc::new(on_progress);
    reporter(DependencyUpdateProgress {
        project_id: project_id.to_string(),
        percent: 2,
        phase: "checking".to_string(),
        total: 0,
        completed: 0,
        current_package: None,
        items: Vec::new(),
    });

    let report = inspect(root, true).await?;
    let manager = report
        .manager
        .as_deref()
        .and_then(Manager::detect)
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Config,
                "Este gestor solo admite inventario en MlaGIT.",
            )
        })?;
    if let Some(error) = report.check_error {
        return Err(AppError::new(ErrorCode::Network, error));
    }

    let targets: Vec<&ProjectDependency> = report
        .entries
        .iter()
        .filter(|item| {
            item.manifest == "package.json" && item.update_supported && item.compatible.is_some()
        })
        .collect();

    if targets.is_empty() {
        return Ok(report);
    }

    let state = Arc::new(Mutex::new(ProgressState {
        project_id: project_id.to_string(),
        items: targets
            .iter()
            .map(|entry| DependencyProgressItem {
                name: entry.name.clone(),
                version: entry.compatible.clone().unwrap_or_default(),
                status: "pending".to_string(),
                percent: 0,
                detail: Some("En espera".to_string()),
            })
            .collect(),
        phase: "downloading".to_string(),
        current_index: Some(0),
    }));
    if let Ok(guard) = state.lock() {
        reporter(guard.snapshot(Some(4)));
    }

    for (index, entry) in targets.iter().enumerate() {
        let target = entry.compatible.clone().unwrap_or_default();
        run_package_update(
            root,
            manager,
            entry,
            &target,
            false,
            index,
            Arc::clone(&state),
            Arc::clone(&reporter),
        )
        .await?;
    }

    let updated_names: Vec<&str> = targets.iter().map(|entry| entry.name.as_str()).collect();
    sync_tauri_rust_crates(root, &updated_names, &state, &reporter).await?;

    if let Ok(mut guard) = state.lock() {
        guard.phase = "verifying".to_string();
        guard.current_index = None;
        reporter(guard.snapshot(Some(97)));
    }
    let final_report = inspect(root, true).await?;
    if let Ok(mut guard) = state.lock() {
        guard.phase = "done".to_string();
        reporter(guard.snapshot(Some(100)));
    }
    Ok(final_report)
}

#[allow(clippy::too_many_arguments)]
async fn run_package_update<F>(
    root: &Path,
    manager: Manager,
    entry: &ProjectDependency,
    target: &str,
    change_range: bool,
    index: usize,
    state: Arc<Mutex<ProgressState>>,
    reporter: Arc<F>,
) -> AppResult<()>
where
    F: Fn(DependencyUpdateProgress) + Send + Sync + 'static,
{
    let package = format!("{}@{target}", entry.name);
    let args = update_args(manager, entry, &package, change_range);
    let parser = Arc::new(Mutex::new(PackageProgressParser::new()));

    if let Ok(mut guard) = state.lock() {
        guard.current_index = Some(index);
        guard.phase = "downloading".to_string();
        if let Some(item) = guard.items.get_mut(index) {
            item.status = "downloading".to_string();
            item.percent = 8;
            item.detail = Some("Resolviendo…".to_string());
        }
        reporter(guard.snapshot(None));
    }

    let state_for_lines = Arc::clone(&state);
    let reporter_for_lines = Arc::clone(&reporter);
    let parser_for_lines = Arc::clone(&parser);

    let output = run_streaming(root, manager, &args, Duration::from_secs(600), move |line| {
        let update_info = {
            let Ok(mut p) = parser_for_lines.lock() else {
                return;
            };
            if !p.feed(line) {
                return;
            }
            (p.phase, p.percent, p.detail.clone())
        };
        if let Ok(mut guard) = state_for_lines.lock() {
            guard.phase = update_info.0.to_string();
            if let Some(item) = guard.items.get_mut(index) {
                item.status = update_info.0.to_string();
                item.percent = update_info.1;
                item.detail = Some(update_info.2);
            }
            reporter_for_lines(guard.snapshot(None));
        }
    })
    .await;

    let output = match output {
        Ok(out) => out,
        Err(error) => {
            if let Ok(mut guard) = state.lock() {
                if let Some(item) = guard.items.get_mut(index) {
                    item.status = "error".to_string();
                    item.detail = Some("Error".to_string());
                }
                reporter(guard.snapshot(None));
            }
            return Err(error);
        }
    };

    if !output.status.success() {
        if let Ok(mut guard) = state.lock() {
            if let Some(item) = guard.items.get_mut(index) {
                item.status = "error".to_string();
                item.detail = Some("Error al instalar".to_string());
            }
            reporter(guard.snapshot(None));
        }
        return Err(command_error(
            manager,
            &format!("no pudo actualizar {}", entry.name),
            &output,
        ));
    }

    if let Ok(mut guard) = state.lock() {
        if let Some(item) = guard.items.get_mut(index) {
            item.status = "done".to_string();
            item.percent = 100;
            item.detail = Some("Instalado".to_string());
        }
        reporter(guard.snapshot(None));
    }
    Ok(())
}

fn update_args<'a>(
    manager: Manager,
    entry: &'a ProjectDependency,
    package: &'a str,
    change_range: bool,
) -> Vec<&'a str> {
    match (manager, change_range) {
        (Manager::Npm, false) => vec![
            "update",
            "--workspaces=false",
            "--engine-strict",
            "--loglevel=verbose",
            "--",
            &entry.name,
        ],
        (Manager::Pnpm, false) => vec![
            "--no-recursive",
            "update",
            "--config.engine-strict=true",
            "--reporter=append-only",
            "--",
            &entry.name,
        ],
        (Manager::Npm, true) => vec![
            "install",
            "--workspaces=false",
            "--engine-strict",
            "--loglevel=verbose",
            "--save-exact",
            save_group(entry),
            "--",
            package,
        ],
        (Manager::Pnpm, true) => vec![
            "--no-recursive",
            "add",
            "--config.engine-strict=true",
            "--reporter=append-only",
            "--save-exact",
            save_group(entry),
            "--",
            package,
        ],
    }
}

/// Maps an updated `@tauri-apps/*` NPM package to its matching Rust crate(s)
/// so `Cargo.lock` stays aligned with the JS side after an NPM update.
pub fn tauri_rust_crates_for_npm(npm_package: &str) -> Vec<String> {
    match npm_package {
        "@tauri-apps/api" | "@tauri-apps/cli" => {
            vec!["tauri".to_string(), "tauri-build".to_string()]
        }
        other => {
            if let Some(plugin) = other.strip_prefix("@tauri-apps/plugin-") {
                if !plugin.is_empty()
                    && plugin
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                {
                    return vec![format!("tauri-plugin-{plugin}")];
                }
            }
            Vec::new()
        }
    }
}

fn find_tauri_cargo_manifest(root: &Path) -> Option<PathBuf> {
    ["src-tauri/Cargo.toml", "Cargo.toml"]
        .into_iter()
        .map(|rel| root.join(rel))
        .find(|path| path.is_file())
}

fn declared_cargo_crates(manifest_path: &Path) -> HashSet<String> {
    let Ok(raw) = fs::read_to_string(manifest_path) else {
        return HashSet::new();
    };
    let Ok(value) = toml::from_str::<toml::Value>(&raw) else {
        return HashSet::new();
    };
    let mut names = HashSet::new();
    for group in ["dependencies", "dev-dependencies", "build-dependencies"] {
        let Some(table) = value.get(group).and_then(toml::Value::as_table) else {
            continue;
        };
        for (key, spec) in table {
            let actual = spec
                .get("package")
                .and_then(toml::Value::as_str)
                .unwrap_or(key);
            names.insert(actual.to_string());
        }
    }
    names
}

/// Returns the Rust crates declared in the Tauri `Cargo.toml` that correspond
/// to `updated_npm_packages`.
pub fn tauri_crates_to_sync(root: &Path, updated_npm_packages: &[&str]) -> Option<(PathBuf, Vec<String>)> {
    let manifest = find_tauri_cargo_manifest(root)?;
    let declared = declared_cargo_crates(&manifest);
    let mut crates: Vec<String> = Vec::new();
    for pkg in updated_npm_packages {
        for candidate in tauri_rust_crates_for_npm(pkg) {
            if declared.contains(&candidate) && !crates.contains(&candidate) {
                crates.push(candidate);
            }
        }
    }
    (!crates.is_empty()).then_some((manifest, crates))
}

/// Detects Tauri Rust crates whose locked `major.minor` in `Cargo.lock` lags
/// behind the installed `@tauri-apps/*` package in `node_modules`.
pub fn mismatched_tauri_crates(root: &Path) -> Option<(PathBuf, Vec<String>)> {
    let manifest = find_tauri_cargo_manifest(root)?;
    let lock_path = manifest.with_file_name("Cargo.lock");
    let lock_raw = fs::read_to_string(&lock_path)
        .or_else(|_| fs::read_to_string(root.join("Cargo.lock")))
        .ok()?;
    let lock = toml::from_str::<toml::Value>(&lock_raw).ok()?;
    let lock_packages = lock.get("package").and_then(toml::Value::as_array)?;

    let pkg_json = read_json(&root.join("package.json"))?;
    let declared = declared_cargo_crates(&manifest);
    let mut mismatched = Vec::new();

    for group in JS_GROUPS {
        let Some(deps) = pkg_json.get(group).and_then(Value::as_object) else {
            continue;
        };
        for name in deps.keys() {
            let candidates = tauri_rust_crates_for_npm(name);
            if candidates.is_empty() {
                continue;
            }
            let installed_ver = root
                .join("node_modules")
                .join(name)
                .join("package.json")
                .pipe_opt(|p| read_json(&p))
                .and_then(|v| v.get("version").and_then(Value::as_str).map(str::to_owned))
                .and_then(|v| Version::parse(v.trim_start_matches('v')).ok());
            let Some(npm_ver) = installed_ver else {
                continue;
            };

            for crate_name in candidates {
                if !declared.contains(&crate_name) || mismatched.contains(&crate_name) {
                    continue;
                }
                let locked_ver = lock_packages
                    .iter()
                    .find(|item| {
                        item.get("name").and_then(toml::Value::as_str) == Some(crate_name.as_str())
                    })
                    .and_then(|item| item.get("version").and_then(toml::Value::as_str))
                    .and_then(|v| Version::parse(v).ok());
                if let Some(rust_ver) = locked_ver {
                    if npm_ver.major == rust_ver.major && npm_ver.minor > rust_ver.minor {
                        mismatched.push(crate_name);
                    }
                }
            }
        }
    }

    (!mismatched.is_empty()).then_some((manifest, mismatched))
}

trait PipeOpt: Sized {
    fn pipe_opt<T>(self, f: impl FnOnce(Self) -> Option<T>) -> Option<T> {
        f(self)
    }
}
impl<T> PipeOpt for T {}

async fn sync_tauri_rust_crates<F>(
    root: &Path,
    updated_npm_packages: &[&str],
    state: &Arc<Mutex<ProgressState>>,
    reporter: &Arc<F>,
) -> AppResult<()>
where
    F: Fn(DependencyUpdateProgress) + Send + Sync + 'static,
{
    let Some((manifest, crates)) = tauri_crates_to_sync(root, updated_npm_packages) else {
        return Ok(());
    };

    if let Ok(mut guard) = state.lock() {
        guard.phase = "installing".to_string();
        guard.current_index = None;
        reporter(guard.snapshot(Some(94)));
    }

    let manifest_str = manifest.to_string_lossy().into_owned();
    let mut args = vec!["update".to_string(), "--manifest-path".to_string(), manifest_str];
    for crate_name in &crates {
        args.push("-p".to_string());
        args.push(crate_name.clone());
    }

    let mut cmd = tokio::process::Command::new("cargo");
    cmd.current_dir(root)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);

    let output = tokio::time::timeout(Duration::from_secs(180), cmd.output())
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::Network,
                "cargo update: se agotó la espera al sincronizar los crates de Tauri.",
            )
        })?
        .map_err(|error| {
            AppError::new(
                ErrorCode::Io,
                "No se pudo ejecutar cargo update para sincronizar los crates de Tauri.",
            )
            .with_details(error.to_string())
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::new(
            ErrorCode::Config,
            format!(
                "No se pudieron sincronizar los crates de Tauri en Cargo.lock ({}).",
                crates.join(", ")
            ),
        )
        .with_details(stderr.chars().take(4_000).collect::<String>()));
    }

    Ok(())
}

fn save_group(entry: &ProjectDependency) -> &'static str {
    match entry.group.as_str() {
        "devDependencies" => "--save-dev",
        "optionalDependencies" => "--save-optional",
        _ => "--save-prod",
    }
}

async fn run(
    root: &Path,
    manager: Manager,
    args: &[&str],
    timeout: Duration,
) -> AppResult<std::process::Output> {
    run_streaming(root, manager, args, timeout, |_| {}).await
}

async fn run_streaming<F>(
    root: &Path,
    manager: Manager,
    args: &[&str],
    timeout: Duration,
    on_line: F,
) -> AppResult<std::process::Output>
where
    F: Fn(&str) + Send + Sync + 'static,
{
    let program = manager.program();
    #[cfg(windows)]
    let program = executable_windows(program);
    let mut process = tokio::process::Command::new(&program);
    process
        .current_dir(root)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .env("NO_COLOR", "1")
        .env("npm_config_global", "false")
        .env("npm_config_color", "false");
    #[cfg(windows)]
    process.creation_flags(0x08000000);
    let execution_error = |error: std::io::Error| {
        AppError::new(ErrorCode::Io, format!("No se pudo ejecutar {program}."))
            .with_details(error.to_string())
    };
    let mut child = process.spawn().map_err(execution_error)?;
    #[cfg(windows)]
    let _job = child
        .raw_handle()
        .and_then(super::runner::win_job::JobHandle::attach_process);

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let callback = Arc::new(on_line);

    let read_stream = |mut pipe: Option<Box<dyn tokio::io::AsyncRead + Unpin + Send>>,
                       cb: Arc<F>| async move {
        let mut collected = Vec::new();
        let Some(reader) = pipe.as_mut() else {
            return Ok::<Vec<u8>, std::io::Error>(collected);
        };
        let mut buf = [0u8; 4096];
        let mut pending = Vec::new();
        loop {
            let n = reader.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            collected.extend_from_slice(&buf[..n]);
            for &byte in &buf[..n] {
                if byte == b'\n' || byte == b'\r' {
                    if !pending.is_empty() {
                        let line = String::from_utf8_lossy(&pending);
                        cb(&line);
                        pending.clear();
                    }
                } else {
                    pending.push(byte);
                }
            }
        }
        if !pending.is_empty() {
            let line = String::from_utf8_lossy(&pending);
            cb(&line);
        }
        Ok(collected)
    };

    let stdout_fut = read_stream(
        stdout_pipe.map(|p| Box::new(p) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
        Arc::clone(&callback),
    );
    let stderr_fut = read_stream(
        stderr_pipe.map(|p| Box::new(p) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
        Arc::clone(&callback),
    );

    let wait_all = async {
        let (stdout, stderr, status) = tokio::try_join!(stdout_fut, stderr_fut, child.wait())?;
        Ok::<std::process::Output, std::io::Error>(std::process::Output {
            status,
            stdout,
            stderr,
        })
    };

    tokio::time::timeout(timeout, wait_all)
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::Network,
                format!("{program}: se agotó la espera."),
            )
        })?
        .map_err(execution_error)
}

#[cfg(windows)]
fn executable_windows(program: &str) -> String {
    let exe = format!("{program}.exe");
    let cmd = format!("{program}.cmd");
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path).filter(|dir| dir.is_absolute()) {
            if dir.join(&exe).is_file() {
                return exe;
            }
            if dir.join(&cmd).is_file() {
                return cmd;
            }
        }
    }
    cmd
}

fn command_error(manager: Manager, context: &str, output: &std::process::Output) -> AppError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let details = if stderr.trim().is_empty() {
        &stdout
    } else {
        &stderr
    };
    let summary = details
        .lines()
        .find(|line| {
            let lower = line.to_ascii_lowercase();
            lower.contains("npm error") || lower.contains("err!") || lower.contains("err_pnpm")
        })
        .or_else(|| details.lines().find(|line| !line.trim().is_empty()))
        .unwrap_or_default()
        .chars()
        .take(240)
        .collect::<String>();
    AppError::new(
        ErrorCode::Config,
        format!(
            "{} {context}. {}",
            manager.program(),
            crate::domain::error::redact(&summary)
        ),
    )
    .with_details(details.chars().take(4_000).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventories_node_and_tauri_dependencies_with_locked_versions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(
            root.join("package.json"),
            r#"{
            "packageManager":"npm@12.2.0",
            "devDependencies":{"vite":"^6.0.0","local-tool":"file:vendor/tool"},
            "peerDependencies":{"react":"^19"}
        }"#,
        )
        .unwrap();
        fs::write(
            root.join("package-lock.json"),
            r#"{"packages":{"node_modules/vite":{"version":"6.0.1"}}}"#,
        )
        .unwrap();
        fs::create_dir(root.join("src-tauri")).unwrap();
        fs::write(
            root.join("src-tauri/Cargo.toml"),
            "[dependencies]\ntauri = \"2\"\n",
        )
        .unwrap();
        fs::write(
            root.join("src-tauri/Cargo.lock"),
            "[[package]]\nname = \"tauri\"\nversion = \"2.9.0\"\n",
        )
        .unwrap();

        let report = inventory(root).unwrap();
        assert_eq!(report.manager.as_deref(), Some("npm"));
        let vite = report
            .entries
            .iter()
            .find(|item| item.name == "vite")
            .unwrap();
        assert_eq!(vite.current.as_deref(), Some("6.0.1"));
        assert!(vite.update_supported);
        let tauri = report
            .entries
            .iter()
            .find(|item| item.name == "tauri")
            .unwrap();
        assert_eq!(tauri.current.as_deref(), Some("2.9.0"));
        assert!(
            report
                .entries
                .iter()
                .filter(|item| item.name != "vite")
                .all(|item| !item.update_supported)
        );
        assert_eq!(newer(Some("6.0.1"), Some("6.0.0")), None);
        assert_eq!(newer(Some("v6.0.1"), Some("6.0.0")), None);
        assert!(!valid_package_name("vite && echo unexpected"));
    }

    #[tokio::test]
    async fn npm_report_distinguishes_the_current_range_from_latest() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/mlagit-deps-test-vite"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "name": "mlagit-deps-test-vite",
                "dist-tags": {"latest": "7.0.0"},
                "versions": {
                    "6.0.0": {"name":"mlagit-deps-test-vite","version":"6.0.0"},
                    "6.1.0": {"name":"mlagit-deps-test-vite","version":"6.1.0"},
                    "7.0.0": {"name":"mlagit-deps-test-vite","version":"7.0.0"}
                }
            })))
            .mount(&server)
            .await;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(
            root.join(".npmrc"),
            format!(
                "registry={}\nfetch-retries=0\ncache=.npm-cache\n",
                server.uri()
            ),
        )
        .unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"name":"sample","devDependencies":{"mlagit-deps-test-vite":"^6.0.0"}}"#,
        )
        .unwrap();
        let installed = root.join("node_modules/mlagit-deps-test-vite");
        fs::create_dir_all(&installed).unwrap();
        fs::write(
            installed.join("package.json"),
            r#"{"name":"mlagit-deps-test-vite","version":"6.0.0"}"#,
        )
        .unwrap();

        let report = inspect(root, true).await.unwrap();
        assert!(report.checked, "{:?}", report.check_error);
        let dependency = &report.entries[0];
        assert_eq!(dependency.current.as_deref(), Some("6.0.0"));
        assert_eq!(dependency.compatible.as_deref(), Some("6.1.0"));
        assert_eq!(dependency.latest.as_deref(), Some("7.0.0"));
        assert!(
            update_args(
                Manager::Npm,
                dependency,
                "mlagit-deps-test-vite@7.0.0",
                true
            )
            .contains(&"--save-dev")
        );
        assert!(!update_args(Manager::Npm, dependency, "", false).contains(&"--save-exact"));
    }

    #[test]
    fn parses_npm_and_pnpm_download_and_install_progress() {
        let mut npm = PackageProgressParser::new();
        assert!(npm.feed("npm http fetch GET 200 https://registry.npmjs.org/vite 120ms"));
        assert_eq!(npm.phase, "downloading");
        assert!(npm.percent >= 18);
        assert!(npm.feed("npm timing reify:unpack Completed in 40ms"));
        assert_eq!(npm.phase, "installing");
        assert!(npm.percent >= 72);
        assert!(npm.feed("added 3 packages in 2s"));
        assert!(npm.percent >= 94);

        let mut pnpm = PackageProgressParser::new();
        assert!(pnpm.feed("Progress: resolved 20, reused 10, downloaded 5, added 0"));
        assert_eq!(pnpm.phase, "downloading");
        assert_eq!(pnpm.detail, "Descargado 15/20");
        let after_dl = pnpm.percent;
        assert!(pnpm.feed("Progress: resolved 20, reused 10, downloaded 10, added 18"));
        assert_eq!(pnpm.phase, "installing");
        assert_eq!(pnpm.detail, "Descargado 20/20 · Instalado 18/20");
        assert!(pnpm.percent > after_dl);
    }

    #[test]
    fn maps_and_detects_tauri_npm_and_rust_crate_mismatches() {
        assert_eq!(
            tauri_rust_crates_for_npm("@tauri-apps/api"),
            vec!["tauri", "tauri-build"]
        );
        assert_eq!(
            tauri_rust_crates_for_npm("@tauri-apps/plugin-opener"),
            vec!["tauri-plugin-opener"]
        );
        assert!(tauri_rust_crates_for_npm("vite").is_empty());

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(
            root.join("package.json"),
            r#"{"dependencies":{"@tauri-apps/api":"^2","@tauri-apps/plugin-opener":"^2"}}"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("node_modules/@tauri-apps/api")).unwrap();
        fs::write(
            root.join("node_modules/@tauri-apps/api/package.json"),
            r#"{"version":"2.13.0"}"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("node_modules/@tauri-apps/plugin-opener")).unwrap();
        fs::write(
            root.join("node_modules/@tauri-apps/plugin-opener/package.json"),
            r#"{"version":"2.8.0"}"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("src-tauri")).unwrap();
        fs::write(
            root.join("src-tauri/Cargo.toml"),
            "[dependencies]\ntauri = \"2\"\ntauri-plugin-opener = \"2\"\n[build-dependencies]\ntauri-build = \"2\"\n",
        )
        .unwrap();
        fs::write(
            root.join("src-tauri/Cargo.lock"),
            "[[package]]\nname = \"tauri\"\nversion = \"2.10.0\"\n[[package]]\nname = \"tauri-build\"\nversion = \"2.5.0\"\n[[package]]\nname = \"tauri-plugin-opener\"\nversion = \"2.8.0\"\n",
        )
        .unwrap();

        let (_, to_sync) = tauri_crates_to_sync(root, &["@tauri-apps/api"]).unwrap();
        assert_eq!(to_sync, vec!["tauri", "tauri-build"]);

        let (_, mismatched) = mismatched_tauri_crates(root).unwrap();
        assert_eq!(mismatched, vec!["tauri", "tauri-build"]);
    }
}
