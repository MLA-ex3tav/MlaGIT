use std::sync::Arc;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::github_api::{
    CreatePullRequest, CreateRelease, PublishedRelease, PullRequestDetail, PullRequestSummary,
    ReleaseInfo, WorkflowRun,
};
use crate::domain::publish::ReleaseAsset;
use crate::projects::ProjectRepo;
use crate::secrets::{SecretStore, GITHUB_PAT};

use super::client::GithubClient;

#[derive(Clone)]
pub struct GithubService {
    repo: ProjectRepo,
    secrets: Arc<dyn SecretStore>,
    client: GithubClient,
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
        let project = self
            .repo
            .find(project_id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "proyecto no encontrado"))?;
        let (owner, repo, pat) = self.context(project_id)?;
        let target = target_commitish.or(project.default_branch.as_deref());

        let (release, upload_url) = self
            .client
            .publish_release_with_upload_url(&pat, &owner, &repo, tag, name, target)
            .await?;

        let mut uploads = assets.to_vec();
        let mut temp_manifest = None;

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
            let path = std::env::temp_dir().join(format!(
                "mlagit-{}-{file_name}",
                uuid::Uuid::new_v4()
            ));
            if let Err(error) = std::fs::write(&path, bytes) {
                return Err(AppError::new(
                    ErrorCode::Io,
                    "no se pudo preparar latest.json",
                )
                .with_details(error.to_string()));
            }
            uploads.push(ReleaseAsset {
                path: path.clone(),
                name: file_name,
            });
            temp_manifest = Some(path);
        }

        let mut uploaded = Vec::new();
        let mut errors = Vec::new();

        if let Some(upload_url) = upload_url {
            for asset in &uploads {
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
            }
        }

        if let Some(path) = temp_manifest {
            let _ = std::fs::remove_file(path);
        }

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
