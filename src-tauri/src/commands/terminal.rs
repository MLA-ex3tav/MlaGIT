use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use base64::Engine;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::commands::{AppState, blocking};
use crate::domain::error::{AppError, AppResult, ErrorCode};

pub const TERMINAL_OUTPUT_EVENT: &str = "terminal://output";
pub const TERMINAL_EXIT_EVENT: &str = "terminal://exit";
const MAX_BUFFER_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSessionInfo {
    /// Recent output encoded as base64, replayed when attaching to a session.
    pub buffer: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalOutputPayload {
    project_id: String,
    data: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalExitPayload {
    project_id: String,
}

struct TerminalSession {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    buffer: Arc<Mutex<Vec<u8>>>,
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[derive(Default)]
pub struct TerminalManager {
    sessions: Mutex<HashMap<String, TerminalSession>>,
}

impl TerminalManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(
        &self,
        app: &AppHandle,
        project_id: &str,
        cwd: &Path,
        cols: u16,
        rows: u16,
    ) -> AppResult<TerminalSessionInfo> {
        if !cwd.is_dir() {
            return Err(AppError::new(
                ErrorCode::NotFound,
                "la carpeta del proyecto no existe",
            ));
        }
        let size = PtySize {
            rows: rows.clamp(2, 200),
            cols: cols.clamp(10, 400),
            pixel_width: 0,
            pixel_height: 0,
        };

        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| AppError::new(ErrorCode::Internal, "no se pudo acceder a la terminal"))?;

        if let Some(session) = sessions.get(project_id) {
            let _ = session.master.resize(size);
            let buffer = session
                .buffer
                .lock()
                .map(|bytes| bytes.clone())
                .unwrap_or_default();
            return Ok(TerminalSessionInfo {
                buffer: base64::engine::general_purpose::STANDARD.encode(buffer),
            });
        }

        let pty_system = native_pty_system();
        let pair = pty_system.openpty(size).map_err(|error| {
            AppError::new(ErrorCode::Internal, "no se pudo crear la pseudo-terminal")
                .with_details(error.to_string())
        })?;

        let mut command = shell_command();
        command.cwd(cwd);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");

        let child = pair.slave.spawn_command(command).map_err(|error| {
            AppError::new(ErrorCode::Internal, "no se pudo iniciar la shell")
                .with_details(error.to_string())
        })?;
        drop(pair.slave);

        let reader = pair.master.try_clone_reader().map_err(|error| {
            AppError::new(ErrorCode::Internal, "no se pudo leer la terminal")
                .with_details(error.to_string())
        })?;
        let writer = pair.master.take_writer().map_err(|error| {
            AppError::new(ErrorCode::Internal, "no se pudo escribir en la terminal")
                .with_details(error.to_string())
        })?;

        let buffer = Arc::new(Mutex::new(Vec::new()));
        spawn_reader(
            app.clone(),
            project_id.to_string(),
            reader,
            Arc::clone(&buffer),
        );

        sessions.insert(
            project_id.to_string(),
            TerminalSession {
                master: pair.master,
                writer,
                child,
                buffer: Arc::clone(&buffer),
            },
        );

        Ok(TerminalSessionInfo {
            buffer: String::new(),
        })
    }

    pub fn write(&self, project_id: &str, data: &str) -> AppResult<()> {
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| AppError::new(ErrorCode::Internal, "no se pudo acceder a la terminal"))?;
        let session = sessions
            .get_mut(project_id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "la terminal no está abierta"))?;
        session
            .writer
            .write_all(data.as_bytes())
            .and_then(|_| session.writer.flush())
            .map_err(|error| {
                AppError::new(ErrorCode::Io, "no se pudo escribir en la terminal")
                    .with_details(error.to_string())
            })
    }

    pub fn resize(&self, project_id: &str, cols: u16, rows: u16) -> AppResult<()> {
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| AppError::new(ErrorCode::Internal, "no se pudo acceder a la terminal"))?;
        let Some(session) = sessions.get(project_id) else {
            return Ok(());
        };
        session
            .master
            .resize(PtySize {
                rows: rows.clamp(2, 200),
                cols: cols.clamp(10, 400),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| {
                AppError::new(ErrorCode::Internal, "no se pudo redimensionar la terminal")
                    .with_details(error.to_string())
            })
    }

    pub fn close(&self, project_id: &str) -> AppResult<()> {
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| AppError::new(ErrorCode::Internal, "no se pudo acceder a la terminal"))?;
        sessions.remove(project_id);
        Ok(())
    }
}

fn spawn_reader(
    app: AppHandle,
    project_id: String,
    mut reader: Box<dyn Read + Send>,
    buffer: Arc<Mutex<Vec<u8>>>,
) {
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let slice = &chunk[..count];
                    if let Ok(mut bytes) = buffer.lock() {
                        bytes.extend_from_slice(slice);
                        let overflow = bytes.len().saturating_sub(MAX_BUFFER_BYTES);
                        if overflow > 0 {
                            bytes.drain(..overflow);
                        }
                    }
                    let _ = app.emit(
                        TERMINAL_OUTPUT_EVENT,
                        TerminalOutputPayload {
                            project_id: project_id.clone(),
                            data: base64::engine::general_purpose::STANDARD.encode(slice),
                        },
                    );
                }
            }
        }
        let _ = app.emit(TERMINAL_EXIT_EVENT, TerminalExitPayload { project_id });
    });
}

fn shell_command() -> CommandBuilder {
    #[cfg(windows)]
    {
        let mut command = CommandBuilder::new("powershell.exe");
        command.arg("-NoLogo");
        command
    }
    #[cfg(not(windows))]
    {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
        let mut command = CommandBuilder::new(shell);
        command.arg("-l");
        command
    }
}

#[tauri::command]
#[specta::specta]
pub async fn terminal_open(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<TerminalSessionInfo> {
    let path = state.git_service().project(&project_id)?.path;
    let manager = Arc::clone(&state.terminals);
    let app_handle = app.clone();
    let id = project_id.clone();
    blocking(move || manager.open(&app_handle, &id, Path::new(&path), cols, rows)).await
}

#[tauri::command]
#[specta::specta]
pub fn terminal_write(
    state: State<'_, AppState>,
    project_id: String,
    data: String,
) -> AppResult<()> {
    state.terminals.write(&project_id, &data)
}

#[tauri::command]
#[specta::specta]
pub fn terminal_resize(
    state: State<'_, AppState>,
    project_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    state.terminals.resize(&project_id, cols, rows)
}

#[tauri::command]
#[specta::specta]
pub fn terminal_close(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    state.terminals.close(&project_id)
}
