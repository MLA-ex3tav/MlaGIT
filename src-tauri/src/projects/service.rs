use std::path::{Path, PathBuf};
use std::sync::Arc;

use uuid::Uuid;

use crate::db::{NewProject, ProjectRow};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::git::{
    canonical_project_path, clone_with_url, open_or_init, scan, validate_repo_full_name, RepoScan,
};
use crate::github::is_allowed;
use crate::providers::{config_files, detect_all, Detection};
use crate::secrets::{SecretStore, GITHUB_PAT};

use super::ProjectRepo;

/// Orchestrates add/remove of projects: canonicalization, Git discovery,
/// allowlist enforcement and provider detection.
#[derive(Clone)]
pub struct ProjectService {
    repo: ProjectRepo,
    allowlist: Vec<String>,
    secrets: Arc<dyn SecretStore>,
}

impl ProjectService {
    pub fn new(
        repo: ProjectRepo,
        allowlist: Vec<String>,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            repo,
            allowlist,
            secrets,
        }
    }

    pub fn list(&self) -> AppResult<Vec<ProjectRow>> {
        self.repo.list()
    }

    pub fn touch(&self, id: &str) -> AppResult<()> {
        self.repo.touch(id)
    }

    pub fn remove(&self, id: &str) -> AppResult<()> {
        self.repo.remove(id)
    }

    pub fn detections(&self, id: &str) -> AppResult<Vec<Detection>> {
        self.repo.detections(id)
    }

    /// Registers an existing folder. `init` creates a repository when the
    /// folder is not one yet.
    pub fn add_local(&self, path: &Path, init: bool) -> AppResult<(ProjectRow, Vec<Detection>)> {
        let canonical = canonical_project_path(path)?;
        self.ensure_not_registered(&canonical)?;

        {
            let _repo = open_or_init(&canonical, init)?;
        }

        let scanned = scan(&canonical, &config_files())?;
        self.register(canonical, scanned)
    }

    fn ensure_not_registered(&self, canonical: &Path) -> AppResult<()> {        let key = canonical.to_string_lossy();
        if let Some(existing) = self.repo.find_by_path(&key)? {
            return Err(AppError::new(
                ErrorCode::Config,
                "el proyecto ya está registrado",
            )
            .with_details(format!("id={}", existing.id)));
        }
        Ok(())
    }

    /// Clones a repo from the connected account and registers it. The owner is
    /// validated before touching the network or the filesystem.
    pub fn clone_from_github(
        &self,
        repo_full_name: &str,
        dest: &Path,
    ) -> AppResult<(ProjectRow, Vec<Detection>)> {
        validate_repo_full_name(repo_full_name)?;
        let full_name = repo_full_name.trim();
        let (owner, _) = full_name
            .split_once('/')
            .expect("validate_repo_full_name guarantees a slash");

        if self.allowlist.is_empty() {
            return Err(AppError::new(
                ErrorCode::AuthMissing,
                "conecta tu cuenta de GitHub antes de clonar",
            ));
        }
        if !is_allowed(owner, &self.allowlist) {
            return Err(AppError::new(
                ErrorCode::ProjectNotAllowed,
                "ese owner no está en tu cuenta ni en tus organizaciones",
            )
            .with_details(format!("owner={owner}")));
        }

        let pat = self.secrets.get(GITHUB_PAT)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::AuthMissing,
                "conecta tu cuenta de GitHub antes de clonar",
            )
        })?;

        let destination = self.resolve_destination(dest)?;
        self.ensure_not_registered(&destination)?;

        let url = format!("https://github.com/{full_name}.git");
        let cloned = clone_with_url(&url, &destination, Some(&pat))?;
        let scanned = scan(&cloned, &config_files())?;
        self.register(cloned, scanned)
    }

    fn resolve_destination(&self, dest: &Path) -> AppResult<PathBuf> {
        if dest.exists() {
            return canonical_project_path(dest);
        }
        let file_name = dest.file_name().ok_or_else(|| {
            AppError::new(ErrorCode::Io, "la ruta destino no tiene un nombre válido")
        })?;
        let parent = dest
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        Ok(canonical_project_path(parent)?.join(file_name))
    }

    fn register(
        &self,
        canonical: PathBuf,
        scanned: RepoScan,
    ) -> AppResult<(ProjectRow, Vec<Detection>)> {
        if let Some(github) = &scanned.github {
            if !self.allowlist.is_empty() && !is_allowed(&github.owner, &self.allowlist) {
                return Err(AppError::new(
                    ErrorCode::ProjectNotAllowed,
                    "el repositorio pertenece a un owner fuera de tu cuenta u organizaciones",
                )
                .with_details(format!(
                    "owner={} allowlist={}",
                    github.owner,
                    self.allowlist.join(",")
                )));
            }
        }

        let detections = detect_all(&scanned);
        let name = canonical
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| canonical.display().to_string());

        let project = NewProject {
            id: Uuid::new_v4().to_string(),
            name,
            path: canonical,
            remote_url: scanned.remote_url.clone(),
            default_branch: scanned.default_branch.clone(),
            github_owner: scanned.github.as_ref().map(|gh| gh.owner.clone()),
            github_repo: scanned.github.as_ref().map(|gh| gh.repo.clone()),
            github_id: None,
        };

        let stored = self.repo.insert_with_links(&project, &detections)?;
        Ok((stored, detections))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::secrets::MemoryStore;

    fn service(allowlist: Vec<&str>) -> (ProjectService, ProjectRepo) {
        let repo = ProjectRepo::new(Db::open_in_memory().unwrap());
        let service = ProjectService::new(
            repo.clone(),
            allowlist.into_iter().map(str::to_string).collect(),
            Arc::new(MemoryStore::default()),
        );
        (service, repo)
    }

    fn init_repo_with_origin(dir: &Path, url: &str) {
        let repo = git2::Repository::init(dir).unwrap();
        repo.remote("origin", url).unwrap();
    }

    #[test]
    fn rejects_foreign_github_owner_and_persists_nothing() {
        let dir = tempfile::tempdir().unwrap();
        init_repo_with_origin(dir.path(), "https://github.com/otro/r.git");
        let (service, repo) = service(vec!["mla"]);

        let err = service.add_local(dir.path(), false).unwrap_err();
        assert_eq!(err.code, ErrorCode::ProjectNotAllowed);
        assert!(repo.list().unwrap().is_empty());
    }

    #[test]
    fn accepts_local_repo_without_remote() {
        let dir = tempfile::tempdir().unwrap();
        git2::Repository::init(dir.path()).unwrap();
        let (service, _) = service(vec![]);

        let (project, detections) = service.add_local(dir.path(), false).unwrap();
        assert_eq!(project.github_owner, None);
        assert!(detections.is_empty());
    }

    #[test]
    fn rejects_nonexistent_path_before_touching_the_db() {
        let (service, repo) = service(vec!["mla"]);
        let err = service
            .add_local(Path::new("C:/ruta/que/no/existe"), false)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Io);
        assert!(repo.list().unwrap().is_empty());
    }

    #[test]
    fn registers_detections_as_links() {
        let dir = tempfile::tempdir().unwrap();
        init_repo_with_origin(dir.path(), "https://github.com/mla/demo.git");
        std::fs::create_dir_all(dir.path().join(".vercel")).unwrap();
        std::fs::write(
            dir.path().join(".vercel/project.json"),
            r#"{"projectId":"prj_1"}"#,
        )
        .unwrap();
        let (service, repo) = service(vec!["mla"]);

        let (project, detections) = service.add_local(dir.path(), false).unwrap();
        assert_eq!(detections.len(), 1);
        assert_eq!(repo.count_links(&project.id).unwrap(), 1);
        assert_eq!(project.github_owner.as_deref(), Some("mla"));
    }

    #[test]
    fn duplicate_path_is_rejected_with_existing_id() {
        let dir = tempfile::tempdir().unwrap();
        git2::Repository::init(dir.path()).unwrap();
        let (service, _) = service(vec![]);

        let (first, _) = service.add_local(dir.path(), false).unwrap();
        let err = service.add_local(dir.path(), false).unwrap_err();
        assert_eq!(err.code, ErrorCode::Config);
        assert!(err.details.unwrap().contains(&first.id));
    }

    #[test]
    fn init_creates_repository_in_plain_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (service, _) = service(vec![]);

        let (project, _) = service.add_local(dir.path(), true).unwrap();
        assert!(PathBuf::from(&project.path).join(".git").exists());
    }

    #[test]
    fn dotdot_segments_are_canonicalized_before_persisting() {        let parent = tempfile::tempdir().unwrap();
        let real = parent.path().join("sub");
        std::fs::create_dir(&real).unwrap();
        git2::Repository::init(&real).unwrap();

        let roundabout = real.join("..").join("sub");
        let (service, _) = service(vec![]);
        let (project, _) = service.add_local(&roundabout, false).unwrap();

        assert_eq!(
            PathBuf::from(project.path),
            canonical_project_path(&real).unwrap()
        );
    }

    #[test]
    fn clone_rejects_invalid_name_before_any_work() {
        let (service, _) = service(vec!["mla"]);
        let target = tempfile::tempdir().unwrap();
        let err = service
            .clone_from_github("../r", &target.path().join("x"))
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Config);
    }

    #[test]
    fn clone_requires_connected_account() {
        let (service, _) = service(vec![]);
        let target = tempfile::tempdir().unwrap();
        let err = service
            .clone_from_github("mla/demo", &target.path().join("x"))
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::AuthMissing);
    }

    #[test]
    fn clone_rejects_foreign_owner_before_network() {
        let (service, _) = service(vec!["mla"]);
        let target = tempfile::tempdir().unwrap();
        let err = service
            .clone_from_github("otro/demo", &target.path().join("x"))
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::ProjectNotAllowed);
    }
}
