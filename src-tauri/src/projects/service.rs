use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use uuid::Uuid;

use crate::db::{NewProject, ProjectRow};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::git::{
    canonical_project_path, clone_with_url, github_from_manifests, open_or_init,
    parse_github_link, scan, validate_repo_full_name, RepoScan,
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

    /// Stores or clears a hand-picked icon for the project. The file is
    /// validated up front so the UI gets a clear error instead of silently
    /// falling back to the detected logo.
    pub fn set_icon(&self, id: &str, path: Option<&Path>) -> AppResult<ProjectRow> {
        if self.repo.find(id)?.is_none() {
            return Err(AppError::new(ErrorCode::NotFound, "proyecto no encontrado"));
        }
        let stored = match path {
            None => None,
            Some(path) => {
                let canonical = dunce::canonicalize(path).map_err(|err| {
                    AppError::new(
                        ErrorCode::Io,
                        "la imagen seleccionada no existe o no es accesible",
                    )
                    .with_details(err.to_string())
                })?;
                let metadata = std::fs::metadata(&canonical).map_err(|err| {
                    AppError::new(ErrorCode::Io, "no se pudo leer la imagen seleccionada")
                        .with_details(err.to_string())
                })?;
                if !metadata.is_file() {
                    return Err(AppError::new(
                        ErrorCode::Config,
                        "la ruta seleccionada no es un archivo de imagen",
                    ));
                }
                if super::icon_mime(&canonical).is_none() {
                    return Err(AppError::new(
                        ErrorCode::Config,
                        "formato de imagen no compatible; usa PNG, JPG, WebP, GIF, SVG o ICO",
                    ));
                }
                if metadata.len() == 0 {
                    return Err(AppError::new(ErrorCode::Config, "la imagen está vacía"));
                }
                if metadata.len() > super::MAX_CUSTOM_ICON_BYTES {
                    return Err(AppError::new(
                        ErrorCode::Config,
                        "la imagen supera el tamaño máximo de 1 MB",
                    ));
                }
                Some(canonical.to_string_lossy().into_owned())
            }
        };
        self.repo.set_icon(id, stored.as_deref())?;
        self.repo
            .find(id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))
    }

    /// Searches every local drive for folders named like projects whose folder
    /// disappeared and repoints those projects to the best match.
    pub fn relocate_missing(&self, ids: &[String]) -> AppResult<Vec<ProjectRow>> {
        let roots = super::relocate::drive_roots();
        self.relocate_missing_in(ids, &roots, Duration::from_secs(12))
    }

    fn relocate_missing_in(
        &self,
        ids: &[String],
        roots: &[PathBuf],
        budget: Duration,
    ) -> AppResult<Vec<ProjectRow>> {
        let mut pending: Vec<(ProjectRow, String)> = Vec::new();
        for id in ids {
            let Some(project) = self.repo.find(id)? else {
                continue;
            };
            if Path::new(&project.path).is_dir() {
                continue;
            }
            let Some(name) = Path::new(&project.path)
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            pending.push((project, name));
        }
        if pending.is_empty() {
            return Ok(Vec::new());
        }

        let mut originals: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for (project, name) in &pending {
            originals
                .entry(name.to_lowercase())
                .or_default()
                .push(PathBuf::from(&project.path));
        }
        let matches = super::relocate::find_directories(&originals, roots, budget);

        let mut moved = Vec::new();
        for (project, name) in pending {
            let Some(candidates) = matches.get(&name.to_lowercase()) else {
                continue;
            };
            let Some(found) = super::relocate::choose_candidate(Path::new(&project.path), candidates)
            else {
                continue;
            };
            let Ok(canonical) = canonical_project_path(&found) else {
                continue;
            };
            let path = canonical.to_string_lossy().to_string();
            if let Some(existing) = self.repo.find_by_path(&path)? {
                if existing.id != project.id {
                    continue;
                }
            }
            let Ok(scanned) = scan(&canonical, &config_files()) else {
                continue;
            };
            self.repo.set_relocated(
                &project.id,
                &path,
                scanned.remote_url.as_deref(),
                scanned.default_branch.as_deref(),
                scanned
                    .github
                    .as_ref()
                    .map(|github| github.owner.as_str()),
                scanned.github.as_ref().map(|github| github.repo.as_str()),
            )?;
            if let Some(row) = self.repo.find(&project.id)? {
                moved.push(row);
            }
        }
        Ok(moved)
    }

    /// Backfills the GitHub link from `package.json`/`Cargo.toml` for projects
    /// registered before the repository was linked or from an older version.
    pub fn refresh_github_link(&self, id: &str) -> AppResult<ProjectRow> {
        let project = self
            .repo
            .find(id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))?;

        if project.github_owner.is_some() && project.github_repo.is_some() {
            return Ok(project);
        }

        let Some(github) = github_from_manifests(Path::new(&project.path)) else {
            return Ok(project);
        };
        if !self.allowlist.is_empty() && !is_allowed(&github.owner, &self.allowlist) {
            return Ok(project);
        }

        self.repo
            .set_github(id, &github.owner, &github.repo)?;
        self.repo
            .find(id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))
    }

    /// Registers an existing folder. `init` creates a repository when the
    /// folder is not one yet.
    pub fn add_local(&self, path: &Path, init: bool) -> AppResult<(ProjectRow, Vec<Detection>)> {
        let canonical = canonical_project_path(path)?;
        self.ensure_not_registered(&canonical)?;

        if init {
            let _repo = open_or_init(&canonical, true)?;
        }

        let scanned = scan(&canonical, &config_files())?;
        self.register(canonical, scanned, true)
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

    /// Descarga y registra un repositorio a partir de un enlace de GitHub.
    /// Cualquier repositorio público se clona de forma anónima, sin cuenta ni
    /// allowlist. Solo se envían credenciales a owners permitidos (para privados).
    pub fn clone_from_github(
        &self,
        repo_input: &str,
        dest: &Path,
    ) -> AppResult<(ProjectRow, Vec<Detection>)> {
        let parsed = parse_github_link(repo_input).ok_or_else(|| {
            AppError::new(
                ErrorCode::Config,
                "pega un enlace de GitHub válido (https://github.com/owner/repo) o owner/repo",
            )
            .with_details(repo_input.trim().to_string())
        })?;
        let full_name = parsed.full_name();
        validate_repo_full_name(&full_name)?;
        let owner = parsed.owner.as_str();

        let destination = self.resolve_destination(dest)?;
        self.ensure_not_registered(&destination)?;

        // Nunca se manda el token a un owner fuera de la lista permitida.
        let token = if !self.allowlist.is_empty() && is_allowed(owner, &self.allowlist) {
            self.secrets.get(GITHUB_PAT)?
        } else {
            None
        };

        let url = format!("https://github.com/{full_name}.git");
        let cloned = clone_with_url(&url, &destination, token.as_deref()).map_err(|err| {
            if token.is_none() && matches!(err.code, ErrorCode::GitAuth) {
                AppError::new(
                    ErrorCode::GitAuth,
                    "el repositorio no es público o no existe; si es privado, conecta tu cuenta de GitHub",
                )
                .with_details(err.details.unwrap_or(err.message))
            } else {
                err
            }
        })?;
        let scanned = scan(&cloned, &config_files())?;
        // El usuario eligió explícitamente este repositorio público: se permite
        // registrarlo aunque su owner no esté en la allowlist de su cuenta.
        self.register(cloned, scanned, false)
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
        enforce_allowlist: bool,
    ) -> AppResult<(ProjectRow, Vec<Detection>)> {
        if enforce_allowlist {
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
    fn stores_and_clears_a_custom_project_icon() {
        let dir = tempfile::tempdir().unwrap();
        let project_dir = dir.path().join("app");
        std::fs::create_dir_all(&project_dir).unwrap();
        let (service, _) = service(vec![]);
        let (project, _) = service.add_local(&project_dir, false).unwrap();

        let icon = dir.path().join("icono.png");
        std::fs::write(&icon, [1u8, 2, 3]).unwrap();
        let updated = service.set_icon(&project.id, Some(&icon)).unwrap();
        let expected = dunce::canonicalize(&icon).unwrap().to_string_lossy().into_owned();
        assert_eq!(updated.icon_path.as_deref(), Some(expected.as_str()));

        let cleared = service.set_icon(&project.id, None).unwrap();
        assert!(cleared.icon_path.is_none());
    }

    #[test]
    fn rejects_unsupported_or_missing_icon_files() {
        let dir = tempfile::tempdir().unwrap();
        let project_dir = dir.path().join("app");
        std::fs::create_dir_all(&project_dir).unwrap();
        let (service, _) = service(vec![]);
        let (project, _) = service.add_local(&project_dir, false).unwrap();

        let text = dir.path().join("icono.txt");
        std::fs::write(&text, "hola").unwrap();
        let err = service.set_icon(&project.id, Some(&text)).unwrap_err();
        assert_eq!(err.code, ErrorCode::Config);

        let missing = dir.path().join("no-existe.png");
        let err = service.set_icon(&project.id, Some(&missing)).unwrap_err();
        assert_eq!(err.code, ErrorCode::Io);

        assert!(service.set_icon(&project.id, None).unwrap().icon_path.is_none());
    }

    #[test]
    fn relocates_missing_folder_found_on_another_drive() {
        let disk_a = tempfile::tempdir().unwrap();
        let original = disk_a.path().join("Proyectos").join("demo");
        std::fs::create_dir_all(&original).unwrap();
        {
            let repo = git2::Repository::init(&original).unwrap();
            repo.remote("origin", "https://github.com/mla/demo.git")
                .unwrap();
        }
        let (service, project_repo) = service(vec!["mla"]);
        let (project, _) = service.add_local(&original, false).unwrap();
        assert_eq!(project.github_repo.as_deref(), Some("demo"));

        // El proyecto se movió a otro disco: la ruta original desaparece.
        let disk_b = tempfile::tempdir().unwrap();
        let moved = disk_b.path().join("Proyectos").join("demo");
        std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
        std::fs::rename(&original, &moved).unwrap();

        let relocated = service
            .relocate_missing_in(
                std::slice::from_ref(&project.id),
                &[disk_b.path().to_path_buf()],
                Duration::from_secs(5),
            )
            .unwrap();

        assert_eq!(relocated.len(), 1);
        let expected = canonical_project_path(&moved).unwrap();
        assert_eq!(PathBuf::from(&relocated[0].path), expected);
        assert!(Path::new(&relocated[0].path).is_dir());
        assert_eq!(relocated[0].github_repo.as_deref(), Some("demo"));
        assert_eq!(
            project_repo.find(&project.id).unwrap().unwrap().path,
            relocated[0].path
        );
    }

    #[test]
    fn leaves_missing_project_untouched_when_no_folder_matches() {
        let disk = tempfile::tempdir().unwrap();
        let original = disk.path().join("demo");
        std::fs::create_dir_all(&original).unwrap();
        let (service, project_repo) = service(vec![]);
        let (project, _) = service.add_local(&original, false).unwrap();
        std::fs::remove_dir_all(&original).unwrap();

        let other_disk = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(other_disk.path().join("otra")).unwrap();
        let relocated = service
            .relocate_missing_in(
                &[project.id.clone()],
                &[other_disk.path().to_path_buf()],
                Duration::from_secs(5),
            )
            .unwrap();

        assert!(relocated.is_empty());
        assert_eq!(
            project_repo.find(&project.id).unwrap().unwrap().path,
            project.path
        );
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
    fn adds_plain_folder_without_git_when_not_initialized() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("README.md"), "hola\n").unwrap();
        let (service, _) = service(vec![]);

        let (project, _) = service.add_local(dir.path(), false).unwrap();
        assert_eq!(project.github_owner, None);
        assert!(git2::Repository::open(dir.path()).is_err());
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
    fn refreshes_github_link_from_manifest_for_existing_project() {
        let dir = tempfile::tempdir().unwrap();
        git2::Repository::init(dir.path()).unwrap();
        let (service, _) = service(vec![]);
        let (project, _) = service.add_local(dir.path(), false).unwrap();
        assert_eq!(project.github_owner, None);

        std::fs::write(
            dir.path().join("package.json"),
            r#"{"build":{"publish":{"provider":"github","owner":"mla","repo":"demo"}}}"#,
        )
        .unwrap();

        let refreshed = service.refresh_github_link(&project.id).unwrap();
        assert_eq!(refreshed.github_owner.as_deref(), Some("mla"));
        assert_eq!(refreshed.github_repo.as_deref(), Some("demo"));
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

    fn occupied_destination(target: &tempfile::TempDir) -> PathBuf {
        let dest = target.path().join("ocupado");
        std::fs::create_dir(&dest).unwrap();
        std::fs::write(dest.join("x"), "x").unwrap();
        dest
    }

    #[test]
    fn clone_accepts_public_repo_from_any_owner_without_connection() {
        let (service, _) = service(vec![]);
        let target = tempfile::tempdir().unwrap();
        let dest = occupied_destination(&target);
        // No debe fallar por auth/allowlist: llega hasta la validación de la
        // carpeta destino (no vacía), señal de que intentaría la descarga pública.
        let err = service
            .clone_from_github("https://github.com/cualquiera/demo/tree/main", &dest)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Io);

        let err = service
            .clone_from_github("https://gitlab.com/otro/demo", &dest)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Config);
    }

    #[test]
    fn clone_allows_foreign_owner_when_allowlist_is_configured() {
        let (service, _) = service(vec!["mla"]);
        let target = tempfile::tempdir().unwrap();
        let dest = occupied_destination(&target);
        let err = service
            .clone_from_github("https://github.com/otro/demo", &dest)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Io);
    }
}
