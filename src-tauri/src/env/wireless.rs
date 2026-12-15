use std::collections::HashMap;
use std::io::Write;
use std::net::{TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::publish::{
    BuildInfo, MdnsService, WirelessDevice, WirelessSessionStatus, WirelessStatus,
};
use crate::env::{ports, runner};

const MOBILE_KINDS: [&str; 4] = ["capacitor", "flutter", "expo", "react-native"];
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct ChildProc {
    child: Child,
    #[cfg(windows)]
    job: Option<runner::win_job::JobHandle>,
}

struct WirelessSession {
    mode: String,
    device: String,
    url: Option<String>,
    port: Option<u16>,
    log_path: PathBuf,
    detail: String,
    dev: Option<ChildProc>,
    app: Option<ChildProc>,
    backup: Option<(PathBuf, Vec<u8>)>,
    started_at: String,
}

impl WirelessSession {
    fn to_status(&self) -> WirelessSessionStatus {
        WirelessSessionStatus {
            running: true,
            mode: Some(self.mode.clone()),
            device: Some(self.device.clone()),
            url: self.url.clone(),
            log_path: Some(self.log_path.to_string_lossy().into_owned()),
            detail: Some(self.detail.clone()),
            pid: self
                .app
                .as_ref()
                .or(self.dev.as_ref())
                .map(|process| process.child.id()),
        }
    }
}

static WIRELESS_SESSIONS: LazyLock<Mutex<HashMap<String, WirelessSession>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn sessions_lock() -> AppResult<std::sync::MutexGuard<'static, HashMap<String, WirelessSession>>> {
    WIRELESS_SESSIONS
        .lock()
        .map_err(|_| AppError::new(ErrorCode::Internal, "estado Wi-Fi bloqueado"))
}

pub fn log_file_path(project_path: &Path) -> PathBuf {
    project_path
        .join("MlaGIT")
        .join("logs")
        .join("wireless.log")
}

/// Localiza `adb` (ADB_PATH, ANDROID_HOME/SDK, ruta por defecto de Windows o PATH).
pub fn adb_path() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("ADB_PATH") {
        let path = PathBuf::from(custom.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    for root in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(value) = std::env::var(root) {
            let path = PathBuf::from(value).join("platform-tools").join(adb_binary());
            if path.is_file() {
                return Some(path);
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let path = PathBuf::from(local)
            .join("Android")
            .join("Sdk")
            .join("platform-tools")
            .join(adb_binary());
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(adb_binary());
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn adb_binary() -> &'static str {
    if cfg!(windows) {
        "adb.exe"
    } else {
        "adb"
    }
}

fn require_adb() -> AppResult<PathBuf> {
    adb_path().ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "No se encontró adb. Instala Android Platform Tools o define ADB_PATH.",
        )
    })
}

fn exec_adb(adb: &Path, args: &[&str]) -> AppResult<(bool, String)> {
    let mut command = Command::new(adb);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().map_err(|error| {
        AppError::new(ErrorCode::Io, "No se pudo ejecutar adb")
            .with_details(error.to_string())
    })?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.trim().is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&stderr);
    }
    Ok((output.status.success(), text.trim().to_string()))
}

pub fn parse_devices(output: &str) -> Vec<WirelessDevice> {
    let mut devices = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with("List of devices")
            || line.starts_with("No permissions")
            || line.starts_with('*')
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(state) = parts.next() else {
            continue;
        };
        let mut model = None;
        for token in parts {
            if let Some(value) = token.strip_prefix("model:") {
                if !value.is_empty() {
                    model = Some(value.replace('_', " "));
                }
            }
        }
        let wireless = serial.contains(':') && !serial.starts_with("emulator-");
        devices.push(WirelessDevice {
            serial: serial.to_string(),
            state: state.to_string(),
            model,
            wireless,
        });
    }
    devices
}

pub fn parse_mdns_services(output: &str) -> (Vec<MdnsService>, Vec<MdnsService>) {
    let mut pairing = Vec::new();
    let mut connect = Vec::new();
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 3 {
            continue;
        }
        let service = tokens
            .iter()
            .find(|token| token.contains("_adb-tls-"))
            .copied()
            .unwrap_or("");
        if service.is_empty() {
            continue;
        }
        let Some(address_token) = tokens.last().copied() else {
            continue;
        };
        let Some((address, port_raw)) = address_token.rsplit_once(':') else {
            continue;
        };
        let Ok(port) = port_raw.parse::<u16>() else {
            continue;
        };
        let entry = MdnsService {
            name: tokens[0].to_string(),
            service: service.to_string(),
            address: address.trim_matches(['[', ']']).to_string(),
            port,
        };
        if service.contains("pairing") {
            pairing.push(entry);
        } else if service.contains("connect") {
            connect.push(entry);
        }
    }
    (pairing, connect)
}

fn list_devices(adb: &Path) -> Vec<WirelessDevice> {
    exec_adb(adb, &["devices", "-l"])
        .map(|(_, output)| parse_devices(&output))
        .unwrap_or_default()
}

fn list_mdns(adb: &Path) -> (Vec<MdnsService>, Vec<MdnsService>) {
    exec_adb(adb, &["mdns", "services"])
        .map(|(_, output)| parse_mdns_services(&output))
        .unwrap_or_default()
}

fn lan_ip() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // connect() en UDP solo consulta la tabla de rutas: no envía paquetes.
    socket.connect("8.8.8.8:80").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    if ip.is_loopback() || ip.is_unspecified() {
        None
    } else {
        Some(ip.to_string())
    }
}

pub fn status(project_id: &str) -> AppResult<WirelessStatus> {
    let adb = adb_path();
    let (devices, pairing_services, connect_services) = match adb.as_deref() {
        Some(adb) => {
            let devices = list_devices(adb);
            let (pairing, connect) = list_mdns(adb);
            (devices, pairing, connect)
        }
        None => (Vec::new(), Vec::new(), Vec::new()),
    };

    Ok(WirelessStatus {
        adb_available: adb.is_some(),
        adb_path: adb.map(|path| path.to_string_lossy().into_owned()),
        devices,
        pairing_services,
        connect_services,
        lan_ip: lan_ip(),
        session: session_status(project_id),
    })
}

fn session_status(project_id: &str) -> WirelessSessionStatus {
    let dead = {
        let Ok(mut sessions) = WIRELESS_SESSIONS.lock() else {
            return WirelessSessionStatus::default();
        };
        if let Some(session) = sessions.get_mut(project_id) {
            if session_alive(session) {
                return session.to_status();
            }
        }
        sessions.remove(project_id)
    };
    if let Some(session) = dead {
        cleanup_session(session);
    }
    WirelessSessionStatus::default()
}

fn session_alive(session: &mut WirelessSession) -> bool {
    let dev_ok = match session.dev.as_mut() {
        Some(proc) => matches!(proc.child.try_wait(), Ok(None)),
        None => true,
    };
    let app_ok = match session.app.as_mut() {
        Some(proc) => matches!(proc.child.try_wait(), Ok(None)),
        None => true,
    };
    let has_any = session.dev.is_some() || session.app.is_some();
    has_any && dev_ok && app_ok
}

fn validate_address(address: &str) -> AppResult<(String, u16)> {
    let trimmed = address.trim();
    let Some((host, port_raw)) = trimmed.rsplit_once(':') else {
        return Err(AppError::new(
            ErrorCode::Config,
            "Escribe la dirección como IP:puerto (por ejemplo 192.168.3.50:41235).",
        ));
    };
    let host = host.trim().trim_matches(['[', ']']);
    let port = port_raw.trim().parse::<u16>().map_err(|_| {
        AppError::new(ErrorCode::Config, "El puerto de la dirección no es válido.")
    })?;
    if host.is_empty()
        || port == 0
        || host.contains(' ')
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
    {
        return Err(AppError::new(
            ErrorCode::Config,
            "La dirección IP del móvil no es válida.",
        ));
    }
    Ok((host.to_string(), port))
}

fn validate_serial(serial: &str) -> AppResult<&str> {
    let clean = serial.trim();
    if clean.is_empty()
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
    {
        return Err(AppError::new(
            ErrorCode::Config,
            "El identificador del móvil no es válido.",
        ));
    }
    Ok(clean)
}

pub fn pair(project_id: &str, address: &str, code: &str) -> AppResult<WirelessStatus> {
    let adb = require_adb()?;
    let (host, _) = validate_address(address)?;
    let code = code.trim();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::new(
            ErrorCode::Config,
            "El código de emparejamiento tiene 6 dígitos.",
        ));
    }
    let (ok, output) = exec_adb(&adb, &["pair", address.trim(), code])?;
    let lower = output.to_lowercase();
    if !ok || lower.contains("failed") || lower.contains("error") {
        return Err(
            AppError::new(ErrorCode::Config, "No se pudo emparejar con el móvil.")
                .with_details(output),
        );
    }

    // Tras emparejar, Android anuncia el servicio de conexión por mDNS.
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(600));
        let (_, connect) = list_mdns(&adb);
        if let Some(service) = connect.iter().find(|service| service.address == host) {
            let target = format!("{}:{}", service.address, service.port);
            let _ = exec_adb(&adb, &["connect", &target]);
            break;
        }
    }
    status(project_id)
}

pub fn connect(project_id: &str, address: &str) -> AppResult<WirelessStatus> {
    let adb = require_adb()?;
    let (_, _) = validate_address(address)?;
    let (ok, output) = exec_adb(&adb, &["connect", address.trim()])?;
    let lower = output.to_lowercase();
    if !ok || (!lower.contains("connected to") && !lower.contains("already connected")) {
        return Err(
            AppError::new(ErrorCode::Config, "No se pudo conectar con el móvil.")
                .with_details(output),
        );
    }
    std::thread::sleep(Duration::from_millis(300));
    status(project_id)
}

pub fn disconnect(project_id: &str, serial: &str) -> AppResult<WirelessStatus> {
    let adb = require_adb()?;
    let serial = validate_serial(serial)?;
    let _ = exec_adb(&adb, &["disconnect", serial]);
    status(project_id)
}

enum DevTool {
    ViteLike,
    Next,
    Other,
}

fn detect_dev_tool(project_path: &Path) -> DevTool {
    let raw = std::fs::read_to_string(project_path.join("package.json")).unwrap_or_default();
    let Ok(pkg) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return DevTool::Other;
    };
    let dev_script = pkg
        .pointer("/scripts/dev")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_lowercase();
    let has_dep = |name: &str| {
        ["dependencies", "devDependencies"].iter().any(|group| {
            pkg.get(*group)
                .and_then(|value| value.get(name))
                .is_some()
        })
    };
    if dev_script.contains("next") || has_dep("next") {
        DevTool::Next
    } else if dev_script.contains("vite")
        || dev_script.contains("astro")
        || dev_script.contains("nuxt")
        || dev_script.contains("svelte")
        || has_dep("vite")
    {
        DevTool::ViteLike
    } else {
        DevTool::Other
    }
}

fn with_cli_args(base: &str, args: &[String]) -> String {
    let base = base.trim();
    if base.starts_with("npm ")
        || base.starts_with("npm.cmd ")
        || base.starts_with("pnpm ")
        || base.starts_with("yarn ")
        || base.starts_with("bun ")
    {
        format!("{base} -- {}", args.join(" "))
    } else {
        format!("{base} {}", args.join(" "))
    }
}

fn dev_server_command(
    project_path: &Path,
    info: &BuildInfo,
    port: u16,
) -> (String, DevTool) {
    let base = info
        .environment
        .commands
        .dev
        .clone()
        .or_else(|| info.dev_command.clone())
        .unwrap_or_default();
    let tool = detect_dev_tool(project_path);
    let command = match tool {
        DevTool::ViteLike => with_cli_args(
            &base,
            &[
                "--host".to_string(),
                "127.0.0.1".to_string(),
                "--port".to_string(),
                port.to_string(),
                "--strictPort".to_string(),
            ],
        ),
        DevTool::Next => with_cli_args(
            &base,
            &[
                "-H".to_string(),
                "127.0.0.1".to_string(),
                "-p".to_string(),
                port.to_string(),
            ],
        ),
        DevTool::Other => base,
    };
    (command, tool)
}

fn default_dev_port(info: &BuildInfo) -> u16 {
    info.environment
        .port
        .or_else(|| info.dev_url.as_deref().and_then(crate::env::manifest::port_from_url))
        .unwrap_or(3000)
}

fn tail(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let start = text.len().saturating_sub(1200);
    let slice = &text[start..];
    slice.to_string()
}

fn wait_for_port(
    port: u16,
    dev: &mut ChildProc,
    log_path: &Path,
    timeout: Duration,
) -> AppResult<()> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let deadline = Instant::now() + timeout;
    loop {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok() {
            return Ok(());
        }
        if let Ok(Some(status)) = dev.child.try_wait() {
            return Err(AppError::new(
                ErrorCode::Config,
                format!("El servidor de desarrollo terminó antes de arrancar (código {status})."),
            )
            .with_details(tail(log_path)));
        }
        if Instant::now() >= deadline {
            return Err(
                AppError::new(
                    ErrorCode::Io,
                    format!("El servidor de desarrollo no respondió en http://localhost:{port}."),
                )
                .with_details(tail(log_path)),
            );
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn adb_reverse(adb: &Path, serial: &str, port: u16) -> AppResult<()> {
    let mapping = format!("tcp:{port}");
    let (ok, output) = exec_adb(
        adb,
        &["-s", serial, "reverse", &mapping, &mapping],
    )?;
    if !ok {
        return Err(
            AppError::new(ErrorCode::Config, "No se pudo redirigir el puerto al móvil.")
                .with_details(output),
        );
    }
    Ok(())
}

fn open_in_phone_browser(adb: &Path, serial: &str, url: &str) -> bool {
    let (ok, _) = exec_adb(
        adb,
        &[
            "-s",
            serial,
            "shell",
            "am",
            "start",
            "-a",
            "android.intent.action.VIEW",
            "-d",
            url,
        ],
    )
    .unwrap_or((false, String::new()));
    ok
}

fn spawn_logged(
    project_path: &Path,
    command: &str,
    env_vars: &[(String, String)],
    log_path: &Path,
    label: &str,
) -> AppResult<ChildProc> {
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?;
    let _ = writeln!(log, "\n[mlagit-wifi] {label}: {command}");
    let _ = log.flush();
    let log_err = log.try_clone()?;

    let mut process = if cfg!(windows) {
        let mut process = Command::new("cmd");
        process.args(["/C", command]);
        process
    } else {
        let mut process = Command::new("sh");
        process.args(["-c", command]);
        process
    };
    process
        .current_dir(project_path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .envs(
            env_vars
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str())),
        );
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(CREATE_NO_WINDOW);
    }
    let child = process.spawn().map_err(|error| {
        AppError::new(ErrorCode::Io, format!("No se pudo iniciar {label}"))
            .with_details(error.to_string())
    })?;
    #[cfg(windows)]
    let job = runner::win_job::JobHandle::attach(&child);
    Ok(ChildProc {
        child,
        #[cfg(windows)]
        job,
    })
}

fn kill_proc(process: ChildProc) {
    #[cfg(windows)]
    let killed_by_job = if let Some(job) = process.job {
        job.terminate();
        drop(job);
        true
    } else {
        false
    };
    #[cfg(windows)]
    if !killed_by_job {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &process.child.id().to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    let mut child = process.child;
    let _ = child.kill();
    let _ = child.wait();
}

fn cleanup_session(mut session: WirelessSession) {
    if let Some(app) = session.app.take() {
        kill_proc(app);
    }
    if let Some(dev) = session.dev.take() {
        kill_proc(dev);
    }
    if let Some((path, bytes)) = session.backup.take() {
        let _ = std::fs::write(path, bytes);
    }
    if let Some(port) = session.port {
        if let Some(adb) = adb_path() {
            let mapping = format!("tcp:{port}");
            let _ = exec_adb(
                &adb,
                &["-s", &session.device, "reverse", "--remove", &mapping],
            );
        }
    }
    let _ = session.started_at;
}

/// Arranca un servidor de desarrollo y abre el proyecto en el móvil por Wi-Fi
/// (adb reverse), sin empaquetar ni descargar nada.
pub fn start(
    project_id: &str,
    project_path: &Path,
    info: &BuildInfo,
    serial: Option<&str>,
) -> AppResult<WirelessStatus> {
    let adb = require_adb()?;
    if runner::status(project_id)?.running {
        return Err(AppError::new(
            ErrorCode::Config,
            "Detén la sesión de Testear del proyecto antes de abrir en el móvil.",
        ));
    }

    // Si había una sesión Wi-Fi, se detiene antes de arrancar otra.
    let previous = {
        let mut sessions = sessions_lock()?;
        sessions.remove(project_id)
    };
    if let Some(previous) = previous {
        cleanup_session(previous);
    }

    let devices = list_devices(&adb);
    let target = match serial.map(str::trim).filter(|value| !value.is_empty()) {
        Some(wanted) => devices
            .into_iter()
            .find(|device| device.serial == wanted && device.state == "device"),
        None => devices
            .into_iter()
            .find(|device| device.state == "device"),
    }
    .ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "No hay ningún móvil conectado. Activa la depuración inalámbrica y pulsa Conectar.",
        )
    })?;
    let device_serial = validate_serial(&target.serial)?.to_string();

    let kind = info.kind.as_str();
    let is_mobile = MOBILE_KINDS.contains(&kind);
    if !info.is_web && !is_mobile {
        return Err(AppError::new(
            ErrorCode::Config,
            "El modo Wi-Fi solo está disponible para proyectos web y móviles.",
        ));
    }
    if matches!(kind, "expo" | "react-native") {
        return Err(AppError::new(
            ErrorCode::Config,
            "El modo Wi-Fi automático está disponible para proyectos web, Capacitor y Flutter.",
        ));
    }

    let log_path = log_file_path(project_path);
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let started_at = chrono::Utc::now().to_rfc3339();
    {
        let mut log_file = std::fs::File::create(&log_path)?;
        let _ = writeln!(
            log_file,
            "[mlagit-wifi] device={device_serial} mode={kind} started={started_at}"
        );
    }

    let mut dev: Option<ChildProc> = None;
    let mut app: Option<ChildProc> = None;
    let mut backup: Option<(PathBuf, Vec<u8>)> = None;
    let mut used_port: Option<u16> = None;
    let mut url: Option<String> = None;
    let mut detail = String::new();
    let mode: String;

    let outcome: AppResult<()> = (|| {
        if kind == "flutter" {
            let command = format!("flutter run -d {device_serial}");
            app = Some(spawn_logged(
                project_path,
                &command,
                &[],
                &log_path,
                "app",
            )?);
            detail = "Flutter ejecutándose en modo depuración en el móvil.".to_string();
            return Ok(());
        }

        if kind == "capacitor" {
            runner::ensure_dependencies(project_path, &info.environment)?;
            let preferred = default_dev_port(info);
            let port = match detect_dev_tool(project_path) {
                DevTool::Other => preferred,
                _ => ports::pick_free_port(Some(preferred))?,
            };
            let (command, _) = dev_server_command(project_path, info, port);
            let env_vars = runner::build_env_vars(&info.environment, Some(port));
            let mut dev_proc = spawn_logged(
                project_path,
                &command,
                &env_vars,
                &log_path,
                "dev",
            )?;
            wait_for_port(port, &mut dev_proc, &log_path, Duration::from_secs(60))?;
            adb_reverse(&adb, &device_serial, port)?;
            used_port = Some(port);
            dev = Some(dev_proc);

            let cap_config = project_path
                .join("android/app/src/main/assets/capacitor.config.json");
            if cap_config.is_file() {
                backup = Some((cap_config.clone(), std::fs::read(&cap_config)?));
            }
            let cap_command = format!(
                "npx cap run android --live-reload --host localhost --port {port} --forwardPorts {port}:{port} --target {device_serial}"
            );
            let app_env = runner::build_env_vars(&info.environment, None);
            app = Some(spawn_logged(
                project_path,
                &cap_command,
                &app_env,
                &log_path,
                "app",
            )?);
            url = Some(format!("http://localhost:{port}"));
            detail = "Compilando e instalando la app en el móvil…".to_string();
            return Ok(());
        }

        // Proyecto web: servidor de desarrollo + adb reverse + navegador del móvil.
        runner::ensure_dependencies(project_path, &info.environment)?;
        let preferred = default_dev_port(info);
        let port = if info.environment.auto_port {
            ports::pick_free_port(Some(preferred))?
        } else {
            preferred
        };
        let (command, tool) = dev_server_command(project_path, info, port);
        let effective_port = match tool {
            DevTool::Other => preferred,
            _ => port,
        };
        if effective_port != port {
            // El comando no admite flags de puerto: se espera el puerto detectado.
            used_port = Some(effective_port);
        } else {
            used_port = Some(port);
        }
        let env_vars = runner::build_env_vars(&info.environment, Some(effective_port));
        let mut dev_proc = spawn_logged(
            project_path,
            &command,
            &env_vars,
            &log_path,
            "dev",
        )?;
        wait_for_port(
            effective_port,
            &mut dev_proc,
            &log_path,
            Duration::from_secs(60),
        )?;
        adb_reverse(&adb, &device_serial, effective_port)?;
        dev = Some(dev_proc);

        let phone_url = format!("http://localhost:{effective_port}");
        let opened = open_in_phone_browser(&adb, &device_serial, &phone_url);
        url = Some(phone_url.clone());
        detail = if opened {
            format!("Web abierta en el navegador del móvil: {phone_url}")
        } else {
            format!("Abre {phone_url} en el navegador del móvil.")
        };
        used_port = Some(effective_port);
        Ok(())
    })();

    if let Err(error) = outcome {
        if let Some(process) = app.take() {
            kill_proc(process);
        }
        if let Some(process) = dev.take() {
            kill_proc(process);
        }
        if let Some((path, bytes)) = backup.take() {
            let _ = std::fs::write(path, bytes);
        }
        if let Some(port) = used_port {
            let mapping = format!("tcp:{port}");
            let _ = exec_adb(
                &adb,
                &["-s", &device_serial, "reverse", "--remove", &mapping],
            );
        }
        return Err(error);
    }

    mode = if kind == "capacitor" {
        "capacitor".to_string()
    } else if kind == "flutter" {
        "flutter".to_string()
    } else {
        "web".to_string()
    };

    let session = WirelessSession {
        mode,
        device: device_serial,
        url,
        port: used_port,
        log_path,
        detail,
        dev,
        app,
        backup,
        started_at,
    };
    sessions_lock()?.insert(project_id.to_string(), session);
    status(project_id)
}

pub fn stop(project_id: &str) -> AppResult<WirelessStatus> {
    let removed = {
        let mut sessions = sessions_lock()?;
        sessions.remove(project_id)
    };
    if let Some(session) = removed {
        cleanup_session(session);
    }
    status(project_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_usb_and_wireless_devices() {
        let output = "List of devices attached\n\
            192.168.3.50:41235     device product:panther model:Pixel_7 device:panther\n\
            emulator-5554          device product:sdk_gphone64_x86_64 model:sdk_gphone64_x86_64\n\
            ABC123                 unauthorized usb:1-1";
        let devices = parse_devices(output);
        assert_eq!(devices.len(), 3);
        assert_eq!(devices[0].serial, "192.168.3.50:41235");
        assert!(devices[0].wireless);
        assert_eq!(devices[0].model.as_deref(), Some("Pixel 7"));
        assert_eq!(devices[0].state, "device");
        assert!(!devices[1].wireless);
        assert_eq!(devices[2].state, "unauthorized");
    }

    #[test]
    fn parses_mdns_pairing_and_connect_services() {
        let output = "List of discovered mdns services\n\
            adb-1a2b3c\t_adb-tls-pairing._tcp\t192.168.3.50:37123\n\
            adb-1a2b3c\t_adb-tls-connect._tcp\t192.168.3.50:41235";
        let (pairing, connect) = parse_mdns_services(output);
        assert_eq!(pairing.len(), 1);
        assert_eq!(pairing[0].address, "192.168.3.50");
        assert_eq!(pairing[0].port, 37123);
        assert_eq!(connect.len(), 1);
        assert_eq!(connect[0].port, 41235);
    }

    #[test]
    fn validates_wireless_addresses() {
        assert_eq!(validate_address("192.168.3.50:41235").unwrap().0, "192.168.3.50");
        assert!(validate_address("192.168.3.50").is_err());
        assert!(validate_address("192.168.3.50:0").is_err());
        assert!(validate_address("bad host:1234").is_err());
    }

    #[test]
    fn builds_dev_server_commands_for_vite_and_next() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"scripts":{"dev":"vite"},"devDependencies":{"vite":"1"}}"#,
        )
        .unwrap();
        let mut env = crate::domain::publish::EnvironmentInfo::default();
        env.commands.dev = Some("npm run dev".to_string());
        let info = BuildInfo {
            version: None,
            kind: "capacitor".to_string(),
            framework: "Capacitor".to_string(),
            build_command: None,
            dev_command: Some("npm run dev".to_string()),
            dev_url: Some("http://localhost:5173".to_string()),
            is_web: false,
            web_providers: Vec::new(),
            requires_signing: false,
            signing_configured: false,
            signing_candidates: Vec::new(),
            last_compiled_version: None,
            last_compiled_at: None,
            last_compiled_dir: None,
            compiled_versions: Vec::new(),
            environment: env.clone(),
        };
        let (command, _) = dev_server_command(dir.path(), &info, 5173);
        assert_eq!(
            command,
            "npm run dev -- --host 127.0.0.1 --port 5173 --strictPort"
        );

        std::fs::write(
            dir.path().join("package.json"),
            r#"{"scripts":{"dev":"next dev"},"dependencies":{"next":"16"}}"#,
        )
        .unwrap();
        env.commands.dev = Some("npm run dev".to_string());
        let mut next_info = info;
        next_info.environment = env;
        let (command, _) = dev_server_command(dir.path(), &next_info, 3000);
        assert_eq!(command, "npm run dev -- -H 127.0.0.1 -p 3000");
    }
}
