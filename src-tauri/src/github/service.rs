use std::sync::Arc;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::github_api::{
    CreatePullRequest, CreateRelease, PublishedRelease, PullRequestDetail, PullRequestSummary,
    ReleaseInfo, WorkflowRun,
};
use crate::db::ProjectRow;
use crate::domain::publish::ReleaseAsset;
use crate::projects::ProjectRepo;
use crate::secrets::{SecretStore, GITHUB_PAT};

use super::client::{CreatedRepo, GithubClient};

#[derive(Clone)]
pub struct GithubService {
    repo: ProjectRepo,
    secrets: Arc<dyn SecretStore>,
    client: GithubClient,
}

fn validate_repo_name(name: &str) -> AppResult<&str> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.len() > 100
        || trimmed == "."
        || trimmed == ".."
        || !trimmed
            .chars()
            .all(|value| value.is_ascii_alphanumeric() || matches!(value, '-' | '_' | '.'))
    {
        return Err(AppError::new(
            ErrorCode::Config,
            "nombre de repositorio inválido: usa letras, números, guion, guion bajo o punto",
        )
        .with_details(trimmed.to_string()));
    }
    Ok(trimmed)
}

impl GithubService {
    pub fn new(
        repo: ProjectRepo,
        secrets: Arc<dyn SecretStore>,
        client: GithubClient,
    ) -> Self {
        Self {
            repo,
            secrets,
            client,
        }
    }

    fn context(&self, project_id: &str) -> AppResult<(String, String, String)> {
        let project = self
            .repo
            .find(project_id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))?;
        let owner = project.github_owner.ok_or_else(|| {
            AppError::new(
                ErrorCode::Config,
                "el proyecto no está vinculado a un repositorio de GitHub",
            )
        })?;
        let repo = project
            .github_repo
            .ok_or_else(|| AppError::new(ErrorCode::Config, "el proyecto no tiene repositorio"))?;
        let pat = self.secrets.get(GITHUB_PAT)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::AuthMissing,
                "conecta tu cuenta de GitHub en Ajustes",
            )
        })?;
        Ok((owner, repo, pat))
    }

    /// Crea un repositorio en GitHub para la cuenta conectada.
    pub async fn create_repository(
        &self,
        name: &str,
        private: bool,
    ) -> AppResult<CreatedRepo> {
        let name = validate_repo_name(name)?;
        let pat = self.secrets.get(GITHUB_PAT)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::AuthMissing,
                "conecta tu cuenta de GitHub en Ajustes para crear el repositorio",
            )
        })?;
        self.client.create_repo(&pat, name, private).await
    }

    /// Configura `origin`, crea el commit inicial si hace falta, guarda el
    /// vínculo en la base de datos y sube la rama actual al nuevo repositorio.
    pub fn attach_new_repository(
        &self,
        project_id: &str,
        created: &CreatedRepo,
        pat: &str,
    ) -> AppResult<ProjectRow> {
        let project = self
            .repo
            .find(project_id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))?;
        if project.github_owner.is_some() && project.github_repo.is_some() {
            return Err(AppError::new(
                ErrorCode::Config,
                "el proyecto ya está vinculado a un repositorio de GitHub",
            ));
        }
        let path = std::path::Path::new(&project.path);
        let repo = crate::git::scan::open_or_init(path, true)?;
        crate::git::ensure_initial_commit(&repo, "Initial commit", &created.owner)?;

        if repo.find_remote("origin").is_ok() {
            repo.remote_set_url("origin", &created.clone_url).map_err(|err| {
                crate::git::service::map_git_error(err, "actualizar remoto origin")
            })?;
        } else {
            repo.remote("origin", &created.clone_url).map_err(|err| {
                crate::git::service::map_git_error(err, "crear remoto origin")
            })?;
        }
        let branch = crate::git::service::head_branch_name(&repo)?
            .unwrap_or_else(|| "main".to_string());
        self.repo.set_github_remote(
            project_id,
            &created.owner,
            &created.name,
            &created.clone_url,
            Some(&branch),
        )?;
        crate::git::sync::push(&repo, Some(pat))?;
        self.repo
            .find(project_id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))
    }

    pub async fn pulls(
        &self,
        project_id: &str,
        state: &str,
    ) -> AppResult<Vec<PullRequestSummary>> {
        let (owner, repo, pat) = self.context(project_id)?;
        self.client.pulls(&pat, &owner, &repo, state).await
    }

    pub async fn pull_detail(
        &self,
        project_id: &str,
        number: u32,
    ) -> AppResult<PullRequestDetail> {
        let (owner, repo, pat) = self.context(project_id)?;
        self.client.pull_detail(&pat, &owner, &repo, number).await
    }

    pub async fn create_pull(
        &self,
        project_id: &str,
        input: &CreatePullRequest,
    ) -> AppResult<PullRequestSummary> {
        let (owner, repo, pat) = self.context(project_id)?;
        self.client.create_pull(&pat, &owner, &repo, input).await
    }

    pub async fn actions(
        &self,
        project_id: &str,
        limit: u32,
    ) -> AppResult<Vec<WorkflowRun>> {
        let (owner, repo, pat) = self.context(project_id)?;
        self.client.actions(&pat, &owner, &repo, limit).await
    }

    pub async fn releases(&self, project_id: &str) -> AppResult<Vec<ReleaseInfo>> {
        let (owner, repo, pat) = self.context(project_id)?;
        self.client.releases(&pat, &owner, &repo).await
    }

    pub async fn create_release(
        &self,
        project_id: &str,
        input: &CreateRelease,
    ) -> AppResult<ReleaseInfo> {
        let (owner, repo, pat) = self.context(project_id)?;
        self.client.create_release(&pat, &owner, &repo, input).await
    }

    pub async fn publish_release(
        &self,
        project_id: &str,
        tag: &str,
        name: &str,
        target_commitish: Option<&str>,
    ) -> AppResult<ReleaseInfo> {
        let project = self
            .repo
            .find(project_id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))?;
        let (owner, repo, pat) = self.context(project_id)?;
        let target = target_commitish.or(project.default_branch.as_deref());
        self.client
            .publish_release(&pat, &owner, &repo, tag, name, target)
            .await
    }

    pub async fn publish_release_with_assets(
        &self,
        project_id: &str,
        tag: &str,
        name: &str,
        target_commitish: Option<&str>,
        assets: &[ReleaseAsset],
        mobile: bool,
    ) -> AppResult<PublishedRelease> {
        self.publish_release_with_assets_progress(
            project_id,
            tag,
            name,
            target_commitish,
            assets,
            mobile,
            |_, _, _| {},
        )
        .await
    }

    pub async fn publish_release_with_assets_progress<F>(
        &self,
        project_id: &str,
        tag: &str,
        name: &str,
        target_commitish: Option<&str>,
        assets: &[ReleaseAsset],
        mobile: bool,
        on_progress: F,
    ) -> AppResult<PublishedRelease>
    where
        F: Fn(u8, &str, Option<&str>),
    {
        let project = self
            .repo
            .find(project_id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))?;
        let (owner, repo, pat) = self.context(project_id)?;
        let target = target_commitish.or(project.default_branch.as_deref());

        on_progress(24, "Creando release en GitHub…", Some(tag));
        let (release, upload_url) = self
            .client
            .publish_release_with_upload_url(&pat, &owner, &repo, tag, name, target)
            .await?;

        let mut uploads = assets.to_vec();
        let mut _temp_manifest_dir = None;

        let manifest = if mobile {
            Some(crate::publish::mobile_manifest(
                tag,
                &release.url,
                &release.created_at,
                &owner,
                &repo,
                assets,
            ))
        } else {
            crate::publish::latest_manifest(tag, &owner, &repo, assets)
        };

        if let Some((file_name, bytes)) = manifest {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join(&file_name);
            if let Err(error) = std::fs::write(&path, bytes) {
                return Err(AppError::new(
                    ErrorCode::Io,
                    "no se pudo preparar latest.json",
                )
                .with_details(error.to_string()));
            }
            uploads.push(ReleaseAsset {
                path,
                name: file_name,
            });
            _temp_manifest_dir = Some(dir);
        }

        let mut uploaded = Vec::new();
        let mut errors = Vec::new();

        if let Some(upload_url) = upload_url {
            let total = uploads.len().max(1);
            for (index, asset) in uploads.iter().enumerate() {
                let start_pct = (30 + (index * 65) / total).min(95) as u8;
                let stage = format!(
                    "Subiendo {} ({}/{})…",
                    asset.name,
                    index + 1,
                    uploads.len()
                );
                on_progress(start_pct, &stage, Some(&asset.name));
                match self
                    .client
                    .upload_asset(&pat, &upload_url, &asset.path, &asset.name)
                    .await
                {
                    Ok(name) => uploaded.push(name),
                    Err(error) => {
                        errors.push(format!("{}: {}", asset.name, error.message));
                    }
                }
                let done_pct = (30 + ((index + 1) * 65) / total).min(96) as u8;
                on_progress(done_pct, &stage, Some(&asset.name));
            }
        }

        on_progress(100, "Release publicada", Some(&release.tag));
        Ok(PublishedRelease {
            release,
            uploaded,
            errors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Db, NewProject};
    use crate::secrets::MemoryStore;

    fn service(owner: Option<&str>, repo_name: Option<&str>, pat: Option<&str>) -> GithubService {
        let db = Db::open_in_memory().unwrap();
        let projects = ProjectRepo::new(db);
        projects
            .insert(&NewProject {
                id: "p1".to_string(),
                name: "demo".to_string(),
                path: std::path::PathBuf::from("C:/demo"),
                remote_url: None,
                default_branch: Some("main".to_string()),
                github_owner: owner.map(str::to_string),
                github_repo: repo_name.map(str::to_string),
                github_id: None,
            })
            .unwrap();

        let secrets = Arc::new(MemoryStore::default());
        if let Some(pat) = pat {
            crate::secrets::SecretStore::set(secrets.as_ref(), GITHUB_PAT, pat).unwrap();
        }

        let client = GithubClient::with_api_base("http://127.0.0.1:1").unwrap();
        GithubService::new(projects, secrets, client)
    }

    #[test]
    fn attach_new_repository_sets_origin_links_and_pushes() {
        let dir = tempfile::tempdir().unwrap();
        let project_dir = dir.path().join("proyecto");
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::write(project_dir.join("README.md"), "hola\n").unwrap();
        git2::Repository::init(&project_dir).unwrap();
        let bare_dir = dir.path().join("remoto.git");
        git2::Repository::init_bare(&bare_dir).unwrap();

        let db = Db::open_in_memory().unwrap();
        let projects = ProjectRepo::new(db);
        projects
            .insert(&NewProject {
                id: "p1".to_string(),
                name: "proyecto".to_string(),
                path: project_dir.clone(),
                remote_url: None,
                default_branch: None,
                github_owner: None,
                github_repo: None,
                github_id: None,
            })
            .unwrap();
        let client = GithubClient::with_api_base("http://127.0.0.1:1").unwrap();
        let service = GithubService::new(
            projects,
            Arc::new(MemoryStore::default()),
            client,
        );
        let clone_url = format!(
            "file:///{}",
            bare_dir.to_string_lossy().replace('\\', "/")
        );
        let created = CreatedRepo {
            owner: "mla".to_string(),
            name: "proyecto".to_string(),
            clone_url: clone_url.clone(),
            html_url: "https://github.com/mla/proyecto".to_string(),
            default_branch: Some("main".to_string()),
        };

        let row = service
            .attach_new_repository("p1", &created, "pat")
            .unwrap();
        assert_eq!(row.github_owner.as_deref(), Some("mla"));
        assert_eq!(row.github_repo.as_deref(), Some("proyecto"));
        assert_eq!(row.remote_url.as_deref(), Some(clone_url.as_str()));
        let branch = row.default_branch.clone().unwrap();
        let bare = git2::Repository::open_bare(&bare_dir).unwrap();
        assert!(bare
            .find_reference(&format!("refs/heads/{branch}"))
            .is_ok());
    }

    #[test]
    fn project_without_github_is_rejected_before_network() {
        let service = service(None, None, Some("pat"));
        let err = pull_error_code(&service, "p1");
        assert_eq!(err, ErrorCode::Config);
    }

    #[test]
    fn missing_token_is_rejected() {
        let service = service(Some("mla"), Some("demo"), None);
        let err = pull_error_code(&service, "p1");
        assert_eq!(err, ErrorCode::AuthMissing);
    }

    fn pull_error_code(service: &GithubService, project_id: &str) -> ErrorCode {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime
            .block_on(service.pulls(project_id, "open"))
            .unwrap_err()
            .code
    }
}
