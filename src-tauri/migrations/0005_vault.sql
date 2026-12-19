-- Bóveda cifrada por proyecto: metadatos de archivos sensibles respaldados.
-- El contenido real se guarda cifrado con AES-256-GCM en app_data_dir/vault/<project_id>/.
CREATE TABLE IF NOT EXISTS vault_entries (
    id              TEXT PRIMARY KEY,
    project_id      TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    rel_path        TEXT NOT NULL,
    category        TEXT NOT NULL,
    blob_name       TEXT NOT NULL,
    sha256          TEXT NOT NULL,
    size_bytes      INTEGER NOT NULL,
    auto_detected   INTEGER NOT NULL DEFAULT 1,
    backed_up_at    TEXT NOT NULL,
    UNIQUE(project_id, rel_path)
);

CREATE INDEX IF NOT EXISTS idx_vault_entries_project
    ON vault_entries(project_id);
