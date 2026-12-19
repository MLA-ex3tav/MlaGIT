use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::db::{now_iso, NewProject, ProjectRow};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::provider::ProviderId;

fn row_to_project(row: &Row<'_>) -> rusqlite::Result<ProjectRow> {
    Ok(ProjectRow {
        id: row.get("id")?,
        name: row.get("name")?,
        path: row.get("path")?,
        remote_url: row.get("remote_url")?,
        default_branch: row.get("default_branch")?,
        github_owner: row.get("github_owner")?,
        github_repo: row.get("github_repo")?,
        github_id: row.get("github_id")?,
        created_at: row.get("created_at")?,
        last_opened_at: row.get("last_opened_at")?,
        icon_path: row.get("icon_path")?,
    })
}

pub fn insert_project(conn: &Connection, project: &NewProject) -> AppResult<ProjectRow> {
    let created_at = now_iso();
    conn.execute(
        "INSERT INTO projects
            (id, name, path, remote_url, default_branch, github_owner, github_repo, github_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            project.id,
            project.name,
            project.path.to_string_lossy(),
            project.remote_url,
            project.default_branch,
            project.github_owner,
            project.github_repo,
            project.github_id,
            created_at,
        ],
    )
    .map_err(map_write_error)?;

    find_project(conn, &project.id)?.ok_or_else(|| {
        AppError::new(ErrorCode::Internal, "el proyecto no se pudo leer tras insertarlo")
    })
}

fn map_write_error(err: rusqlite::Error) -> AppError {
    let is_constraint = matches!(
        &err,
        rusqlite::Error::SqliteFailure(inner, _)
            if inner.code == rusqlite::ErrorCode::ConstraintViolation
    );
    if is_constraint {
        AppError::new(ErrorCode::Config, "el proyecto ya está registrado o el dato es inválido")
            .with_details(err.to_string())
    } else {
        AppError::new(ErrorCode::Internal, "escritura en base de datos falló")
            .with_details(err.to_string())
    }
}

pub fn list_projects(conn: &mut Connection) -> AppResult<Vec<ProjectRow>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM projects
         ORDER BY created_at ASC, name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], row_to_project)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn find_project(conn: &Connection, id: &str) -> AppResult<Option<ProjectRow>> {
    Ok(conn
        .query_row("SELECT * FROM projects WHERE id = ?1", [id], row_to_project)
        .optional()?)
}

pub fn find_project_by_path(conn: &Connection, path: &str) -> AppResult<Option<ProjectRow>> {
    Ok(conn
        .query_row(
            "SELECT * FROM projects WHERE path = ?1",
            [path],
            row_to_project,
        )
        .optional()?)
}

pub fn touch_project(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE projects SET last_opened_at = ?2 WHERE id = ?1",
        params![id, now_iso()],
    )?;
    Ok(())
}

pub fn set_project_github(
    conn: &Connection,
    id: &str,
    owner: &str,
    repo: &str,
) -> AppResult<()> {
    conn.execute(
        "UPDATE projects SET github_owner = ?2, github_repo = ?3 WHERE id = ?1",
        params![id, owner, repo],
    )?;
    Ok(())
}

pub fn set_project_github_remote(
    conn: &Connection,
    id: &str,
    owner: &str,
    repo: &str,
    remote_url: &str,
    default_branch: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE projects SET github_owner = ?2, github_repo = ?3, remote_url = ?4,
            default_branch = COALESCE(?5, default_branch)
         WHERE id = ?1",
        params![id, owner, repo, remote_url, default_branch],
    )?;
    Ok(())
}

pub fn set_project_git_metadata(
    conn: &Connection,
    id: &str,
    remote_url: Option<&str>,
    default_branch: Option<&str>,
    github_owner: Option<&str>,
    github_repo: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE projects SET remote_url = ?2, default_branch = ?3,
            github_owner = ?4, github_repo = ?5
         WHERE id = ?1",
        params![id, remote_url, default_branch, github_owner, github_repo],
    )?;
    Ok(())
}

pub fn set_project_relocated(
    conn: &Connection,
    id: &str,
    path: &str,
    remote_url: Option<&str>,
    default_branch: Option<&str>,
    github_owner: Option<&str>,
    github_repo: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE projects SET path = ?2, remote_url = ?3, default_branch = ?4,
            github_owner = ?5, github_repo = ?6
         WHERE id = ?1",
        params![id, path, remote_url, default_branch, github_owner, github_repo],
    )?;
    Ok(())
}

pub fn set_project_icon(conn: &Connection, id: &str, icon_path: Option<&str>) -> AppResult<()> {
    conn.execute(
        "UPDATE projects SET icon_path = ?2 WHERE id = ?1",
        params![id, icon_path],
    )?;
    Ok(())
}

pub fn delete_project(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM projects WHERE id = ?1", [id])?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct ProviderLinkInput {
    pub provider_id: ProviderId,
    pub external_id: String,
    pub external_label: Option<String>,
    pub web_url: Option<String>,
    pub auto_detected: bool,
    pub config_json: Option<String>,
}

/// Inserts or refreshes a provider link and guarantees one `deploy_status` row.
pub fn upsert_provider_link(
    conn: &mut Connection,
    project_id: &str,
    link: &ProviderLinkInput,
) -> AppResult<String> {
    let tx = conn.transaction()?;
    let link_id = upsert_provider_link_inner(&tx, project_id, link)?;
    tx.commit()?;
    Ok(link_id)
}

fn upsert_provider_link_inner(
    conn: &Connection,
    project_id: &str,
    link: &ProviderLinkInput,
) -> AppResult<String> {
    let link_id: String = conn.query_row(
        "INSERT INTO provider_links
            (id, project_id, provider_id, external_id, external_label, web_url, auto_detected, config_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (project_id, provider_id, external_id) DO UPDATE SET
            external_label = excluded.external_label,
            web_url = COALESCE(excluded.web_url, provider_links.web_url),
            auto_detected = excluded.auto_detected,
            config_json = COALESCE(excluded.config_json, provider_links.config_json)
         RETURNING id",
        params![
            uuid::Uuid::new_v4().to_string(),
            project_id,
            link.provider_id.as_str(),
            link.external_id,
            link.external_label,
            link.web_url,
            i64::from(link.auto_detected),
            link.config_json,
        ],
        |row| row.get(0),
    )?;

    conn.execute(
        "INSERT OR IGNORE INTO deploy_status (provider_link_id, state, checked_at)
         VALUES (?1, 'unknown', ?2)",
        params![link_id, now_iso()],
    )?;
    Ok(link_id)
}

/// Inserts a project and all its provider links atomically.
pub fn insert_project_with_links(
    conn: &mut Connection,
    project: &NewProject,
    links: &[ProviderLinkInput],
) -> AppResult<ProjectRow> {
    let tx = conn.transaction()?;
    insert_project(&tx, project)?;
    for link in links {
        upsert_provider_link_inner(&tx, &project.id, link)?;
    }
    tx.commit()?;
    find_project(conn, &project.id)?.ok_or_else(|| {
        AppError::new(ErrorCode::Internal, "el proyecto no se pudo leer tras insertarlo")
    })
}

pub fn log_activity(
    conn: &Connection,
    kind: &str,
    project_id: Option<&str>,
    summary: &str,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO activity_log (at, kind, project_id, summary) VALUES (?1, ?2, ?3, ?4)",
        params![now_iso(), kind, project_id, summary],
    )?;
    Ok(())
}

pub fn get_setting(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?)
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct ProviderRow {
    pub id: String,
    pub display_name: String,
    pub enabled: bool,
    pub token_ref: Option<String>,
    pub account_label: Option<String>,
    pub config_json: Option<String>,
}

pub fn list_providers(conn: &Connection) -> AppResult<Vec<ProviderRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, display_name, enabled, token_ref, account_label, config_json
         FROM providers",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ProviderRow {
                id: row.get(0)?,
                display_name: row.get(1)?,
                enabled: row.get::<_, i64>(2)? != 0,
                token_ref: row.get(3)?,
                account_label: row.get(4)?,
                config_json: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn update_provider_auth(
    conn: &Connection,
    provider_id: &str,
    enabled: bool,
    token_ref: Option<&str>,
    account_label: Option<&str>,
    config_json: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE providers
         SET enabled = ?2, token_ref = ?3, account_label = ?4, config_json = ?5,
             last_verified_at = ?6
         WHERE id = ?1",
        params![
            provider_id,
            i64::from(enabled),
            token_ref,
            account_label,
            config_json,
            now_iso(),
        ],
    )?;
    Ok(())
}

pub fn clear_provider_auth(conn: &Connection, provider_id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE providers
         SET enabled = 0, token_ref = NULL, account_label = NULL, config_json = NULL,
             last_verified_at = NULL
         WHERE id = ?1",
        [provider_id],
    )?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct ProviderLinkRow {
    pub id: String,
    pub provider_id: String,
    pub external_id: String,
    pub external_label: Option<String>,
    pub web_url: Option<String>,
    pub config_json: Option<String>,
}

pub fn list_provider_links(
    conn: &Connection,
    project_id: &str,
) -> AppResult<Vec<ProviderLinkRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, provider_id, external_id, external_label, web_url, config_json
         FROM provider_links WHERE project_id = ?1 ORDER BY provider_id",
    )?;
    let rows = stmt
        .query_map([project_id], |row| {
            Ok(ProviderLinkRow {
                id: row.get(0)?,
                provider_id: row.get(1)?,
                external_id: row.get(2)?,
                external_label: row.get(3)?,
                web_url: row.get(4)?,
                config_json: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn update_provider_link_target(
    conn: &Connection,
    link_id: &str,
    external_id: &str,
    external_label: &str,
    web_url: &str,
) -> AppResult<()> {
    conn.execute(
        "UPDATE provider_links
         SET external_id = ?2, external_label = ?3, web_url = ?4
         WHERE id = ?1",
        params![link_id, external_id, external_label, web_url],
    )?;
    Ok(())
}

pub fn upsert_deploy_status(
    conn: &Connection,
    link_id: &str,
    state: &str,
    deploy_url: Option<&str>,
    commit_sha: Option<&str>,
    commit_message: Option<&str>,
    created_at: Option<&str>,
    checked_at: &str,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO deploy_status
            (provider_link_id, state, deploy_url, commit_sha, commit_message, created_at, checked_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (provider_link_id) DO UPDATE SET
            state = excluded.state,
            deploy_url = excluded.deploy_url,
            commit_sha = excluded.commit_sha,
            commit_message = excluded.commit_message,
            created_at = excluded.created_at,
            checked_at = excluded.checked_at",
        params![
            link_id,
            state,
            deploy_url,
            commit_sha,
            commit_message,
            created_at,
            checked_at,
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use std::path::PathBuf;

    fn new_project(path: &str) -> NewProject {
        NewProject {
            id: uuid::Uuid::new_v4().to_string(),
            name: "demo".to_string(),
            path: PathBuf::from(path),
            remote_url: Some("https://github.com/mla/demo.git".to_string()),
            default_branch: Some("main".to_string()),
            github_owner: Some("mla".to_string()),
            github_repo: Some("demo".to_string()),
            github_id: Some(7),
        }
    }

    #[test]
    fn insert_roundtrip_and_duplicate_path_fails() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            let project = insert_project(conn, &new_project("C:/demo"))?;
            assert_eq!(project.name, "demo");
            let duplicate = insert_project(conn, &new_project("C:/demo"));
            assert!(duplicate.is_err());
            assert_eq!(duplicate.unwrap_err().code, ErrorCode::Config);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn list_keeps_stable_order_after_touch() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            let a = insert_project(conn, &new_project("C:/a"))?;
            let b = insert_project(conn, &new_project("C:/b"))?;
            touch_project(conn, &b.id)?;
            let listed = list_projects(conn)?;
            assert_eq!(listed[0].id, a.id);
            assert_eq!(listed[1].id, b.id);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn upsert_link_is_idempotent_and_creates_status() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            let project = insert_project(conn, &new_project("C:/c"))?;
            let input = ProviderLinkInput {
                provider_id: ProviderId::Vercel,
                external_id: "prj_1".to_string(),
                external_label: Some("demo".to_string()),
                web_url: None,
                auto_detected: true,
                config_json: None,
            };
            let first = upsert_provider_link(conn, &project.id, &input)?;
            let second = upsert_provider_link(conn, &project.id, &input)?;
            assert_eq!(first, second);
            let links: i64 =
                conn.query_row("SELECT count(*) FROM provider_links", [], |r| r.get(0))?;
            let statuses: i64 =
                conn.query_row("SELECT count(*) FROM deploy_status", [], |r| r.get(0))?;
            assert_eq!((links, statuses), (1, 1));
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn settings_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            assert_eq!(get_setting(conn, "k")?, None);
            set_setting(conn, "k", "v1")?;
            set_setting(conn, "k", "v2")?;
            assert_eq!(get_setting(conn, "k")?.as_deref(), Some("v2"));
            Ok(())
        })
        .unwrap();
    }
}
