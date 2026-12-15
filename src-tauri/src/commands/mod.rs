pub mod env;
pub mod checkpoints;
pub mod operations;
pub mod github;
pub mod git;
pub mod projects;
pub mod providers;
pub mod publish;
pub mod terminal;
pub mod web;
pub mod wireless;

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
    }
}
