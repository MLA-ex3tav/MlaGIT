pub mod env;
pub mod checkpoints;
pub mod operations;
pub mod github;
pub mod git;
pub mod projects;
pub mod providers;
pub mod publish;
pub mod terminal;
pub mod vault;
pub mod web;
pub mod wireless;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};

use crate::db::Db;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::project::Project;
use crate::db::ProjectRow;
use crate::git::GitService;
use crate::github::{GithubClient, GithubService};
use crate::projects::{ProjectRepo, ProjectService};
use crate::providers::ProviderService;
use crate::secrets::SecretStore;

/// Shared application state. Cheap domain services are built per command from
/// this state so a GitHub reconnect immediately updates the allowlist.
pub struct AppState {
    pub db: Db,
    pub secrets: Arc<dyn SecretStore>,
    pub github: GithubClient,
    pub allowlist: RwLock<Vec<String>>,
    /// True while the web preview is in mobile mode (finger cursor).
    pub preview_mobile: Arc<AtomicBool>,
    /// Interactive shells for the bottom console, keyed by project id.
    pub terminals: Arc<terminal::TerminalManager>,
    /// Root directory for per-project encrypted vault blobs.
    pub vault_dir: PathBuf,
}

impl AppState {
    pub fn service(&self) -> ProjectService {
        ProjectService::new(
            ProjectRepo::new(self.db.clone()),
            self.allowlist(),
            self.secrets.clone(),
        )
    }

    pub fn git_service(&self) -> GitService {
        GitService::new(ProjectRepo::new(self.db.clone()), self.secrets.clone())
    }

    pub fn github_service(&self) -> GithubService {
        GithubService::new(
            ProjectRepo::new(self.db.clone()),
            self.secrets.clone(),
            self.github.clone(),
        )
    }

    pub fn provider_service(&self) -> ProviderService {
        ProviderService::new(
            self.db.clone(),
            ProjectRepo::new(self.db.clone()),
            self.secrets.clone(),
        )
    }

    pub fn allowlist(&self) -> Vec<String> {
        self.allowlist
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn save_allowlist(&self, owners: &[String]) -> AppResult<()> {
        let json = serde_json::to_string(owners)?;
        self.db
            .with(|conn| crate::db::queries::set_setting(conn, "github.allowlist", &json))?;
        if let Ok(mut guard) = self.allowlist.write() {
            *guard = owners.to_vec();
        }
        Ok(())
    }
}

/// Runs blocking work (SQLite, libgit2) off the async runtime.
pub async fn blocking<T, F>(work: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> AppResult<T> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|err| {
            AppError::new(ErrorCode::Internal, "la tarea en segundo plano falló")
                .with_details(err.to_string())
        })?
}

pub fn project_dto(row: &ProjectRow) -> Project {
    let path_exists = std::path::Path::new(&row.path).is_dir();
    Project {
        id: row.id.clone(),
        name: row.name.clone(),
        path: row.path.clone(),
        remote_url: row.remote_url.clone(),
        default_branch: row.default_branch.clone(),
        github_owner: row.github_owner.clone(),
        github_repo: row.github_repo.clone(),
        created_at: row.created_at.clone(),
        last_opened_at: row.last_opened_at.clone(),
        is_git_repo: Some(path_exists && git2::Repository::open(&row.path).is_ok()),
        path_exists: Some(path_exists),
        has_custom_icon: Some(row.icon_path.is_some()),
    }
}

#[cfg(test)]
mod tests {
    use super::project_dto;
    use crate::db::ProjectRow;

    fn row(path: &str) -> ProjectRow {
        ProjectRow {
            id: "p1".into(),
            name: "demo".into(),
            path: path.into(),
            remote_url: None,
            default_branch: None,
            github_owner: None,
            github_repo: None,
            github_id: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            last_opened_at: None,
            icon_path: None,
        }
    }

    #[test]
    fn project_dto_flags_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let existing = project_dto(&row(&dir.path().to_string_lossy()));
        assert_eq!(existing.path_exists, Some(true));
        assert_eq!(existing.is_git_repo, Some(false));
        assert_eq!(existing.has_custom_icon, Some(false));

        let missing = project_dto(&row(
            &dir.path().join("no-existe").to_string_lossy(),
        ));
        assert_eq!(missing.path_exists, Some(false));
        assert_eq!(missing.is_git_repo, Some(false));

        let mut custom = row(&dir.path().to_string_lossy());
        custom.icon_path = Some("C:/iconos/demo.png".into());
        assert_eq!(project_dto(&custom).has_custom_icon, Some(true));
    }
}
