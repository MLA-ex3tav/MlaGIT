use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use hmac::Hmac;
use pbkdf2::pbkdf2;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use uuid::Uuid;

use crate::db::{now_iso, Db};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::secrets::SecretStore;

pub const VAULT_MASTER_KEY: &str = "vault/master-key";
const VAULT_UNLOCK_HASH_SETTING: &str = "vault.unlock_hash";
const MAX_VAULT_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_SCAN_DEPTH: usize = 5;
const PBKDF2_ITERATIONS: u32 = 200_000;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".vercel",
    ".netlify",
    ".wrangler",
    ".gradle",
    "out",
    "coverage",
    "__pycache__",
    ".venv",
    "venv",
    "vendor",
    "Pods",
    "DerivedData",
    ".idea",
    ".vscode",
];

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct VaultEntry {
    pub id: String,
    pub rel_path: String,
    pub category: String,
    pub size_bytes: u32,
    pub backed_up_at: String,
    pub auto_detected: bool,
    /// `"synced"` | `"modified"` | `"missing_local"`
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct VaultSyncResult {
    pub entries: Vec<VaultEntry>,
    pub added: u32,
    pub updated: u32,
    pub unchanged: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct VaultRestoreResult {
    pub restored: Vec<String>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct VaultExportResult {
    pub path: String,
    pub files_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct VaultRevealedEntry {
    pub id: String,
    pub rel_path: String,
    pub is_text: bool,
    pub text_content: Option<String>,
    pub size_bytes: u32,
}

#[derive(Debug, Clone)]
struct StoredRow {
    id: String,
    rel_path: String,
    category: String,
    blob_name: String,
    sha256: String,
    size_bytes: u32,
    auto_detected: bool,
    backed_up_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportEnvelope {
    version: u32,
    kdf: String,
    iterations: u32,
    salt: String,
    nonce: String,
    ciphertext: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportPayload {
    project_name: String,
    exported_at: String,
    files: Vec<ExportFile>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportFile {
    rel_path: String,
    category: String,
    auto_detected: bool,
    content_base64: String,
}

pub struct VaultService<'a> {
    db: &'a Db,
    secrets: &'a dyn SecretStore,
    vault_root: PathBuf,
}

impl<'a> VaultService<'a> {
    pub fn new(db: &'a Db, secrets: &'a dyn SecretStore, vault_root: PathBuf) -> Self {
        Self {
            db,
            secrets,
            vault_root,
        }
    }

    pub fn list(&self, project_id: &str, project_root: &Path) -> AppResult<Vec<VaultEntry>> {
        let rows = self.load_rows(project_id)?;
        Ok(rows
            .into_iter()
            .map(|row| to_entry(row, project_root))
            .collect())
    }

    /// Scans the project for sensitive files and encrypts any new or modified
    /// ones into the local vault. Also re-syncs previously added custom files
    /// if they changed on disk.
    pub fn sync(&self, project_id: &str, project_root: &Path) -> AppResult<VaultSyncResult> {
        if !project_root.is_dir() {
            let entries = self.list(project_id, project_root)?;
            return Ok(VaultSyncResult {
                entries,
                added: 0,
                updated: 0,
                unchanged: 0,
            });
        }

        let existing = self.load_rows(project_id)?;
        let mut candidates = discover_sensitive_files(project_root);
        let mut seen: HashSet<String> = candidates.iter().map(|(rel, _)| rel.clone()).collect();

        // Keep custom-added files synced when they change on disk.
        for row in &existing {
            if !row.auto_detected && seen.insert(row.rel_path.clone()) {
                let full = project_root.join(&row.rel_path);
                if full.is_file() {
                    candidates.push((row.rel_path.clone(), row.category.clone()));
                }
            }
        }

        let mut added = 0u32;
        let mut updated = 0u32;
        let mut unchanged = 0u32;
        let mut master_key: Option<[u8; 32]> = None;

        for (rel_path, category) in candidates {
            let full_path = project_root.join(&rel_path);
            let meta = match std::fs::metadata(&full_path) {
                Ok(m) if m.is_file() && m.len() <= MAX_VAULT_FILE_BYTES => m,
                _ => continue,
            };
            let plaintext = match std::fs::read(&full_path) {
                Ok(bytes) => bytes,
                Err(_) => continue,
            };
            let digest = sha256_hex(&plaintext);

            if let Some(prev) = existing.iter().find(|r| r.rel_path == rel_path) {
                if prev.sha256 == digest && self.blob_path(project_id, &prev.blob_name).is_file() {
                    unchanged += 1;
                    continue;
                }
                let key = match master_key {
                    Some(k) => k,
                    None => {
                        let k = self.get_or_create_master_key()?;
                        master_key = Some(k);
                        k
                    }
                };
                self.write_blob(project_id, &prev.blob_name, &key, &plaintext)?;
                let now = now_iso();
                let size = meta.len() as i64;
                self.db.with(|conn| {
                    conn.execute(
                        "UPDATE vault_entries
                         SET sha256 = ?1, size_bytes = ?2, backed_up_at = ?3
                         WHERE id = ?4",
                        rusqlite::params![digest, size, now, prev.id],
                    )?;
                    Ok(())
                })?;
                updated += 1;
            } else {
                let key = match master_key {
                    Some(k) => k,
                    None => {
                        let k = self.get_or_create_master_key()?;
                        master_key = Some(k);
                        k
                    }
                };
                let id = Uuid::new_v4().to_string();
                let blob_name = format!("{}.enc", sha256_hex(rel_path.as_bytes()));
                self.write_blob(project_id, &blob_name, &key, &plaintext)?;
                let now = now_iso();
                let size = meta.len() as i64;
                self.db.with(|conn| {
                    conn.execute(
                        "INSERT INTO vault_entries
                         (id, project_id, rel_path, category, blob_name, sha256, size_bytes, auto_detected, backed_up_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)",
                        rusqlite::params![
                            id,
                            project_id,
                            rel_path,
                            category,
                            blob_name,
                            digest,
                            size,
                            now
                        ],
                    )?;
                    Ok(())
                })?;
                added += 1;
            }
        }

        let entries = self.list(project_id, project_root)?;
        Ok(VaultSyncResult {
            entries,
            added,
            updated,
            unchanged,
        })
    }

    /// Manually adds a specific file inside `project_root` to the vault.
    pub fn add_file(
        &self,
        project_id: &str,
        project_root: &Path,
        file_path: &Path,
    ) -> AppResult<VaultEntry> {
        let canonical_root = dunce::canonicalize(project_root).map_err(|err| {
            AppError::new(ErrorCode::Config, "no se pudo resolver la carpeta del proyecto")
                .with_details(err.to_string())
        })?;
        let canonical_file = dunce::canonicalize(file_path).map_err(|err| {
            AppError::new(ErrorCode::Config, "el archivo seleccionado no existe")
                .with_details(err.to_string())
        })?;
        let rel = canonical_file.strip_prefix(&canonical_root).map_err(|_| {
            AppError::new(
                ErrorCode::Config,
                "el archivo debe estar dentro de la carpeta del proyecto",
            )
        })?;
        let rel_path = normalize_rel_path(rel)?;
        let meta = std::fs::metadata(&canonical_file)?;
        if !meta.is_file() {
            return Err(AppError::new(
                ErrorCode::Config,
                "selecciona un archivo, no una carpeta",
            ));
        }
        if meta.len() > MAX_VAULT_FILE_BYTES {
            return Err(AppError::new(
                ErrorCode::Config,
                "el archivo supera el límite de 5 MB de la bóveda",
            ));
        }

        let plaintext = std::fs::read(&canonical_file)?;
        let digest = sha256_hex(&plaintext);
        let key = self.get_or_create_master_key()?;
        let blob_name = format!("{}.enc", sha256_hex(rel_path.as_bytes()));
        self.write_blob(project_id, &blob_name, &key, &plaintext)?;

        let category = classify_file(Path::new(&rel_path))
            .unwrap_or("custom")
            .to_string();
        let now = now_iso();
        let size = plaintext.len() as i64;

        let existing = self
            .load_rows(project_id)?
            .into_iter()
            .find(|r| r.rel_path == rel_path);

        let id = if let Some(prev) = existing {
            self.db.with(|conn| {
                conn.execute(
                    "UPDATE vault_entries
                     SET sha256 = ?1, size_bytes = ?2, backed_up_at = ?3
                     WHERE id = ?4",
                    rusqlite::params![digest, size, now, prev.id],
                )?;
                Ok(())
            })?;
            prev.id
        } else {
            let new_id = Uuid::new_v4().to_string();
            self.db.with(|conn| {
                conn.execute(
                    "INSERT INTO vault_entries
                     (id, project_id, rel_path, category, blob_name, sha256, size_bytes, auto_detected, backed_up_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)",
                    rusqlite::params![
                        new_id,
                        project_id,
                        rel_path,
                        category,
                        blob_name,
                        digest,
                        size,
                        now
                    ],
                )?;
                Ok(())
            })?;
            new_id
        };

        Ok(VaultEntry {
            id,
            rel_path,
            category,
            size_bytes: plaintext.len() as u32,
            backed_up_at: now,
            auto_detected: false,
            status: "synced".to_string(),
        })
    }

    /// Restores one entry (if `entry_id` is `Some`) or all entries (`None`) back
    /// into `project_root`.
    pub fn restore(
        &self,
        project_id: &str,
        project_root: &Path,
        entry_id: Option<&str>,
    ) -> AppResult<VaultRestoreResult> {
        if !project_root.is_dir() {
            return Err(AppError::new(
                ErrorCode::Config,
                "la carpeta del proyecto no existe",
            ));
        }

        let rows = self.load_rows(project_id)?;
        let targets: Vec<StoredRow> = match entry_id {
            Some(id) => rows.into_iter().filter(|r| r.id == id).collect(),
            None => rows,
        };

        if targets.is_empty() {
            return Ok(VaultRestoreResult {
                restored: Vec::new(),
                skipped: Vec::new(),
            });
        }

        let key = self.get_master_key()?;
        let mut restored = Vec::new();
        let mut skipped = Vec::new();

        for row in targets {
            let dest = safe_join(project_root, &row.rel_path)?;
            let blob_path = self.blob_path(project_id, &row.blob_name);
            if !blob_path.is_file() {
                skipped.push(row.rel_path);
                continue;
            }
            let encrypted = std::fs::read(&blob_path)?;
            let plaintext = decrypt_bytes(&key, &encrypted)?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&dest, &plaintext)?;
            restored.push(row.rel_path);
        }

        Ok(VaultRestoreResult { restored, skipped })
    }

    pub fn remove_entry(&self, project_id: &str, entry_id: &str) -> AppResult<()> {
        let rows = self.load_rows(project_id)?;
        if let Some(row) = rows.into_iter().find(|r| r.id == entry_id) {
            let blob = self.blob_path(project_id, &row.blob_name);
            let _ = std::fs::remove_file(blob);
            self.db.with(|conn| {
                conn.execute(
                    "DELETE FROM vault_entries WHERE id = ?1 AND project_id = ?2",
                    rusqlite::params![entry_id, project_id],
                )?;
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Exports all vaulted files for a project into a portable password-encrypted
    /// `.mlavault` file.
    pub fn export_encrypted(
        &self,
        project_id: &str,
        project_name: &str,
        dest_path: &Path,
        password: &str,
    ) -> AppResult<VaultExportResult> {
        if password.trim().len() < 6 {
            return Err(AppError::new(
                ErrorCode::Config,
                "usa una contraseña de al menos 6 caracteres para el respaldo",
            ));
        }

        let rows = self.load_rows(project_id)?;
        if rows.is_empty() {
            return Err(AppError::new(
                ErrorCode::Config,
                "la bóveda de este proyecto está vacía",
            ));
        }

        let master_key = self.get_master_key()?;
        let mut files = Vec::with_capacity(rows.len());
        for row in rows {
            let blob_path = self.blob_path(project_id, &row.blob_name);
            if !blob_path.is_file() {
                continue;
            }
            let encrypted = std::fs::read(&blob_path)?;
            let plaintext = decrypt_bytes(&master_key, &encrypted)?;
            files.push(ExportFile {
                rel_path: row.rel_path,
                category: row.category,
                auto_detected: row.auto_detected,
                content_base64: BASE64.encode(&plaintext),
            });
        }

        let payload = ExportPayload {
            project_name: project_name.to_string(),
            exported_at: now_iso(),
            files,
        };
        let payload_json = serde_json::to_vec(&payload)?;

        let mut salt = [0u8; 16];
        let mut nonce_bytes = [0u8; 12];
        OsRng.fill_bytes(&mut salt);
        OsRng.fill_bytes(&mut nonce_bytes);

        let mut derived_key = [0u8; 32];
        pbkdf2::<Hmac<Sha256>>(password.as_bytes(), &salt, PBKDF2_ITERATIONS, &mut derived_key)
            .map_err(|err| {
                AppError::new(ErrorCode::Internal, "no se pudo derivar la clave de cifrado")
                    .with_details(err.to_string())
            })?;

        let cipher = Aes256Gcm::new_from_slice(&derived_key).map_err(|err| {
            AppError::new(ErrorCode::Internal, "error inicializando el cifrado")
                .with_details(err.to_string())
        })?;
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), payload_json.as_ref())
            .map_err(|err| {
                AppError::new(ErrorCode::Internal, "no se pudo cifrar el respaldo")
                    .with_details(err.to_string())
            })?;

        let envelope = ExportEnvelope {
            version: 1,
            kdf: "pbkdf2-sha256".to_string(),
            iterations: PBKDF2_ITERATIONS,
            salt: BASE64.encode(salt),
            nonce: BASE64.encode(nonce_bytes),
            ciphertext: BASE64.encode(ciphertext),
        };

        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let encoded = serde_json::to_vec_pretty(&envelope)?;
        std::fs::write(dest_path, encoded)?;

        Ok(VaultExportResult {
            path: dest_path.to_string_lossy().into_owned(),
            files_count: payload.files.len() as u32,
        })
    }

    /// Imports a `.mlavault` archive into the project's local vault and
    /// optionally restores the files directly to `project_root`.
    pub fn import_encrypted(
        &self,
        project_id: &str,
        project_root: &Path,
        source_path: &Path,
        password: &str,
        restore_to_project: bool,
    ) -> AppResult<VaultSyncResult> {
        let raw = std::fs::read(source_path).map_err(|err| {
            AppError::new(ErrorCode::Config, "no se pudo leer el archivo de respaldo")
                .with_details(err.to_string())
        })?;
        let envelope: ExportEnvelope = serde_json::from_slice(&raw).map_err(|_| {
            AppError::new(
                ErrorCode::Config,
                "el archivo no es un respaldo .mlavault válido",
            )
        })?;
        if envelope.version != 1 {
            return Err(AppError::new(
                ErrorCode::Config,
                "versión de respaldo no soportada",
            ));
        }

        let salt = BASE64
            .decode(&envelope.salt)
            .map_err(|_| AppError::new(ErrorCode::Config, "respaldo corrupto (salt)"))?;
        let nonce_bytes = BASE64
            .decode(&envelope.nonce)
            .map_err(|_| AppError::new(ErrorCode::Config, "respaldo corrupto (nonce)"))?;
        let ciphertext = BASE64
            .decode(&envelope.ciphertext)
            .map_err(|_| AppError::new(ErrorCode::Config, "respaldo corrupto"))?;

        if nonce_bytes.len() != 12 {
            return Err(AppError::new(
                ErrorCode::Config,
                "respaldo corrupto (nonce inválido)",
            ));
        }

        let mut derived_key = [0u8; 32];
        pbkdf2::<Hmac<Sha256>>(
            password.as_bytes(),
            &salt,
            envelope.iterations.max(10_000),
            &mut derived_key,
        )
        .map_err(|err| {
            AppError::new(ErrorCode::Internal, "no se pudo derivar la clave")
                .with_details(err.to_string())
        })?;

        let cipher = Aes256Gcm::new_from_slice(&derived_key).map_err(|err| {
            AppError::new(ErrorCode::Internal, "error inicializando el descifrado")
                .with_details(err.to_string())
        })?;
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
            .map_err(|_| {
                AppError::new(
                    ErrorCode::AuthInvalid,
                    "contraseña incorrecta o archivo de respaldo dañado",
                )
            })?;

        let payload: ExportPayload = serde_json::from_slice(&plaintext).map_err(|_| {
            AppError::new(
                ErrorCode::Config,
                "el contenido del respaldo no es válido",
            )
        })?;

        let master_key = self.get_or_create_master_key()?;
        let existing = self.load_rows(project_id)?;
        let mut added = 0u32;
        let mut updated = 0u32;
        let mut unchanged = 0u32;

        for file in payload.files {
            let rel_path = normalize_rel_path(Path::new(&file.rel_path))?;
            let bytes = BASE64.decode(&file.content_base64).map_err(|_| {
                AppError::new(ErrorCode::Config, "contenido base64 inválido en el respaldo")
            })?;
            let digest = sha256_hex(&bytes);
            let blob_name = format!("{}.enc", sha256_hex(rel_path.as_bytes()));
            let now = now_iso();
            let size = bytes.len() as i64;

            if let Some(prev) = existing.iter().find(|r| r.rel_path == rel_path) {
                if prev.sha256 == digest && self.blob_path(project_id, &prev.blob_name).is_file() {
                    unchanged += 1;
                } else {
                    self.write_blob(project_id, &prev.blob_name, &master_key, &bytes)?;
                    self.db.with(|conn| {
                        conn.execute(
                            "UPDATE vault_entries
                             SET sha256 = ?1, size_bytes = ?2, backed_up_at = ?3
                             WHERE id = ?4",
                            rusqlite::params![digest, size, now, prev.id],
                        )?;
                        Ok(())
                    })?;
                    updated += 1;
                }
            } else {
                let id = Uuid::new_v4().to_string();
                self.write_blob(project_id, &blob_name, &master_key, &bytes)?;
                self.db.with(|conn| {
                    conn.execute(
                        "INSERT INTO vault_entries
                         (id, project_id, rel_path, category, blob_name, sha256, size_bytes, auto_detected, backed_up_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        rusqlite::params![
                            id,
                            project_id,
                            rel_path,
                            file.category,
                            blob_name,
                            digest,
                            size,
                            if file.auto_detected { 1 } else { 0 },
                            now
                        ],
                    )?;
                    Ok(())
                })?;
                added += 1;
            }

            if restore_to_project && project_root.is_dir() {
                let dest = safe_join(project_root, &rel_path)?;
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&dest, &bytes)?;
            }
        }

        let entries = self.list(project_id, project_root)?;
        Ok(VaultSyncResult {
            entries,
            added,
            updated,
            unchanged,
        })
    }

    pub fn has_passphrase(&self) -> AppResult<bool> {
        let raw = self.db.with(|conn| {
            crate::db::queries::get_setting(conn, VAULT_UNLOCK_HASH_SETTING)
        })?;
        Ok(raw.is_some())
    }

    pub fn set_passphrase(
        &self,
        current_passphrase: Option<&str>,
        new_passphrase: &str,
    ) -> AppResult<()> {
        if new_passphrase.trim().len() < 4 {
            return Err(AppError::new(
                ErrorCode::Config,
                "la clave de la bóveda debe tener al menos 4 caracteres",
            ));
        }

        if self.has_passphrase()? {
            let current = current_passphrase.ok_or_else(|| {
                AppError::new(
                    ErrorCode::AuthInvalid,
                    "introduce tu clave actual de la bóveda",
                )
            })?;
            self.verify_passphrase(current)?;
        }

        let encoded = hash_passphrase(new_passphrase)?;
        self.db.with(|conn| {
            crate::db::queries::set_setting(conn, VAULT_UNLOCK_HASH_SETTING, &encoded)
        })?;
        Ok(())
    }

    pub fn verify_passphrase(&self, passphrase: &str) -> AppResult<()> {
        let stored = self
            .db
            .with(|conn| crate::db::queries::get_setting(conn, VAULT_UNLOCK_HASH_SETTING))?
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::AuthMissing,
                    "todavía no has creado una clave de desbloqueo para la bóveda",
                )
            })?;

        if !check_passphrase(passphrase, &stored)? {
            return Err(AppError::new(
                ErrorCode::AuthInvalid,
                "clave de bóveda incorrecta",
            ));
        }
        Ok(())
    }

    pub fn reveal_entry(
        &self,
        project_id: &str,
        entry_id: &str,
        passphrase: &str,
    ) -> AppResult<VaultRevealedEntry> {
        self.verify_passphrase(passphrase)?;
        let (row, plaintext) = self.read_decrypted_entry(project_id, entry_id)?;
        let size_bytes = plaintext.len() as u32;
        match String::from_utf8(plaintext) {
            Ok(text) => Ok(VaultRevealedEntry {
                id: row.id,
                rel_path: row.rel_path,
                is_text: true,
                text_content: Some(text),
                size_bytes,
            }),
            Err(_) => Ok(VaultRevealedEntry {
                id: row.id,
                rel_path: row.rel_path,
                is_text: false,
                text_content: None,
                size_bytes,
            }),
        }
    }

    pub fn save_plain_entry(
        &self,
        project_id: &str,
        entry_id: &str,
        dest_path: &Path,
        passphrase: &str,
    ) -> AppResult<String> {
        self.verify_passphrase(passphrase)?;
        let (_, plaintext) = self.read_decrypted_entry(project_id, entry_id)?;
        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(dest_path, &plaintext)?;
        Ok(dest_path.to_string_lossy().into_owned())
    }

    pub fn export_plain_folder(
        &self,
        project_id: &str,
        dest_dir: &Path,
        passphrase: &str,
    ) -> AppResult<VaultRestoreResult> {
        self.verify_passphrase(passphrase)?;
        std::fs::create_dir_all(dest_dir)?;
        self.restore(project_id, dest_dir, None)
    }

    fn read_decrypted_entry(
        &self,
        project_id: &str,
        entry_id: &str,
    ) -> AppResult<(StoredRow, Vec<u8>)> {
        let rows = self.load_rows(project_id)?;
        let row = rows
            .into_iter()
            .find(|r| r.id == entry_id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "archivo no encontrado en la bóveda"))?;
        let blob_path = self.blob_path(project_id, &row.blob_name);
        if !blob_path.is_file() {
            return Err(AppError::new(
                ErrorCode::NotFound,
                "el respaldo cifrado de este archivo no está disponible",
            ));
        }
        let key = self.get_master_key()?;
        let encrypted = std::fs::read(&blob_path)?;
        let plaintext = decrypt_bytes(&key, &encrypted)?;
        Ok((row, plaintext))
    }

    fn load_rows(&self, project_id: &str) -> AppResult<Vec<StoredRow>> {
        self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, rel_path, category, blob_name, sha256, size_bytes, auto_detected, backed_up_at
                 FROM vault_entries
                 WHERE project_id = ?1
                 ORDER BY category ASC, rel_path ASC",
            )?;
            let mapped = stmt.query_map([project_id], |row| {
                Ok(StoredRow {
                    id: row.get(0)?,
                    rel_path: row.get(1)?,
                    category: row.get(2)?,
                    blob_name: row.get(3)?,
                    sha256: row.get(4)?,
                    size_bytes: row.get::<_, i64>(5)?.max(0) as u32,
                    auto_detected: row.get::<_, i64>(6)? != 0,
                    backed_up_at: row.get(7)?,
                })
            })?;
            let mut out = Vec::new();
            for item in mapped {
                out.push(item?);
            }
            Ok(out)
        })
    }

    fn blob_path(&self, project_id: &str, blob_name: &str) -> PathBuf {
        self.vault_root.join(project_id).join(blob_name)
    }

    fn write_blob(
        &self,
        project_id: &str,
        blob_name: &str,
        key: &[u8; 32],
        plaintext: &[u8],
    ) -> AppResult<()> {
        let encrypted = encrypt_bytes(key, plaintext)?;
        let path = self.blob_path(project_id, blob_name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, encrypted)?;
        Ok(())
    }

    fn get_or_create_master_key(&self) -> AppResult<[u8; 32]> {
        if let Some(raw) = self.secrets.get(VAULT_MASTER_KEY)? {
            return decode_master_key(&raw);
        }
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        self.secrets.set(VAULT_MASTER_KEY, &BASE64.encode(key))?;
        Ok(key)
    }

    fn get_master_key(&self) -> AppResult<[u8; 32]> {
        let raw = self.secrets.get(VAULT_MASTER_KEY)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::AuthInvalid,
                "no se encontró la clave maestra de la bóveda en el keychain",
            )
        })?;
        decode_master_key(&raw)
    }
}

fn hash_passphrase(passphrase: &str) -> AppResult<String> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let mut derived = [0u8; 32];
    pbkdf2::<Hmac<Sha256>>(passphrase.as_bytes(), &salt, PBKDF2_ITERATIONS, &mut derived)
        .map_err(|err| {
            AppError::new(ErrorCode::Internal, "no se pudo proteger la clave")
                .with_details(err.to_string())
        })?;
    Ok(format!(
        "pbkdf2-sha256${}${}${}",
        PBKDF2_ITERATIONS,
        BASE64.encode(salt),
        BASE64.encode(derived)
    ))
}

fn check_passphrase(passphrase: &str, stored: &str) -> AppResult<bool> {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 4 || parts[0] != "pbkdf2-sha256" {
        return Err(AppError::new(
            ErrorCode::Internal,
            "formato de clave de bóveda inválido",
        ));
    }
    let iterations: u32 = parts[1].parse().map_err(|_| {
        AppError::new(ErrorCode::Internal, "iteraciones de clave inválidas")
    })?;
    let salt = BASE64
        .decode(parts[2])
        .map_err(|_| AppError::new(ErrorCode::Internal, "salt de clave inválida"))?;
    let expected = BASE64
        .decode(parts[3])
        .map_err(|_| AppError::new(ErrorCode::Internal, "hash de clave inválido"))?;

    let mut derived = vec![0u8; expected.len()];
    pbkdf2::<Hmac<Sha256>>(passphrase.as_bytes(), &salt, iterations.max(10_000), &mut derived)
        .map_err(|err| {
            AppError::new(ErrorCode::Internal, "error verificando la clave")
                .with_details(err.to_string())
        })?;

    // Constant-time comparison
    if derived.len() != expected.len() {
        return Ok(false);
    }
    let mut diff = 0u8;
    for (a, b) in derived.iter().zip(expected.iter()) {
        diff |= a ^ b;
    }
    Ok(diff == 0)
}

fn decode_master_key(raw: &str) -> AppResult<[u8; 32]> {
    let bytes = BASE64.decode(raw.trim()).map_err(|_| {
        AppError::new(
            ErrorCode::Internal,
            "la clave maestra de la bóveda en el keychain es inválida",
        )
    })?;
    bytes.try_into().map_err(|_| {
        AppError::new(
            ErrorCode::Internal,
            "la longitud de la clave maestra de la bóveda es inválida",
        )
    })
}

fn encrypt_bytes(key: &[u8; 32], plaintext: &[u8]) -> AppResult<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|err| {
        AppError::new(ErrorCode::Internal, "no se pudo inicializar el cifrado")
            .with_details(err.to_string())
    })?;
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
        .map_err(|err| {
            AppError::new(ErrorCode::Internal, "no se pudo cifrar el archivo")
                .with_details(err.to_string())
        })?;
    let mut out = Vec::with_capacity(12 + ciphertext.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn decrypt_bytes(key: &[u8; 32], data: &[u8]) -> AppResult<Vec<u8>> {
    if data.len() < 12 {
        return Err(AppError::new(
            ErrorCode::Internal,
            "el archivo cifrado de la bóveda está dañado",
        ));
    }
    let (nonce_bytes, ciphertext) = data.split_at(12);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|err| {
        AppError::new(ErrorCode::Internal, "no se pudo inicializar el descifrado")
            .with_details(err.to_string())
    })?;
    cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
        .map_err(|_| {
            AppError::new(
                ErrorCode::AuthInvalid,
                "no se pudo descifrar el archivo de la bóveda",
            )
        })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn normalize_rel_path(rel: &Path) -> AppResult<String> {
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(s) => {
                let text = s.to_string_lossy();
                if text.is_empty() {
                    continue;
                }
                parts.push(text.into_owned());
            }
            Component::CurDir => {}
            _ => {
                return Err(AppError::new(
                    ErrorCode::Config,
                    "ruta relativa inválida para la bóveda",
                ));
            }
        }
    }
    if parts.is_empty() {
        return Err(AppError::new(
            ErrorCode::Config,
            "ruta relativa vacía para la bóveda",
        ));
    }
    Ok(parts.join("/"))
}

fn safe_join(root: &Path, rel_path: &str) -> AppResult<PathBuf> {
    let normalized = normalize_rel_path(Path::new(rel_path))?;
    let mut dest = root.to_path_buf();
    for segment in normalized.split('/') {
        dest.push(segment);
    }
    Ok(dest)
}

fn to_entry(row: StoredRow, project_root: &Path) -> VaultEntry {
    let status = match safe_join(project_root, &row.rel_path) {
        Ok(local_path) if local_path.is_file() => match std::fs::read(&local_path) {
            Ok(bytes) if sha256_hex(&bytes) == row.sha256 => "synced",
            Ok(_) => "modified",
            Err(_) => "missing_local",
        },
        _ => "missing_local",
    };

    VaultEntry {
        id: row.id,
        rel_path: row.rel_path,
        category: row.category,
        size_bytes: row.size_bytes,
        backed_up_at: row.backed_up_at,
        auto_detected: row.auto_detected,
        status: status.to_string(),
    }
}

/// Walks `project_root` (up to `MAX_SCAN_DEPTH`) looking for sensitive files
/// that should be automatically backed up to the vault.
pub fn discover_sensitive_files(project_root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    walk_dir(project_root, project_root, 0, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn walk_dir(root: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, String)>) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();

        if file_type.is_dir() {
            if SKIP_DIRS.iter().any(|skip| skip.eq_ignore_ascii_case(&name_str)) {
                continue;
            }
            walk_dir(root, &path, depth + 1, out);
        } else if file_type.is_file() {
            if let Some(category) = classify_file(&path) {
                if let Ok(rel) = path.strip_prefix(root) {
                    if let Ok(norm) = normalize_rel_path(rel) {
                        out.push((norm, category.to_string()));
                    }
                }
            }
        }
    }
}

pub fn classify_file(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?;
    let lower = name.to_ascii_lowercase();

    // Environment files (exclude public templates/examples)
    if lower == ".env" || lower.starts_with(".env.") {
        if lower.contains("example")
            || lower.contains("sample")
            || lower.contains("template")
            || lower.ends_with(".dist")
        {
            return None;
        }
        return Some("env");
    }

    // Signing keys & keystores
    if lower == "keystore.properties"
        || lower == "key.properties"
        || lower == "signing.properties"
        || lower.ends_with(".keystore")
        || lower.ends_with(".jks")
        || lower.ends_with(".p12")
        || lower.ends_with(".pfx")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || lower.ends_with(".key.pub")
    {
        return Some("signing");
    }

    // Cloud / mobile service credentials
    if lower == "google-services.json"
        || lower == "googleservice-info.plist"
        || lower == "serviceaccountkey.json"
        || lower == "sentry.properties"
        || (lower.starts_with("firebase-adminsdk") && lower.ends_with(".json"))
        || (lower.starts_with("service-account") && lower.ends_with(".json"))
    {
        return Some("config");
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemoryStore;

    fn seed_project(db: &Db, id: &str, root: &Path) {
        db.with(|conn| {
            conn.execute(
                "INSERT INTO projects (id, name, path, created_at) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![id, "Demo", root.to_string_lossy().as_ref(), now_iso()],
            )?;
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn discovers_sensitive_files_and_skips_templates_and_node_modules() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        std::fs::write(root.join(".env"), "API_KEY=secret123").unwrap();
        std::fs::write(root.join(".env.local"), "DB_PASS=abc").unwrap();
        std::fs::write(root.join(".env.example"), "API_KEY=").unwrap();
        std::fs::create_dir_all(root.join("android/app")).unwrap();
        std::fs::write(root.join("android/app/release.keystore"), b"keystore-bytes").unwrap();
        std::fs::write(root.join("android/app/google-services.json"), "{}").unwrap();
        std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        std::fs::write(root.join("node_modules/pkg/.env"), "IGNORED=1").unwrap();

        let found = discover_sensitive_files(root);
        let rels: Vec<&str> = found.iter().map(|(r, _)| r.as_str()).collect();
        assert_eq!(
            rels,
            vec![
                ".env",
                ".env.local",
                "android/app/google-services.json",
                "android/app/release.keystore",
            ]
        );
    }

    #[test]
    fn syncs_encrypts_detects_missing_and_restores() {
        let project_dir = tempfile::tempdir().unwrap();
        let vault_dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let secrets = MemoryStore::default();
        seed_project(&db, "p1", project_dir.path());

        let env_path = project_dir.path().join(".env");
        let secret_content = b"STRIPE_SECRET=sk_live_very_secret_value\n";
        std::fs::write(&env_path, secret_content).unwrap();

        let svc = VaultService::new(&db, &secrets, vault_dir.path().to_path_buf());
        let first = svc.sync("p1", project_dir.path()).unwrap();
        assert_eq!(first.added, 1);
        assert_eq!(first.updated, 0);
        assert_eq!(first.entries.len(), 1);
        assert_eq!(first.entries[0].status, "synced");

        // Verify encrypted blob on disk does not contain plaintext.
        let blob_files: Vec<PathBuf> = std::fs::read_dir(vault_dir.path().join("p1"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        assert_eq!(blob_files.len(), 1);
        let raw_blob = std::fs::read(&blob_files[0]).unwrap();
        assert!(!raw_blob
            .windows(secret_content.len())
            .any(|w| w == secret_content));

        // Second sync without changes is a no-op.
        let second = svc.sync("p1", project_dir.path()).unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.updated, 0);
        assert_eq!(second.unchanged, 1);

        // Delete local file -> status becomes missing_local -> restore brings it back.
        std::fs::remove_file(&env_path).unwrap();
        let listed = svc.list("p1", project_dir.path()).unwrap();
        assert_eq!(listed[0].status, "missing_local");

        let restored = svc.restore("p1", project_dir.path(), None).unwrap();
        assert_eq!(restored.restored, vec![".env".to_string()]);
        assert_eq!(std::fs::read(&env_path).unwrap(), secret_content);

        let after = svc.list("p1", project_dir.path()).unwrap();
        assert_eq!(after[0].status, "synced");
    }

    #[test]
    fn exports_and_imports_encrypted_archive_with_password() {
        let project_a = tempfile::tempdir().unwrap();
        let project_b = tempfile::tempdir().unwrap();
        let vault_dir = tempfile::tempdir().unwrap();
        let export_dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let secrets = MemoryStore::default();
        seed_project(&db, "pa", project_a.path());
        seed_project(&db, "pb", project_b.path());

        std::fs::write(project_a.path().join(".env"), "TOKEN=abc123").unwrap();
        let svc = VaultService::new(&db, &secrets, vault_dir.path().to_path_buf());
        svc.sync("pa", project_a.path()).unwrap();

        let archive = export_dir.path().join("demo.mlavault");
        let exported = svc
            .export_encrypted("pa", "Demo", &archive, "mi-clave-segura")
            .unwrap();
        assert_eq!(exported.files_count, 1);

        // Wrong password must fail.
        let bad = svc.import_encrypted("pb", project_b.path(), &archive, "otra-clave", true);
        assert!(bad.is_err());

        // Correct password imports and restores to project B.
        let ok = svc
            .import_encrypted("pb", project_b.path(), &archive, "mi-clave-segura", true)
            .unwrap();
        assert_eq!(ok.added, 1);
        assert_eq!(
            std::fs::read_to_string(project_b.path().join(".env")).unwrap(),
            "TOKEN=abc123"
        );
    }

    #[test]
    fn passphrase_protects_plaintext_reveal_and_plain_folder_export() {
        let project_dir = tempfile::tempdir().unwrap();
        let vault_dir = tempfile::tempdir().unwrap();
        let plain_dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let secrets = MemoryStore::default();
        seed_project(&db, "p1", project_dir.path());

        std::fs::write(project_dir.path().join(".env"), "API_KEY=plain_value").unwrap();
        std::fs::write(project_dir.path().join("release.keystore"), [0xff, 0x00, 0xfe, 0x10]).unwrap();

        let svc = VaultService::new(&db, &secrets, vault_dir.path().to_path_buf());
        let synced = svc.sync("p1", project_dir.path()).unwrap();
        assert_eq!(synced.entries.len(), 2);
        assert!(!svc.has_passphrase().unwrap());

        let env_id = synced.entries.iter().find(|e| e.rel_path == ".env").unwrap().id.clone();
        let ks_id = synced.entries.iter().find(|e| e.rel_path == "release.keystore").unwrap().id.clone();

        // Cannot reveal before creating a passphrase.
        assert!(svc.reveal_entry("p1", &env_id, "1234").is_err());

        svc.set_passphrase(None, "mi-pin-seguro").unwrap();
        assert!(svc.has_passphrase().unwrap());

        // Wrong passphrase is rejected.
        assert!(svc.reveal_entry("p1", &env_id, "incorrecta").is_err());

        // Correct passphrase reveals UTF-8 text for .env and binary flag for .keystore.
        let env_plain = svc.reveal_entry("p1", &env_id, "mi-pin-seguro").unwrap();
        assert!(env_plain.is_text);
        assert_eq!(env_plain.text_content.as_deref(), Some("API_KEY=plain_value"));

        let ks_plain = svc.reveal_entry("p1", &ks_id, "mi-pin-seguro").unwrap();
        assert!(!ks_plain.is_text);
        assert!(ks_plain.text_content.is_none());

        // Plain folder export writes unencrypted files to target folder.
        let exported = svc
            .export_plain_folder("p1", plain_dir.path(), "mi-pin-seguro")
            .unwrap();
        assert_eq!(exported.restored.len(), 2);
        assert_eq!(
            std::fs::read_to_string(plain_dir.path().join(".env")).unwrap(),
            "API_KEY=plain_value"
        );
        assert_eq!(
            std::fs::read(plain_dir.path().join("release.keystore")).unwrap(),
            vec![0xff, 0x00, 0xfe, 0x10]
        );
    }
}
