use std::path::PathBuf;

use tauri::State;

use crate::commands::{blocking, AppState};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::projects::ProjectRepo;
use crate::vault::{
    VaultEntry, VaultExportResult, VaultRestoreResult, VaultRevealedEntry, VaultService,
    VaultSyncResult,
};

fn resolve_project(state: &AppState, project_id: &str) -> AppResult<(String, PathBuf)> {
    let repo = ProjectRepo::new(state.db.clone());
    let row = repo.find(project_id)?.ok_or_else(|| {
        AppError::new(ErrorCode::NotFound, "proyecto no encontrado")
    })?;
    Ok((row.name, PathBuf::from(row.path)))
}

#[tauri::command]
#[specta::specta]
pub async fn vault_list(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<VaultEntry>> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();
    let (_, project_root) = resolve_project(&state, &project_id)?;

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.list(&project_id, &project_root)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_sync(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<VaultSyncResult> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();
    let (_, project_root) = resolve_project(&state, &project_id)?;

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.sync(&project_id, &project_root)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_add_file(
    state: State<'_, AppState>,
    project_id: String,
    file_path: String,
) -> AppResult<VaultEntry> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();
    let (_, project_root) = resolve_project(&state, &project_id)?;

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.add_file(&project_id, &project_root, &PathBuf::from(file_path))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_restore(
    state: State<'_, AppState>,
    project_id: String,
    entry_id: Option<String>,
) -> AppResult<VaultRestoreResult> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();
    let (_, project_root) = resolve_project(&state, &project_id)?;

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.restore(&project_id, &project_root, entry_id.as_deref())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_remove_entry(
    state: State<'_, AppState>,
    project_id: String,
    entry_id: String,
) -> AppResult<()> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.remove_entry(&project_id, &entry_id)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_export(
    state: State<'_, AppState>,
    project_id: String,
    dest_path: String,
    password: String,
) -> AppResult<VaultExportResult> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();
    let (project_name, _) = resolve_project(&state, &project_id)?;

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.export_encrypted(&project_id, &project_name, &PathBuf::from(dest_path), &password)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_import(
    state: State<'_, AppState>,
    project_id: String,
    source_path: String,
    password: String,
    restore_to_project: bool,
) -> AppResult<VaultSyncResult> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();
    let (_, project_root) = resolve_project(&state, &project_id)?;

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.import_encrypted(
            &project_id,
            &project_root,
            &PathBuf::from(source_path),
            &password,
            restore_to_project,
        )
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_passphrase_status(state: State<'_, AppState>) -> AppResult<bool> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.has_passphrase()
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_set_passphrase(
    state: State<'_, AppState>,
    current_passphrase: Option<String>,
    new_passphrase: String,
) -> AppResult<()> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.set_passphrase(current_passphrase.as_deref(), &new_passphrase)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_reveal_entry(
    state: State<'_, AppState>,
    project_id: String,
    entry_id: String,
    passphrase: String,
) -> AppResult<VaultRevealedEntry> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.reveal_entry(&project_id, &entry_id, &passphrase)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_save_plain_entry(
    state: State<'_, AppState>,
    project_id: String,
    entry_id: String,
    dest_path: String,
    passphrase: String,
) -> AppResult<String> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.save_plain_entry(&project_id, &entry_id, &PathBuf::from(dest_path), &passphrase)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn vault_export_plain_folder(
    state: State<'_, AppState>,
    project_id: String,
    dest_dir: String,
    passphrase: String,
) -> AppResult<VaultRestoreResult> {
    let db = state.db.clone();
    let secrets = state.secrets.clone();
    let vault_dir = state.vault_dir.clone();

    blocking(move || {
        let svc = VaultService::new(&db, secrets.as_ref(), vault_dir);
        svc.export_plain_folder(&project_id, &PathBuf::from(dest_dir), &passphrase)
    })
    .await
}
