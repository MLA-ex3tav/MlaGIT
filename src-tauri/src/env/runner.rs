use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::publish::{EnvSessionStatus, EnvironmentInfo};
use crate::env::ports::pick_free_port;
use crate::env::runtime::resolve_system_runtime;

const MAX_LOG_READ_BYTES: u64 = 32 * 1024;
const ALLOWED_ACTIONS: [&str; 3] = ["dev", "build", "test"];

#[cfg(windows)]
pub(super) mod win_job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    type Handle = *mut c_void;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

    #[repr(C)]
    #[derive(Default)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(security_attributes: *mut c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(
            job: Handle,
            info_class: u32,
            info: *const c_void,
            info_length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn TerminateJobObject(job: Handle, exit_code: u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    pub struct JobHandle(Handle);

    // Job object handles are kernel handles safe to transfer across threads.
    unsafe impl Send for JobHandle {}

    impl JobHandle {
        pub fn attach(child: &Child) -> Option<Self> {
            Self::attach_process(child.as_raw_handle())
        }

        pub fn attach_process(process_handle: Handle) -> Option<Self> {
            unsafe {
                let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
                if job.is_null() {
                    return None;
                }

                let mut info = JobObjectExtendedLimitInformation::default();
                info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

                let ok_info = SetInformationJobObject(
                    job,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&info as *const JobObjectExtendedLimitInformation).cast::<c_void>(),
                    std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                );
                if ok_info == 0 {
                    CloseHandle(job);
                    return None;
                }

                let ok_assign = AssignProcessToJobObject(job, process_handle);
                if ok_assign == 0 {
                    CloseHandle(job);
                    return None;
                }

                Some(Self(job))
            }
        }

        pub fn terminate(&self) {
            if !self.0.is_null() {
                unsafe {
                    TerminateJobObject(self.0, 1);
                }
            }
        }
    }

    impl Drop for JobHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    CloseHandle(self.0);
                }
                self.0 = std::ptr::null_mut();
            }
        }
    }
}

struct EnvSession {
    child: Child,
    #[cfg(windows)]
    job: Option<win_job::JobHandle>,
    action: String,
    command: String,
    log_path: PathBuf,
    port: Option<u16>,
    started_at: String,
    runtime: String,
    runtime_version: Option<String>,
}

impl EnvSession {
    fn to_status(&self) -> EnvSessionStatus {
        EnvSessionStatus {
            running: true,
            action: Some(self.action.clone()),
            command: Some(self.command.clone()),
            pid: Some(self.child.id()),
            log_path: Some(self.log_path.to_string_lossy().into_owned()),
            port: self.port,
            started_at: Some(self.started_at.clone()),
            runtime: Some(self.runtime.clone()),
            runtime_version: self.runtime_version.clone(),
        }
    }
}

static ENV_SESSIONS: LazyLock<Mutex<HashMap<String, EnvSession>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn sessions_lock() -> AppResult<std::sync::MutexGuard<'static, HashMap<String, EnvSession>>> {
    ENV_SESSIONS
        .lock()
        .map_err(|_| AppError::new(ErrorCode::Internal, "estado del runner bloqueado"))
}

pub fn validate_action(action: &str) -> AppResult<&'static str> {
    let clean = action.trim().to_lowercase();
    ALLOWED_ACTIONS
        .iter()
        .copied()
        .find(|allowed| *allowed == clean)
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Config,
                format!("acción inválida '{action}' (usa: dev, build o test)"),
            )
        })
}

pub fn resolve_action_command(env: &EnvironmentInfo, action: &str) -> AppResult<String> {
    let valid = validate_action(action)?;
    let command = match valid {
        "dev" => env.commands.dev.as_deref(),
        "build" => env.commands.build.as_deref(),
        "test" => env.commands.test.as_deref(),
        _ => None,
    };

    command
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Config,
                format!("no se detectó un comando para la acción '{valid}' en este proyecto"),
            )
        })
}

/// Prepends `<project>/node_modules/.bin` (if present) and the system runtime
/// bin directory to `PATH`, applies manifest env vars, and injects `PORT`.
pub fn build_env_vars_for_project(
    project_path: Option<&Path>,
    env: &EnvironmentInfo,
    port: Option<u16>,
) -> Vec<(String, String)> {
    let mut vars: Vec<(String, String)> = Vec::new();

    let mut path_prefixes: Vec<PathBuf> = Vec::new();
    if let Some(root) = project_path {
        let local_bin = root.join("node_modules").join(".bin");
        if local_bin.is_dir() {
            path_prefixes.push(local_bin);
        }
    }
    let sys = resolve_system_runtime(&env.runtime);
    if let Some(bin_dir) = sys.bin_dir {
        if !path_prefixes.contains(&bin_dir) {
            path_prefixes.push(bin_dir);
        }
    }
    if !path_prefixes.is_empty() {
        let existing = std::env::var_os("PATH").unwrap_or_default();
        for entry in std::env::split_paths(&existing) {
            if !path_prefixes.contains(&entry) {
                path_prefixes.push(entry);
            }
        }
        if let Ok(joined) = std::env::join_paths(path_prefixes) {
            vars.push(("PATH".to_string(), joined.to_string_lossy().into_owned()));
        }
    }

    for (key, value) in &env.env {
        vars.push((key.clone(), value.clone()));
    }

    if let Some(port) = port {
        let has_port = env.env.keys().any(|k| k.eq_ignore_ascii_case("PORT"));
        if !has_port {
            vars.push(("PORT".to_string(), port.to_string()));
        }
    }

    vars
}

/// Builds environment variables for executing a command inside `env`:
/// - prepends the system runtime bin directory to `PATH`
/// - applies variables declared in `mlagit.env.json`
/// - injects `PORT` when a port is assigned and not explicitly overridden
pub fn build_env_vars(env: &EnvironmentInfo, port: Option<u16>) -> Vec<(String, String)> {
    build_env_vars_for_project(None, env, port)
}

/// Resolves simple `npm run <script> [args]` commands directly to the script
/// body in `package.json` when there are no `pre`/`post` lifecycle hooks and
/// `node_modules/.bin` exists. On Windows this skips `npm.cmd -> node npm-cli.js -> cmd`
/// overhead (~1.5–2.5s per launch).
pub fn unwrap_npm_run_script(project_path: &Path, command: &str) -> String {
    let trimmed = command.trim();
    let Some(rest) = trimmed
        .strip_prefix("npm run ")
        .or_else(|| trimmed.strip_prefix("pnpm run "))
    else {
        return command.to_string();
    };
    // Avoid touching chained shell commands (`&&`, `||`, `|`, `;`).
    if rest.contains("&&") || rest.contains("||") || rest.contains('|') || rest.contains(';') {
        return command.to_string();
    }
    if !project_path.join("node_modules").join(".bin").is_dir() {
        return command.to_string();
    }

    let mut parts = rest.split_whitespace();
    let Some(script_name) = parts.next() else {
        return command.to_string();
    };
    let extra_args: Vec<&str> = parts.collect();
    // Skip `--` separator if present (npm run dev -- --port 3000 -> --port 3000).
    let extra_args: Vec<&str> = match extra_args.first().copied() {
        Some("--") => extra_args[1..].to_vec(),
        _ => extra_args,
    };

    let Ok(raw) = std::fs::read_to_string(project_path.join("package.json")) else {
        return command.to_string();
    };
    let Ok(pkg) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return command.to_string();
    };
    let Some(scripts) = pkg.get("scripts").and_then(|v| v.as_object()) else {
        return command.to_string();
    };
    // Respect pre/post lifecycle hooks by falling back to the package manager.
    if scripts.contains_key(&format!("pre{script_name}"))
        || scripts.contains_key(&format!("post{script_name}"))
    {
        return command.to_string();
    }
    let Some(body) = scripts.get(script_name).and_then(|v| v.as_str()) else {
        return command.to_string();
    };
    let body = body.trim();
    if body.is_empty() || body.contains("npm_package_") || body.contains("npm_lifecycle_") {
        return command.to_string();
    }

    if extra_args.is_empty() {
        body.to_string()
    } else {
        format!("{body} {}", extra_args.join(" "))
    }
}

pub fn format_log_header(
    action: &str,
    env: &EnvironmentInfo,
    command: &str,
    port: Option<u16>,
    started_at: &str,
) -> String {
    let version = env
        .system_version
        .as_deref()
        .or(env.version.as_deref())
        .unwrap_or("desconocida");
    let port_part = port
        .map(|p| format!(" port={p}"))
        .unwrap_or_default();
    format!(
        "[mlagit-env] action={action} runtime={} version={version}{port_part} started={started_at}\n[mlagit-env] command={command}\n------------------------------------------------------------\n",
        env.runtime
    )
}

pub fn log_file_path(project_path: &Path, action: &str) -> PathBuf {
    project_path
        .join("MlaGIT")
        .join("logs")
        .join(format!("{action}.log"))
}

fn current_status_locked(
    project_id: &str,
    sessions: &mut HashMap<String, EnvSession>,
) -> EnvSessionStatus {
    let Some(session) = sessions.get_mut(project_id) else {
        return EnvSessionStatus::default();
    };

    if matches!(session.child.try_wait(), Ok(None)) {
        session.to_status()
    } else {
        sessions.remove(project_id);
        EnvSessionStatus::default()
    }
}

pub fn status(project_id: &str) -> AppResult<EnvSessionStatus> {
    let mut sessions = sessions_lock()?;
    Ok(current_status_locked(project_id, &mut sessions))
}

const DEPS_STAMP_FILE: &str = ".mlagit-deps-stamp";

/// Stable fingerprint of a Node project's declared dependency blocks only.
/// Ignores `"version"`, `"scripts"` and other metadata so bumping the app
/// version or editing scripts never triggers a slow reinstall on **Testear**.
fn node_deps_fingerprint(project_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(project_path.join("package.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let mut parts = Vec::new();
    for key in [
        "dependencies",
        "devDependencies",
        "optionalDependencies",
        "peerDependencies",
    ] {
        if let Some(obj) = value.get(key).and_then(|v| v.as_object()) {
            let mut entries: Vec<(&String, &serde_json::Value)> = obj.iter().collect();
            entries.sort_by_key(|(k, _)| *k);
            for (k, v) in entries {
                parts.push(format!("{key}:{k}={}", v.as_str().unwrap_or("")));
            }
        }
    }
    Some(parts.join("\n"))
}

fn write_deps_stamp(project_path: &Path) {
    let node_modules = project_path.join("node_modules");
    if !node_modules.is_dir() {
        return;
    }
    if let Some(fp) = node_deps_fingerprint(project_path) {
        let _ = std::fs::write(node_modules.join(DEPS_STAMP_FILE), fp);
    }
}

/// Install command needed to prepare this project's dependencies, if any.
/// `None` means dependencies are already in place (or the runtime manages
/// them itself, as Cargo does).
pub fn install_plan(project_path: &Path, env: &EnvironmentInfo) -> Option<String> {
    match env.runtime.as_str() {
        "node" => {
            if !project_path.join("package.json").is_file() {
                return None;
            }
            let node_modules = project_path.join("node_modules");
            let has_node_modules = node_modules.is_dir();

            if has_node_modules {
                let current_fp = node_deps_fingerprint(project_path);
                let stamp_path = node_modules.join(DEPS_STAMP_FILE);
                if let (Some(current), Ok(saved)) =
                    (current_fp.as_deref(), std::fs::read_to_string(&stamp_path))
                {
                    if saved == current {
                        return None;
                    }
                } else {
                    // Existing `node_modules` created before MlaGIT wrote a stamp:
                    // check if any direct dependency from `package.json` is
                    // actually missing from `node_modules` (<1ms) instead of
                    // trusting lockfile mtimes (which drift on Windows/OneDrive/git).
                    if !has_missing_direct_node_deps(project_path, &node_modules) {
                        return None;
                    }
                }
            }

            let manager = env
                .package_manager
                .as_deref()
                .map(|value| value.split('@').next().unwrap_or("npm").trim())
                .unwrap_or("npm");
            Some(match manager {
                "pnpm" if !has_node_modules && project_path.join("pnpm-lock.yaml").is_file() => {
                    "pnpm install --frozen-lockfile".to_string()
                }
                "yarn" if !has_node_modules && project_path.join("yarn.lock").is_file() => {
                    "yarn install --frozen-lockfile".to_string()
                }
                "bun" => "bun install".to_string(),
                "pnpm" => "pnpm install".to_string(),
                "yarn" => "yarn install".to_string(),
                // Use `npm ci` only for a clean install; when `node_modules`
                // already exists, incremental `npm install` is orders of
                // magnitude faster on Windows than deleting all of node_modules.
                _ if !has_node_modules && project_path.join("package-lock.json").is_file() => {
                    "npm ci".to_string()
                }
                _ => "npm install".to_string(),
            })
        }
        "flutter" => {
            if !project_path.join("pubspec.yaml").is_file() {
                return None;
            }
            let marker = project_path.join(".dart_tool/package_config.json");
            needs_install(&marker, project_path).then(|| "flutter pub get".to_string())
        }
        _ => None,
    }
}

fn has_missing_direct_node_deps(project_path: &Path, node_modules: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(project_path.join("package.json")) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    for group in ["dependencies", "devDependencies"] {
        let Some(obj) = value.get(group).and_then(|v| v.as_object()) else {
            continue;
        };
        for name in obj.keys() {
            if !node_modules.join(name).exists() {
                return true;
            }
        }
    }
    false
}

fn needs_install(marker: &Path, project_path: &Path) -> bool {
    let Ok(marker_modified) = marker.metadata().and_then(|meta| meta.modified()) else {
        return true;
    };
    ["pubspec.yaml", "pubspec.lock"]
        .iter()
        .any(|file| {
            project_path
                .join(file)
                .metadata()
                .and_then(|meta| meta.modified())
                .map(|modified| modified > marker_modified)
                .unwrap_or(false)
        })
}

fn loose_install_command(command: &str) -> Option<String> {
    if command.contains("--frozen-lockfile") {
        Some(command.replace("--frozen-lockfile", "").trim().to_string())
    } else if command == "npm ci" {
        Some("npm install".to_string())
    } else {
        None
    }
}

/// Installs missing/stale dependencies automatically before a run. Returns a
/// human-readable note when something was installed. Output goes to
/// `MlaGIT/logs/install.log`.
pub fn ensure_dependencies(
    project_path: &Path,
    env: &EnvironmentInfo,
) -> AppResult<Option<String>> {
    let Some(command) = install_plan(project_path, env) else {
        // Persist stamp if node_modules was already present without one, so
        // future checks are instant and immune to mtime drift.
        if env.runtime == "node" && !project_path.join("node_modules").join(DEPS_STAMP_FILE).is_file() {
            write_deps_stamp(project_path);
        }
        return Ok(None);
    };

    let attempt = |cmd: &str| -> AppResult<bool> {
        let log_path = log_file_path(project_path, "install");
        if let Some(parent) = log_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let header = format_log_header("install", env, cmd, None, &chrono::Utc::now().to_rfc3339());
        let mut process = if cfg!(windows) {
            let mut process = Command::new("cmd");
            process.args(["/C", cmd]);
            process
        } else {
            let mut process = Command::new("sh");
            process.args(["-c", cmd]);
            process
        };
        process
            .current_dir(project_path)
            .stdin(Stdio::null())
            .envs(build_env_vars(env, None).iter().map(|(k, v)| (k.as_str(), v.as_str())));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            process.creation_flags(0x0800_0000);
        }
        let output = process.output().map_err(|error| {
            AppError::new(ErrorCode::Io, "no se pudo ejecutar la instalación automática")
                .with_details(error.to_string())
        })?;
        let body = format!(
            "{header}{}",
            String::from_utf8_lossy(&output.stdout)
        );
        let body = format!("{body}{}", String::from_utf8_lossy(&output.stderr));
        let _ = std::fs::write(&log_path, body);
        Ok(output.status.success())
    };

    if attempt(&command)? {
        write_deps_stamp(project_path);
        let sync_note = sync_mismatched_tauri_crates(project_path);
        return Ok(Some(match sync_note {
            Some(note) => format!("[entorno] dependencias instaladas: {command} · {note}"),
            None => format!("[entorno] dependencias instaladas: {command}"),
        }));
    }
    if let Some(loose) = loose_install_command(&command) {
        if attempt(&loose)? {
            write_deps_stamp(project_path);
            let sync_note = sync_mismatched_tauri_crates(project_path);
            return Ok(Some(match sync_note {
                Some(note) => format!(
                    "[entorno] dependencias instaladas: {loose} (sin modo estricto) · {note}"
                ),
                None => format!("[entorno] dependencias instaladas: {loose} (sin modo estricto)"),
            }));
        }
    }
    Err(AppError::new(
        ErrorCode::Io,
        "no se pudieron instalar las dependencias automáticamente (ver MlaGIT/logs/install.log)",
    ))
}

/// If an NPM install/ci brought newer `@tauri-apps/*` packages than the crates
/// locked in `Cargo.lock`, aligns them with `cargo update -p ...` automatically.
fn sync_mismatched_tauri_crates(project_path: &Path) -> Option<String> {
    let (manifest, crates) = crate::env::dependencies::mismatched_tauri_crates(project_path)?;
    let mut cmd = Command::new("cargo");
    cmd.current_dir(project_path)
        .arg("update")
        .arg("--manifest-path")
        .arg(&manifest);
    for crate_name in &crates {
        cmd.arg("-p").arg(crate_name);
    }
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().ok()?;
    let log_path = log_file_path(project_path, "install");
    if let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(&log_path) {
        let _ = writeln!(
            file,
            "\n[entorno] cargo update ({})\n{}{}",
            crates.join(", "),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    if output.status.success() {
        Some(format!("Tauri Rust sincronizado ({})", crates.join(", ")))
    } else {
        None
    }
}

/// Starts a background session for `project_id` running `action` (`dev|build|test`).
/// If a session is already active for this project, returns the existing session.
pub fn start(
    project_id: &str,
    project_path: &Path,
    env: &EnvironmentInfo,
    action: &str,
) -> AppResult<EnvSessionStatus> {
    let valid_action = validate_action(action)?;
    let command = resolve_action_command(env, valid_action)?;

    {
        let mut sessions = sessions_lock()?;
        let existing = current_status_locked(project_id, &mut sessions);
        if existing.running {
            return Ok(existing);
        }
    }

    // Automatic preparation: install missing/stale dependencies first.
    ensure_dependencies(project_path, env)?;

    let mut sessions = sessions_lock()?;
    let existing = current_status_locked(project_id, &mut sessions);
    if existing.running {
        return Ok(existing);
    }

    let port = if valid_action == "dev" {
        if env.auto_port {
            Some(pick_free_port(env.port)?)
        } else {
            env.port
        }
    } else {
        None
    };

    let launch_command = if valid_action == "dev" && env.runtime == "node" {
        unwrap_npm_run_script(project_path, &command)
    } else {
        command.clone()
    };

    let started_at = chrono::Utc::now().to_rfc3339();
    let log_path = log_file_path(project_path, valid_action);
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut log_file = std::fs::File::create(&log_path)?;
    let header = format_log_header(valid_action, env, &launch_command, port, &started_at);
    let _ = log_file.write_all(header.as_bytes());
    let _ = log_file.flush();
    let log_err = log_file.try_clone()?;

    let env_vars = build_env_vars_for_project(Some(project_path), env, port);

    let mut process = if cfg!(windows) {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", &launch_command]);
        cmd
    } else {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", &launch_command]);
        cmd
    };
    process
        .current_dir(project_path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(log_err))
        .envs(env_vars.iter().map(|(k, v)| (k.as_str(), v.as_str())));

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
        process.creation_flags(0x0800_0000 | 0x0000_0200);
    }

    let child = process.spawn().map_err(|error| {
        AppError::new(
            ErrorCode::Io,
            format!("no se pudo iniciar '{valid_action}' en el entorno"),
        )
        .with_details(error.to_string())
    })?;

    #[cfg(windows)]
    let job = win_job::JobHandle::attach(&child);

    let session = EnvSession {
        child,
        #[cfg(windows)]
        job,
        action: valid_action.to_string(),
        command,
        log_path,
        port,
        started_at,
        runtime: env.runtime.clone(),
        runtime_version: env.system_version.clone().or_else(|| env.version.clone()),
    };
    let status = session.to_status();
    sessions.insert(project_id.to_string(), session);
    Ok(status)
}

/// Stops the active session for `project_id`, killing the entire process tree.
pub fn stop(project_id: &str) -> AppResult<bool> {
    let mut sessions = sessions_lock()?;
    let Some(mut session) = sessions.remove(project_id) else {
        return Ok(false);
    };
    drop(sessions);

    #[cfg(windows)]
    {
        let killed_by_job = if let Some(job) = session.job.take() {
            job.terminate();
            drop(job);
            true
        } else {
            false
        };
        if !killed_by_job {
            use std::os::windows::process::CommandExt;
            // Fallback tree kill in case the process was already in a nested job.
            let _ = Command::new("taskkill")
                .args(["/PID", &session.child.id().to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(0x0800_0000)
                .status();
        }
    }
    let _ = session.child.kill();
    let _ = session.child.wait();
    Ok(true)
}

/// Reads the tail of `<project>/MlaGIT/logs/<action>.log`.
pub fn read_log(project_path: &Path, action: &str) -> AppResult<String> {
    let valid_action = validate_action(action)?;
    let path = log_file_path(project_path, valid_action);
    if !path.is_file() {
        return Ok(String::new());
    }

    let mut file = std::fs::File::open(&path)?;
    let len = file.metadata()?.len();
    if len > MAX_LOG_READ_BYTES {
        file.seek(SeekFrom::Start(len - MAX_LOG_READ_BYTES))?;
    }
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Persists a build run's log to `MlaGIT/logs/build.log` with the environment
/// header, and returns the concise runtime banner line for `BuildResult.output`.
pub fn record_build_log(
    project_path: &Path,
    env: &EnvironmentInfo,
    command: &str,
    output: &str,
) -> String {
    let started_at = chrono::Utc::now().to_rfc3339();
    let header = format_log_header("build", env, command, None, &started_at);
    let path = log_file_path(project_path, "build");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, format!("{header}{output}"));

    let version = env
        .system_version
        .as_deref()
        .or(env.version.as_deref())
        .unwrap_or("sistema");
    format!("[entorno] {} {}", env.runtime, version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::publish::EnvironmentCommands;
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    fn sample_env(dev_cmd: &str) -> EnvironmentInfo {
        let mut vars = BTreeMap::new();
        vars.insert("MLAGIT_TEST_VAR".to_string(), "ok".to_string());
        EnvironmentInfo {
            runtime: "node".to_string(),
            version: Some("22.12.0".to_string()),
            system_version: Some("22.12.0".to_string()),
            version_mismatch: None,
            package_manager: Some("npm".to_string()),
            commands: EnvironmentCommands {
                dev: Some(dev_cmd.to_string()),
                build: Some("npm run build".to_string()),
                test: Some("npm run test".to_string()),
            },
            env: vars,
            port: Some(4123),
            auto_port: false,
            manifest_path: None,
            manifest_error: None,
            source: "detected".to_string(),
        }
    }

    #[test]
    fn resolves_commands_and_env_vars() {
        let env = sample_env("npm run dev");
        assert_eq!(resolve_action_command(&env, "dev").unwrap(), "npm run dev");
        assert_eq!(
            resolve_action_command(&env, "build").unwrap(),
            "npm run build"
        );
        assert_eq!(
            resolve_action_command(&env, "test").unwrap(),
            "npm run test"
        );
        assert!(resolve_action_command(&env, "invalid").is_err());

        let vars = build_env_vars(&env, Some(4123));
        assert!(vars.iter().any(|(k, v)| k == "MLAGIT_TEST_VAR" && v == "ok"));
        assert!(vars.iter().any(|(k, v)| k == "PORT" && v == "4123"));
    }

    #[test]
    fn unwraps_simple_npm_run_scripts_and_keeps_hooks() {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("node_modules/.bin")).unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"scripts":{"dev":"vite","tauri":"tauri","prehooked":"echo hi","hooked":"vite"}}"#,
        )
        .unwrap();

        assert_eq!(unwrap_npm_run_script(dir.path(), "npm run dev"), "vite");
        assert_eq!(
            unwrap_npm_run_script(dir.path(), "npm run tauri dev"),
            "tauri dev"
        );
        assert_eq!(
            unwrap_npm_run_script(dir.path(), "npm run dev -- --port 4000"),
            "vite --port 4000"
        );
        // Scripts with pre/post hooks fall back to npm run.
        assert_eq!(
            unwrap_npm_run_script(dir.path(), "npm run hooked"),
            "npm run hooked"
        );
    }

    #[test]
    fn install_plan_only_when_dependencies_are_missing_or_stale() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("package.json"), "{}").unwrap();
        std::fs::write(dir.path().join("pnpm-lock.yaml"), "").unwrap();
        let mut env = sample_env("pnpm run dev");
        env.package_manager = Some("pnpm".to_string());

        // No node_modules yet: must install (frozen when lockfile exists).
        assert_eq!(
            install_plan(dir.path(), &env).as_deref(),
            Some("pnpm install --frozen-lockfile")
        );

        std::fs::create_dir(dir.path().join("node_modules")).unwrap();
        assert_eq!(install_plan(dir.path(), &env), None);
    }

    #[test]
    fn ensure_dependencies_installs_only_once() {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir(dir.path().join("dep")).unwrap();
        std::fs::write(
            dir.path().join("dep/package.json"),
            r#"{"name":"dep","version":"1.0.0"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"name":"demo","version":"1.0.0","dependencies":{"dep":"file:./dep"}}"#,
        )
        .unwrap();
        let env = sample_env("npm run dev");

        let first = ensure_dependencies(dir.path(), &env).unwrap();
        assert!(first.is_some());
        assert!(dir.path().join("node_modules").is_dir());

        let second = ensure_dependencies(dir.path(), &env).unwrap();
        assert!(second.is_none());

        // Bumping package.json version/scripts must NOT trigger a slow reinstall.
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"name":"demo","version":"1.0.9","scripts":{"dev":"vite"},"dependencies":{"dep":"file:./dep"}}"#,
        )
        .unwrap();
        assert_eq!(install_plan(dir.path(), &env), None);

        // Changing a real dependency uses incremental `npm install` (not destructive `npm ci`).
        std::fs::write(dir.path().join("package-lock.json"), "{}").unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"name":"demo","version":"1.0.9","dependencies":{"dep":"file:./dep","other":"^1.0.0"}}"#,
        )
        .unwrap();
        assert_eq!(install_plan(dir.path(), &env).as_deref(), Some("npm install"));
    }

    #[test]
    fn duplicate_session_returns_existing_and_stop_terminates() {
        let dir = TempDir::new().unwrap();
        let sleep_cmd = if cfg!(windows) {
            "ping -n 30 127.0.0.1 > nul"
        } else {
            "sleep 30"
        };
        let env = sample_env(sleep_cmd);
        let id = format!("test-runner-{}", uuid::Uuid::new_v4());

        let first = start(&id, dir.path(), &env, "dev").unwrap();
        assert!(first.running);
        assert!(first.pid.is_some());
        assert_eq!(first.port, Some(4123));

        // Duplicate start returns the same PID without spawning another process.
        let second = start(&id, dir.path(), &env, "dev").unwrap();
        assert!(second.running);
        assert_eq!(second.pid, first.pid);

        // Log file contains header with runtime, version and command.
        let log = read_log(dir.path(), "dev").unwrap();
        assert!(log.contains("runtime=node"));
        assert!(log.contains("version=22.12.0"));
        assert!(log.contains(sleep_cmd));

        let stopped = stop(&id).unwrap();
        assert!(stopped);

        let after = status(&id).unwrap();
        assert!(!after.running);
    }

    #[test]
    fn two_projects_have_independent_sessions() {
        let dir_a = TempDir::new().unwrap();
        let dir_b = TempDir::new().unwrap();
        let sleep_cmd = if cfg!(windows) {
            "ping -n 30 127.0.0.1 > nul"
        } else {
            "sleep 30"
        };
        let env = sample_env(sleep_cmd);
        let id_a = format!("test-a-{}", uuid::Uuid::new_v4());
        let id_b = format!("test-b-{}", uuid::Uuid::new_v4());

        let a = start(&id_a, dir_a.path(), &env, "dev").unwrap();
        let b = start(&id_b, dir_b.path(), &env, "dev").unwrap();
        assert_ne!(a.pid, b.pid);

        assert!(stop(&id_a).unwrap());
        assert!(!status(&id_a).unwrap().running);
        assert!(status(&id_b).unwrap().running);

        assert!(stop(&id_b).unwrap());
    }
}
