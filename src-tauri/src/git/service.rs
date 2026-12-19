use std::path::Path;
use std::sync::Arc;

use git2::{ErrorClass, Repository};

use crate::db::ProjectRow;
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::projects::ProjectRepo;
use crate::secrets::{SecretStore, GITHUB_PAT};

#[derive(Clone)]
pub struct GitService {
    repo: ProjectRepo,
    secrets: Arc<dyn SecretStore>,
}

impl GitService {
    pub fn new(repo: ProjectRepo, secrets: Arc<dyn SecretStore>) -> Self {
        Self { repo, secrets }
    }

    pub fn project(&self, id: &str) -> AppResult<ProjectRow> {
        self.repo
            .find(id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))
    }

    pub fn pat(&self) -> AppResult<Option<String>> {
        self.secrets.get(GITHUB_PAT)
    }

    /// Inicializa Git en la carpeta del proyecto si aún no es un repositorio
    /// y refresca los metadatos detectados (remoto, branch, GitHub).
    pub fn init_repository(&self, project_id: &str) -> AppResult<ProjectRow> {
        let project = self.project(project_id)?;
        let path = Path::new(&project.path);
        if Repository::open(path).is_err() {
            Repository::init(path)
                .map_err(|err| map_git_error(err, "inicializar repositorio"))?;
        }
        let scanned =
            crate::git::scan::scan(path, &crate::providers::config_files())?;
        self.repo.set_git_metadata(
            project_id,
            scanned.remote_url.as_deref(),
            scanned.default_branch.as_deref(),
            scanned.github.as_ref().map(|github| github.owner.as_str()),
            scanned.github.as_ref().map(|github| github.repo.as_str()),
        )?;
        self.project(project_id)
    }

    /// Opens the project repository and hands it to `f` together with the PAT
    /// (when the keychain has one). Blocking: callers must run it in
    /// `spawn_blocking`.
    pub fn with_repo<T>(
        &self,
        project_id: &str,
        f: impl FnOnce(&Repository, Option<String>) -> AppResult<T>,
    ) -> AppResult<T> {
        let project = self.project(project_id)?;
        let repo = open_repo(Path::new(&project.path))?;
        let pat = self.pat()?;
        f(&repo, pat)
    }
}

pub fn open_repo(path: &Path) -> AppResult<Repository> {
    Repository::open(path).map_err(|err| map_git_error(err, "abrir repositorio"))
}

pub fn map_git_error(err: git2::Error, context: &str) -> AppError {
    let message = err.message().to_lowercase();
    let code = if message.contains("authentication")
        || message.contains("401")
        || message.contains("403")
        || err.class() == ErrorClass::Ssl
    {
        ErrorCode::GitAuth
    } else if matches!(err.class(), ErrorClass::Net | ErrorClass::Http) {
        ErrorCode::Network
    } else if err.class() == ErrorClass::Checkout || message.contains("conflict") {
        ErrorCode::GitConflict
    } else {
        ErrorCode::Internal
    };

    let error = AppError::new(code, format!("git: {context}")).with_details(err.to_string());
    if code == ErrorCode::Network {
        error.retryable()
    } else {
        error
    }
}

/// Branch name even on an unborn HEAD (repo initialized, no commits yet).
pub fn head_branch_name(repo: &Repository) -> AppResult<Option<String>> {
    match repo.head() {
        Ok(head) => Ok(head.shorthand().ok().map(|name| name.to_string())),
        Err(err)
            if matches!(
                err.code(),
                git2::ErrorCode::UnbornBranch | git2::ErrorCode::NotFound
            ) =>
        {
            Ok(repo.find_reference("HEAD").ok().and_then(|reference| {
                reference.symbolic_target().ok().flatten().map(|target| {
                    target
                        .trim_start_matches("refs/heads/")
                        .to_string()
                })
            }))
        }
        Err(err) => Err(map_git_error(err, "leer HEAD")),
    }
}

pub fn require_branch(repo: &Repository) -> AppResult<String> {
    if repo.head_detached().unwrap_or(false) {
        return Err(AppError::new(
            ErrorCode::GitDetached,
            "HEAD está desacoplado; cambia a una branch para continuar",
        ));
    }
    head_branch_name(repo)?.ok_or_else(|| {
        AppError::new(ErrorCode::GitDetached, "no se pudo resolver la branch actual")
    })
}

pub fn head_commit(repo: &Repository) -> AppResult<Option<git2::Commit<'_>>> {
    match repo.head() {
        Ok(head) => Ok(Some(
            head.peel_to_commit()
                .map_err(|err| map_git_error(err, "leer el commit actual"))?,
        )),
        Err(err)
            if matches!(
                err.code(),
                git2::ErrorCode::UnbornBranch | git2::ErrorCode::NotFound
            ) =>
        {
            Ok(None)
        }
        Err(err) => Err(map_git_error(err, "leer HEAD")),
    }
}

/// Blocks operations that could overwrite tracked local changes.
pub fn ensure_clean_worktree(repo: &Repository) -> AppResult<()> {
    let mut options = git2::StatusOptions::new();
    options
        .include_untracked(false)
        .include_ignored(false)
        .renames_head_to_index(true)
        .renames_index_to_workdir(true);

    let statuses = repo
        .statuses(Some(&mut options))
        .map_err(|err| map_git_error(err, "leer el estado"))?;

    let dirty = statuses.iter().any(|entry| {
        entry.status().intersects(
            git2::Status::INDEX_NEW
                | git2::Status::INDEX_MODIFIED
                | git2::Status::INDEX_DELETED
                | git2::Status::INDEX_RENAMED
                | git2::Status::INDEX_TYPECHANGE
                | git2::Status::WT_MODIFIED
                | git2::Status::WT_DELETED
                | git2::Status::WT_RENAMED
                | git2::Status::WT_TYPECHANGE
                | git2::Status::CONFLICTED,
        )
    });

    if dirty {
        return Err(AppError::new(
            ErrorCode::GitDirtyWorktree,
            "tienes cambios sin commitear; haz commit o descártalos antes",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::projects::ProjectRepo;
    use crate::secrets::MemoryStore;
    use std::path::PathBuf;

    fn service_with_project(path: &Path) -> GitService {
        let db = Db::open_in_memory().unwrap();
        let repo = ProjectRepo::new(db);
        let project = crate::db::NewProject {
            id: "p1".to_string(),
            name: "demo".to_string(),
            path: path.to_path_buf(),
            remote_url: None,
            default_branch: Some("main".to_string()),
            github_owner: None,
            github_repo: None,
            github_id: None,
        };
        repo.insert(&project).unwrap();

        let secrets = std::sync::Arc::new(MemoryStore::default());
        crate::secrets::SecretStore::set(secrets.as_ref(), GITHUB_PAT, "ghp_test").unwrap();
        GitService::new(repo, secrets)
    }

    #[test]
    fn init_repository_creates_git_and_links_manifest() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"repository":"https://github.com/mla/demo.git"}"#,
        )
        .unwrap();
        let service = service_with_project(dir.path());
        assert!(git2::Repository::open(dir.path()).is_err());

        let row = service.init_repository("p1").unwrap();
        assert!(git2::Repository::open(dir.path()).is_ok());
        assert_eq!(row.github_owner.as_deref(), Some("mla"));
        assert_eq!(row.github_repo.as_deref(), Some("demo"));
        assert!(row.remote_url.is_none());
    }

    #[test]
    fn with_repo_resolves_path_and_pat() {
        let dir = tempfile::tempdir().unwrap();
        git2::Repository::init(dir.path()).unwrap();
        let service = service_with_project(dir.path());

        let pat = service
            .with_repo("p1", |repo, pat| {
                assert!(repo.workdir().is_some());
                Ok(pat)
            })
            .unwrap();
        assert_eq!(pat.as_deref(), Some("ghp_test"));
    }

    #[test]
    fn missing_project_is_not_found() {
        let db = Db::open_in_memory().unwrap();
        let repo = ProjectRepo::new(db);
        let service = GitService::new(repo, std::sync::Arc::new(MemoryStore::default()));
        let err = service
            .with_repo("nope", |_, _| Ok(()))
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);
    }

    #[test]
    fn unborn_head_reports_symbolic_branch() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let name = head_branch_name(&repo).unwrap();
        assert!(name.is_some());
        let _ = PathBuf::new();
    }
}
