use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{SecondsFormat, Utc};
use rusqlite::Connection;
use rusqlite_migration::{Migrations, M};

use crate::domain::error::{AppError, AppResult, ErrorCode};

pub mod queries;

impl From<rusqlite::Error> for AppError {
    fn from(err: rusqlite::Error) -> Self {
        AppError::new(ErrorCode::Internal, "error de base de datos").with_details(err.to_string())
    }
}

/// Thin, cloneable handle over a single SQLite connection.
#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::from_conn(conn)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        Self::from_conn(Connection::open_in_memory()?)
    }

    fn from_conn(mut conn: Connection) -> AppResult<Self> {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        migrate(&mut conn)?;
        Ok(Self(Arc::new(Mutex::new(conn))))
    }

    pub fn with<T>(&self, f: impl FnOnce(&mut Connection) -> AppResult<T>) -> AppResult<T> {
        let mut guard = self
            .0
            .lock()
            .map_err(|_| AppError::new(ErrorCode::Internal, "conexión a base de datos bloqueada"))?;
        f(&mut guard)
    }
}

fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(include_str!("../../migrations/0001_init.sql")),
        M::up(include_str!("../../migrations/0002_provider_config.sql")),
        M::up(include_str!("../../migrations/0003_remove_firebase.sql")),
        M::up(include_str!("../../migrations/0004_project_icon.sql")),
        M::up(include_str!("../../migrations/0005_vault.sql")),
    ])
}

pub fn migrate(conn: &mut Connection) -> AppResult<()> {
    migrations()
        .to_latest(conn)
        .map_err(|err| AppError::new(ErrorCode::Internal, "migración falló").with_details(err.to_string()))
}

pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRow {
    pub id: String,
    pub name: String,
    pub path: String,
    pub remote_url: Option<String>,
    pub default_branch: Option<String>,
    pub github_owner: Option<String>,
    pub github_repo: Option<String>,
    pub github_id: Option<i64>,
    pub created_at: String,
    pub last_opened_at: Option<String>,
    /// Icono elegido a mano por el usuario; `None` usa el logo detectado.
    pub icon_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewProject {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub remote_url: Option<String>,
    pub default_branch: Option<String>,
    pub github_owner: Option<String>,
    pub github_repo: Option<String>,
    pub github_id: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_from_scratch_and_is_idempotent() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            migrate(conn)?;
            Ok(())
        })
        .unwrap();

        let count: i64 = db
            .with(|conn| Ok(conn.query_row("SELECT count(*) FROM providers", [], |row| row.get(0))?))
            .unwrap();
        assert_eq!(count, 5);
    }

    #[test]
    fn foreign_keys_are_enforced() {
        let db = Db::open_in_memory().unwrap();
        let result = db.with(|conn| {
            conn.execute(
                "INSERT INTO provider_links (id, project_id, provider_id, external_id)
                 VALUES ('l1', 'missing', 'vercel', 'x')",
                [],
            )?;
            Ok(())
        });
        assert!(result.is_err());
    }

    #[test]
    fn deleting_project_cascades_links_and_status() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            conn.execute(
                "INSERT INTO projects (id, name, path, created_at) VALUES ('p1', 'demo', 'C:/demo', 'now')",
                [],
            )?;
            conn.execute(
                "INSERT INTO provider_links (id, project_id, provider_id, external_id)
                 VALUES ('l1', 'p1', 'vercel', 'prj_1')",
                [],
            )?;
            conn.execute(
                "INSERT INTO deploy_status (provider_link_id, state, checked_at)
                 VALUES ('l1', 'unknown', 'now')",
                [],
            )?;
            conn.execute("DELETE FROM projects WHERE id = 'p1'", [])?;

            let links: i64 =
                conn.query_row("SELECT count(*) FROM provider_links", [], |row| row.get(0))?;
            let statuses: i64 =
                conn.query_row("SELECT count(*) FROM deploy_status", [], |row| row.get(0))?;
            assert_eq!((links, statuses), (0, 0));
            Ok(())
        })
        .unwrap();
    }
}
