use std::collections::HashMap;
use std::io::Write;
use std::net::{TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::publish::{
    BuildInfo, MdnsService, WirelessDevice, WirelessQrPairing, WirelessQrPoll,
    WirelessSessionStatus, WirelessStatus,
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
    device: Option<String>,
    url: Option<String>,
    lan_url: Option<String>,
    port: Option<u16>,
    log_path: PathBuf,
    detail: String,
    dev: Option<ChildProc>,
    app: Option<ChildProc>,
    started_at: String,
}

impl WirelessSession {
    fn to_status(&self) -> WirelessSessionStatus {
        WirelessSessionStatus {
            running: true,
            mode: Some(self.mode.clone()),
            device: self.device.clone(),
            url: self.url.clone(),
            lan_url: self.lan_url.clone(),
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

struct PendingQrPairing {
    service_name: String,
    password: String,
    created_at: Instant,
}

const QR_PAIRING_TTL: Duration = Duration::from_secs(300);

static QR_PAIRING: LazyLock<Mutex<Option<PendingQrPairing>>> =
    LazyLock::new(|| Mutex::new(None));

fn qr_lock() -> AppResult<std::sync::MutexGuard<'static, Option<PendingQrPairing>>> {
    QR_PAIRING
        .lock()
        .map_err(|_| AppError::new(ErrorCode::Internal, "estado QR bloqueado"))
}

pub fn build_adb_qr_payload(service_name: &str, password: &str) -> String {
    format!("WIFI:T:ADB;S:{service_name};P:{password};;")
}

/// Elige el mejor servicio mDNS para `service_name`, prefiriendo IPv4 sobre IPv6
/// porque en Windows `adb pair` suele fallar con direcciones link-local IPv6.
fn find_mdns_pairing<'a>(
    services: &'a [MdnsService],
    service_name: &str,
) -> Option<&'a MdnsService> {
    let matches: Vec<&MdnsService> = services
        .iter()
        .filter(|s| s.name == service_name || s.name.contains(service_name))
        .collect();
    matches
        .iter()
        .copied()
        .find(|s| !s.address.contains(':'))
        .or_else(|| matches.into_iter().next())
}

/// Genera un código QR estándar de depuración inalámbrica de Android
/// (`WIFI:T:ADB;S:<service>;P:<password>;;`) para emparejar escaneando desde el móvil.
pub fn qr_start() -> AppResult<WirelessQrPairing> {
    let adb = require_adb()?;
    // Asegura que el servidor adb y su demonio mDNS estén activos antes de mostrar el QR.
    let _ = exec_adb(&adb, &["start-server"]);

    let id = uuid::Uuid::new_v4().simple().to_string();
    let pass_raw = uuid::Uuid::new_v4().simple().to_string();
    let service_name = format!("studio-{}", &id[..10]);
    let password = pass_raw[..12].to_string();
    let qr_payload = build_adb_qr_payload(&service_name, &password);

    *qr_lock()? = Some(PendingQrPairing {
        service_name: service_name.clone(),
        password,
        created_at: Instant::now(),
    });

    Ok(WirelessQrPairing {
        service_name,
        qr_payload,
    })
}

pub fn qr_cancel() -> AppResult<()> {
    *qr_lock()? = None;
    Ok(())
}

/// Comprueba por mDNS si el móvil escaneó el QR pendiente; si aparece, ejecuta
/// `adb pair` y conecta automáticamente al servicio `_adb-tls-connect._tcp`.
pub fn qr_poll(project_id: &str) -> AppResult<WirelessQrPoll> {
    let pending = {
        let mut guard = qr_lock()?;
        match guard.as_ref() {
            Some(entry) if entry.created_at.elapsed() <= QR_PAIRING_TTL => {
                Some((entry.service_name.clone(), entry.password.clone()))
            }
            Some(_) => {
                *guard = None;
                return Ok(WirelessQrPoll {
                    state: "expired".to_string(),
                    status: None,
                    error: Some("El código QR expiró. Genera uno nuevo.".to_string()),
                });
            }
            None => None,
        }
    };

    let Some((service_name, password)) = pending else {
        return Ok(WirelessQrPoll {
            state: "expired".to_string(),
            status: None,
            error: None,
        });
    };

    let adb = require_adb()?;
    let (pairing_services, _) = list_mdns(&adb);
    let Some(found) = find_mdns_pairing(&pairing_services, &service_name) else {
        return Ok(WirelessQrPoll {
            state: "waiting".to_string(),
            status: None,
            error: None,
        });
    };

    let target = endpoint(&found.address, found.port);
    let host = found.address.clone();
    clear_offline(&adb, &host);
    let (ok, output) = exec_adb(&adb, &["pair", &target, &password])?;

    let lower = output.to_lowercase();
    if !ok || !lower.contains("successfully paired") {
        *qr_lock()? = None;
        return Ok(WirelessQrPoll {
            state: "expired".to_string(),
            status: None,
            error: Some(if output.is_empty() {
                "No se pudo emparejar con el móvil por QR.".to_string()
            } else {
                format!("No se pudo emparejar con el móvil: {output}")
            }),
        });
    }

    *qr_lock()? = None;
    let next = finish_pairing(project_id, &adb, &host, &output)?;
    Ok(WirelessQrPoll {
        state: "paired".to_string(),
        status: Some(next),
        error: None,
    })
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
        let wireless = (serial.contains(':') || serial.contains("._adb-tls-connect._tcp"))
            && !serial.starts_with("emulator-");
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
        pending_host: None,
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
        let failure = (session.mode == "capacitor").then(|| WirelessSessionStatus {
            running: false,
            mode: Some("failed".into()),
            detail: Some(tail(&session.log_path)),
            log_path: Some(session.log_path.to_string_lossy().into_owned()),
            ..Default::default()
        });
        cleanup_session(session);
        if let Some(failure) = failure {
            return failure;
        }
    }
    WirelessSessionStatus::default()
}

fn session_alive(session: &mut WirelessSession) -> bool {
    let dev_ok = match session.dev.as_mut() {
        Some(proc) => matches!(proc.child.try_wait(), Ok(None)),
        None => true,
    };
    let app_ok = match session.app.as_mut() {
        Some(proc) => match proc.child.try_wait() {
            Ok(None) => true,
            Ok(Some(exit)) if session.mode == "capacitor" && exit.success() => {
                session.detail = "Live View abierto. Los cambios se actualizan desde Vite o el servidor del proyecto.".to_string();
                true
            }
            _ => false,
        },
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

fn offline_on_host(device: &WirelessDevice, host: &str) -> bool {
    device.wireless && device.state == "offline"
        && validate_address(&device.serial).is_ok_and(|(ip, _)| ip == host)
}

// Evita que ADB siga reintentando conexiones antiguas durante el emparejamiento.
fn clear_offline(adb: &Path, host: &str) {
    for device in list_devices(adb) {
        if offline_on_host(&device, host) {
            let _ = exec_adb(adb, &["disconnect", &device.serial]);
        }
    }
}

fn advertised(services: &[MdnsService], host: &str, port: u16) -> bool {
    services.iter().any(|s| s.address == host && s.port == port)
}

pub fn pair(project_id: &str, address: &str, code: &str) -> AppResult<WirelessStatus> {
    let adb = require_adb()?;
    let (host, port) = validate_address(address)?;
    let code = code.trim();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::new(
            ErrorCode::Config,
            "El código de emparejamiento tiene 6 dígitos.",
        ));
    }
    let (_, connections) = list_mdns(&adb);
    if advertised(&connections, &host, port) {
        return Err(AppError::new(ErrorCode::Config, "Ese puerto es de conexión. Usa la IP y el puerto que aparecen junto al código de seis dígitos."));
    }
    clear_offline(&adb, &host);
    let (ok, output) = exec_adb(&adb, &["pair", &endpoint(&host, port), code])?;
    let lower = output.to_lowercase();
    if !ok || !lower.contains("successfully paired") {
        return Err(
            AppError::new(ErrorCode::Config, "No se pudo vincular. Genera un código nuevo en Android y usa el puerto que aparece junto al código. Mantén esa ventana abierta.")
                .with_details(output),
        );
    }

    finish_pairing(project_id, &adb, &host, &output)
}

fn finish_pairing(project_id: &str, adb: &Path, host: &str, output: &str) -> AppResult<WirelessStatus> {
    let connected = connect_paired(adb, host, output);
    let mut next = status(project_id)?;
    if !connected && !online_at_host(&next.devices, host) {
        next.pending_host = Some(host.to_string());
    }
    Ok(next)
}

fn online_at_host(devices: &[WirelessDevice], host: &str) -> bool {
    devices.iter().any(|d| d.state == "device" && d.wireless
        && validate_address(&d.serial).is_ok_and(|(ip, _)| ip == host))
}

fn endpoint(host: &str, port: u16) -> String {
    if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
}

fn is_online(devices: &[WirelessDevice], target: &str, name: Option<&str>) -> bool {
    devices.iter().any(|d| d.state == "device" && (d.serial == target ||
        name.is_some_and(|n| d.serial == n || d.serial.starts_with(&format!("{n}._adb-tls-connect._tcp")))))
}

// Android anuncia el puerto de conexión por separado. El GUID identifica al
// móvil incluso si ADB se conecta automáticamente usando su nombre mDNS.
fn connect_paired(adb: &Path, host: &str, output: &str) -> bool {
    let guid = output.split_once("guid=").and_then(|(_, rest)| rest.split(']').next())
        .map(str::trim).filter(|s| !s.is_empty());
    let mut attempted = String::new();
    for attempt in 0..20 {
        let devices = list_devices(adb);
        if is_online(&devices, &attempted, guid) || online_at_host(&devices, host) {
            return true;
        }
        let (_, services) = list_mdns(adb);
        if let Some(service) = services.iter().find(|s| Some(s.name.as_str()) == guid)
            .or_else(|| services.iter().find(|s| s.address == host)) {
            let target = endpoint(&service.address, service.port);
            if is_online(&devices, &target, Some(&service.name)) {
                return true;
            }
            if target != attempted || attempt == 10 {
                let _ = exec_adb(adb, &["connect", &target]);
                attempted = target;
            }
        }
        std::thread::sleep(Duration::from_millis(600));
    }
    is_online(&list_devices(adb), &attempted, guid)
}

pub fn connect(project_id: &str, address: &str) -> AppResult<WirelessStatus> {
    let adb = require_adb()?;
    let (host, port) = validate_address(address)?;
    let target = endpoint(&host, port);
    let (pairing, services) = list_mdns(&adb);
    if advertised(&pairing, &host, port) {
        return Err(AppError::new(ErrorCode::Config, "Este puerto es para emparejar. Pulsa Emparejar con el código del móvil."));
    }
    let name = services.iter().find(|s| s.address == host && s.port == port).map(|s| s.name.as_str());
    if is_online(&list_devices(&adb), &target, name) {
        return status(project_id);
    }
    clear_offline(&adb, &host);
    let (ok, output) = exec_adb(&adb, &["connect", &target])?;
    for _ in 0..10 {
        let next = status(project_id)?;
        if is_online(&next.devices, &target, name) {
            return Ok(next);
        }
        if !ok || output.contains("failed") || output.contains("cannot connect") {
            break;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    if list_devices(&adb).iter().any(|d| d.serial == target && d.state == "offline") {
        let _ = exec_adb(&adb, &["disconnect", &target]);
    }
    Err(AppError::new(ErrorCode::Config, "El móvil no quedó conectado. Si ya está vinculado, usa el puerto actual de la pantalla principal de Depuración inalámbrica. Si no, pulsa Emparejar.")
        .with_details(output))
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
    bind_host: &str,
) -> AppResult<(String, DevTool)> {
    let base = if info.kind == "capacitor" {
        crate::publish::capacitor_web_command(project_path).ok_or_else(|| {
            AppError::new(ErrorCode::Config, "Capacitor necesita un servidor web. Falta un script dev, start o serve en package.json.")
        })?
    } else {
        info
        .environment
        .commands
        .dev
        .clone()
        .or_else(|| info.dev_command.clone())
        .unwrap_or_default()
    };
    let tool = detect_dev_tool(project_path);
    let command = match tool {
        DevTool::ViteLike => with_cli_args(
            &base,
            &[
                "--host".to_string(),
                bind_host.to_string(),
                "--port".to_string(),
                port.to_string(),
                "--strictPort".to_string(),
            ],
        ),
        DevTool::Next => with_cli_args(
            &base,
            &[
                "-H".to_string(),
                bind_host.to_string(),
                "-p".to_string(),
                port.to_string(),
            ],
        ),
        DevTool::Other => base,
    };
    Ok((command, tool))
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
    text[text.ceil_char_boundary(start)..].trim().to_string()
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
                format!("El servidor de desarrollo terminó antes de arrancar ({status})."),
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
    if let (Some(port), Some(device)) = (session.port, session.device.as_deref()) {
        if let Some(adb) = adb_path() {
            let mapping = format!("tcp:{port}");
            let _ = exec_adb(
                &adb,
                &["-s", device, "reverse", "--remove", &mapping],
            );
        }
    }
    let _ = session.started_at;
}

fn capacitor_live_command(project: &Path, port: u16) -> AppResult<String> {
    let wrapper = if cfg!(windows) { "gradlew.bat" } else { "gradlew" };
    if !project.join("android").join(wrapper).is_file() {
        return Err(AppError::new(ErrorCode::Config, format!("Falta android/{wrapper} para compilar Live View.")));
    }
    let logs = project.join("MlaGIT/logs");
    std::fs::create_dir_all(&logs)?;
    std::fs::write(logs.join("capacitor-live.gradle"), include_str!("capacitor-live.gradle"))?;
    let gradle = if cfg!(windows) { r"call .\gradlew.bat" } else { "./gradlew" };
    // --no-daemon evita reutilizar un daemon de Gradle que MlaGIT pueda haber
    // matado junto con la sesion anterior (Job Object), lo que hacia fallar el
    // arranque con "Gradle build daemon disappeared unexpectedly".
    Ok(format!(
        "npx --no-install cap sync android && cd android && {gradle} --no-daemon --no-configuration-cache --console=plain --init-script ../MlaGIT/logs/capacitor-live.gradle -PmlagitPort={port} :app:mlagitLive"
    ))
}

/// Arranca el servidor web y abre la vista previa o la aplicación de desarrollo.
pub fn start(
    project_id: &str,
    project_path: &Path,
    info: &BuildInfo,
    serial: Option<&str>,
) -> AppResult<WirelessStatus> {
    if runner::status(project_id)?.running {
        return Err(AppError::new(
            ErrorCode::Config,
            "Detén la sesión de Testear del proyecto antes de abrir en el móvil.",
        ));
    }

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

    // Si había una sesión Wi-Fi, se detiene antes de arrancar otra.
    let previous = {
        let mut sessions = sessions_lock()?;
        sessions.remove(project_id)
    };
    if let Some(previous) = previous {
        cleanup_session(previous);
    }

    let wanted_serial = serial.map(str::trim).filter(|value| !value.is_empty());
    // En web o Capacitor, si no se pasa serial (None), arrancamos en modo QR LAN
    // para probar la UI directo desde la cámara de cualquier móvil sin necesitar ADB.
    let lan_qr_mode = wanted_serial.is_none() && (info.is_web || kind == "capacitor");
    let (adb_opt, device_serial): (Option<PathBuf>, Option<String>) = if lan_qr_mode {
        (None, None)
    } else if is_mobile {
        let adb = require_adb()?;
        let devices = list_devices(&adb);
        let target = match wanted_serial {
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
        let clean = validate_serial(&target.serial)?.to_string();
        (Some(adb), Some(clean))
    } else if let Some(wanted) = wanted_serial {
        let adb = require_adb()?;
        let devices = list_devices(&adb);
        let target = devices
            .into_iter()
            .find(|device| device.serial == wanted && device.state == "device")
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::Config,
                    "El móvil seleccionado ya no está conectado por depuración inalámbrica.",
                )
            })?;
        let clean = validate_serial(&target.serial)?.to_string();
        (Some(adb), Some(clean))
    } else {
        (None, None)
    };

    let log_path = log_file_path(project_path);
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let started_at = chrono::Utc::now().to_rfc3339();
    {
        let mut log_file = std::fs::File::create(&log_path)?;
        let _ = writeln!(
            log_file,
            "[mlagit-wifi] device={} mode={kind} started={started_at}",
            device_serial.as_deref().unwrap_or("lan-qr")
        );
    }

    let mut dev: Option<ChildProc> = None;
    let mut app: Option<ChildProc> = None;
    let mut used_port: Option<u16> = None;
    let mut url: Option<String> = None;
    let mut lan_url: Option<String> = None;
    let mut detail = String::new();
    let mode: String;

    let outcome: AppResult<()> = (|| {
        if kind == "flutter" {
            let serial_str = device_serial.as_deref().unwrap_or("");
            let command = format!("flutter run -d {serial_str}");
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

        if kind == "capacitor" && !lan_qr_mode {
            let adb = adb_opt.as_deref().expect("adb requerido para capacitor");
            let serial_str = device_serial.as_deref().expect("serial requerido para capacitor");
            runner::ensure_dependencies(project_path, &info.environment)?;
            let preferred = default_dev_port(info);
            let port = match detect_dev_tool(project_path) {
                DevTool::Other => preferred,
                _ => ports::pick_free_port(Some(preferred))?,
            };
            let (command, _) = dev_server_command(project_path, info, port, "127.0.0.1")?;
            let env_vars = runner::build_env_vars(&info.environment, Some(port));
            dev = Some(spawn_logged(
                project_path,
                &command,
                &env_vars,
                &log_path,
                "dev",
            )?);
            wait_for_port(port, dev.as_mut().unwrap(), &log_path, Duration::from_secs(60))?;
            adb_reverse(adb, serial_str, port)?;
            used_port = Some(port);

            let cap_command = capacitor_live_command(project_path, port)?;
            let mut app_env = runner::build_env_vars(&info.environment, None);
            app_env.push(("MLAGIT_ADB".into(), adb.to_string_lossy().into_owned()));
            app_env.push(("MLAGIT_SERIAL".into(), serial_str.to_owned()));
            app = Some(spawn_logged(
                project_path,
                &cap_command,
                &app_env,
                &log_path,
                "app",
            )?);
            url = Some(format!("http://localhost:{port}"));
            detail = "Preparando Live View como una app independiente en el móvil…".to_string();
            return Ok(());
        }

        // Proyecto web: servidor en 0.0.0.0 para que funcione tanto por adb reverse como por QR LAN.
        runner::ensure_dependencies(project_path, &info.environment)?;
        let preferred = default_dev_port(info);
        let port = if info.environment.auto_port || kind == "capacitor" {
            ports::pick_free_port(Some(preferred))?
        } else {
            preferred
        };
        let (command, tool) = dev_server_command(project_path, info, port, "0.0.0.0")?;
        let effective_port = match tool {
            DevTool::Other => preferred,
            _ => port,
        };
        used_port = Some(effective_port);
        let env_vars = runner::build_env_vars(&info.environment, Some(effective_port));
        dev = Some(spawn_logged(
            project_path,
            &command,
            &env_vars,
            &log_path,
            "dev",
        )?);
        wait_for_port(
            effective_port,
            dev.as_mut().unwrap(),
            &log_path,
            Duration::from_secs(60),
        )?;

        let detected_lan = lan_ip().map(|ip| format!("http://{ip}:{effective_port}"));
        lan_url = detected_lan.clone();

        if let (Some(adb), Some(serial_str)) = (adb_opt.as_deref(), device_serial.as_deref()) {
            adb_reverse(adb, serial_str, effective_port)?;
            let phone_url = format!("http://localhost:{effective_port}");
            let opened = open_in_phone_browser(adb, serial_str, &phone_url);
            url = Some(phone_url.clone());
            detail = if opened {
                format!("Web abierta en el navegador del móvil: {phone_url}")
            } else {
                format!("Abre {phone_url} en el navegador del móvil.")
            };
        } else {
            let qr_url = detected_lan.ok_or_else(|| AppError::new(ErrorCode::Config, "Conecta el PC al Wi-Fi para generar el QR de la web."))?;
            url = Some(qr_url.clone());
            detail = format!("Escanea el QR o abre {qr_url} desde un móvil en el mismo Wi-Fi.");
        }
        Ok(())
    })();

    if let Err(error) = outcome {
        if let Some(process) = app.take() {
            kill_proc(process);
        }
        if let Some(process) = dev.take() {
            kill_proc(process);
        }
        if let (Some(port), Some(adb), Some(serial_str)) =
            (used_port, adb_opt.as_deref(), device_serial.as_deref())
        {
            let mapping = format!("tcp:{port}");
            let _ = exec_adb(adb, &["-s", serial_str, "reverse", "--remove", &mapping]);
        }
        return Err(error);
    }

    mode = if lan_qr_mode {
        "web-qr".to_string()
    } else if kind == "capacitor" {
        "capacitor".to_string()
    } else if kind == "flutter" {
        "flutter".to_string()
    } else if device_serial.is_some() {
        "web".to_string()
    } else {
        "web-qr".to_string()
    };

    let session = WirelessSession {
        mode,
        device: device_serial,
        url,
        lan_url,
        port: used_port,
        log_path,
        detail,
        dev,
        app,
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
    fn only_clears_offline_transports_on_the_selected_phone() {
        let devices = parse_devices("192.168.3.107:34031 offline\n192.168.3.107:38535 offline\n192.168.3.107:33333 device\n192.168.3.108:34031 offline\nUSB123 offline");
        assert_eq!(devices.iter().filter(|d| offline_on_host(d, "192.168.3.107")).count(), 2);
        assert!(online_at_host(&devices, "192.168.3.107"));
        assert!(!online_at_host(&devices, "192.168.3.108"));
        let (pairing, connections) = parse_mdns_services("p _adb-tls-pairing._tcp 192.168.3.107:34031\nc _adb-tls-connect._tcp 192.168.3.107:38535");
        assert!(advertised(&pairing, "192.168.3.107", 34031));
        assert!(!advertised(&connections, "192.168.3.107", 34031));
    }

    #[test]
    fn capacitor_live_uses_the_project_wrapper_and_separate_debug_task() {
        let dir = tempfile::tempdir().unwrap();
        assert!(capacitor_live_command(dir.path(), 5173).is_err());
        std::fs::create_dir(dir.path().join("android")).unwrap();
        for file in ["android/gradlew.bat", "android/gradlew"] {
            std::fs::write(dir.path().join(file), "").unwrap();
        }
        let command = capacitor_live_command(dir.path(), 5181).unwrap();
        assert!(command.contains("cap sync android && cd android"));
        assert!(command.contains("--no-daemon"));
        assert!(command.contains("-PmlagitPort=5181 :app:mlagitLive"));
        assert!(dir.path().join("MlaGIT/logs/capacitor-live.gradle").is_file());
        #[cfg(windows)]
        assert!(command.contains(r"call .\gradlew.bat"));
    }

    #[test]
    fn verifies_the_paired_phone_by_mdns_or_endpoint() {
        let devices = parse_devices("adb-phone-123._adb-tls-connect._tcp device\n192.168.3.50:41235 offline\nusb123 device");
        assert!(devices[0].wireless);
        assert!(is_online(&devices, "", Some("adb-phone-123")));
        assert!(!is_online(&devices, "192.168.3.50:41235", Some("adb-other")));
        assert_eq!(endpoint("fe80::1", 32100), "[fe80::1]:32100");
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
        env.commands.dev = Some("npx cap run android".to_string());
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
            targets: None,
        };
        let (command, _) = dev_server_command(dir.path(), &info, 5173, "127.0.0.1").unwrap();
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
        next_info.kind = "next".to_string();
        next_info.environment = env;
        let (command, _) = dev_server_command(dir.path(), &next_info, 3000, "0.0.0.0").unwrap();
        assert_eq!(command, "npm run dev -- -H 0.0.0.0 -p 3000");
    }

    #[test]
    fn formats_android_adb_qr_payload() {
        assert_eq!(
            build_adb_qr_payload("studio-abc1234567", "pass98765432"),
            "WIFI:T:ADB;S:studio-abc1234567;P:pass98765432;;"
        );
    }

    #[test]
    fn prefers_ipv4_when_matching_mdns_qr_service() {
        let services = vec![
            MdnsService {
                name: "studio-abc1234567".to_string(),
                service: "_adb-tls-pairing._tcp".to_string(),
                address: "fe80::1".to_string(),
                port: 37123,
            },
            MdnsService {
                name: "studio-abc1234567".to_string(),
                service: "_adb-tls-pairing._tcp".to_string(),
                address: "192.168.3.50".to_string(),
                port: 37123,
            },
        ];
        let found = find_mdns_pairing(&services, "studio-abc1234567").unwrap();
        assert_eq!(found.address, "192.168.3.50");
    }
}
