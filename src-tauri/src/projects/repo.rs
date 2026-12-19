use crate::db::queries::{
    delete_project, find_project, find_project_by_path, insert_project, insert_project_with_links,
    list_projects, set_project_git_metadata, set_project_github, set_project_github_remote,
    set_project_icon, set_project_relocated, touch_project, upsert_provider_link,
    ProviderLinkInput,
};
use crate::db::{Db, NewProject, ProjectRow};
use crate::domain::error::AppResult;
use crate::domain::provider::ProviderId;
use crate::providers::{Confidence, Detection};

fn detection_to_link(detection: &Detection) -> ProviderLinkInput {
    let config_json = serde_json::json!({
        "sourceFile": detection.source_file,
        "confidence": detection.confidence,
    })
    .to_string();

    ProviderLinkInput {
        provider_id: detection.provider,
        external_id: detection.external_id.clone().unwrap_or_default(),
        external_label: detection.external_label.clone(),
        web_url: None,
        auto_detected: true,
        config_json: Some(config_json),
    }
}

/// Persistence boundary for projects and their provider links.
#[derive(Clone)]
pub struct ProjectRepo {
    db: Db,
}

impl ProjectRepo {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    pub fn insert(&self, project: &NewProject) -> AppResult<ProjectRow> {
        self.db.with(|conn| insert_project(conn, project))
    }

    pub fn list(&self) -> AppResult<Vec<ProjectRow>> {
        self.db.with(list_projects)
    }

    pub fn find(&self, id: &str) -> AppResult<Option<ProjectRow>> {
        self.db.with(|conn| find_project(conn, id))
    }

    pub fn find_by_path(&self, canonical: &str) -> AppResult<Option<ProjectRow>> {
        self.db.with(|conn| find_project_by_path(conn, canonical))
    }

    pub fn touch(&self, id: &str) -> AppResult<()> {
        self.db.with(|conn| touch_project(conn, id))
    }

    pub fn set_github(&self, id: &str, owner: &str, repo: &str) -> AppResult<()> {
        self.db
            .with(|conn| set_project_github(conn, id, owner, repo))
    }

    pub fn set_github_remote(
        &self,
        id: &str,
        owner: &str,
        repo: &str,
        remote_url: &str,
        default_branch: Option<&str>,
    ) -> AppResult<()> {
        self.db.with(|conn| {
            set_project_github_remote(conn, id, owner, repo, remote_url, default_branch)
        })
    }

    pub fn set_git_metadata(
        &self,
        id: &str,
        remote_url: Option<&str>,
        default_branch: Option<&str>,
        github_owner: Option<&str>,
        github_repo: Option<&str>,
    ) -> AppResult<()> {
        self.db.with(|conn| {
            set_project_git_metadata(
                conn,
                id,
                remote_url,
                default_branch,
                github_owner,
                github_repo,
            )
        })
    }

    pub fn set_relocated(
        &self,
        id: &str,
        path: &str,
        remote_url: Option<&str>,
        default_branch: Option<&str>,
        github_owner: Option<&str>,
        github_repo: Option<&str>,
    ) -> AppResult<()> {
        self.db.with(|conn| {
            set_project_relocated(
                conn,
                id,
                path,
                remote_url,
                default_branch,
                github_owner,
                github_repo,
            )
        })
    }

    pub fn set_icon(&self, id: &str, icon_path: Option<&str>) -> AppResult<()> {
        self.db
            .with(|conn| set_project_icon(conn, id, icon_path))
    }

    pub fn remove(&self, id: &str) -> AppResult<()> {
        self.db.with(|conn| delete_project(conn, id))
    }

    /// Persists a project and every detection in one transaction.
    pub fn insert_with_links(
        &self,
        project: &NewProject,
        detections: &[Detection],
    ) -> AppResult<ProjectRow> {
        let links: Vec<ProviderLinkInput> = detections.iter().map(detection_to_link).collect();
        self.db
            .with(|conn| insert_project_with_links(conn, project, &links))
    }

    /// Persists a detection. Detections without a provider id are stored with
    /// an empty `external_id` meaning "detected, pending resolution by name".
    pub fn link_provider(&self, project_id: &str, detection: &Detection) -> AppResult<String> {
        let input = detection_to_link(detection);
        self.db
            .with(|conn| upsert_provider_link(conn, project_id, &input))
    }

    /// Rebuilds the detection DTOs persisted for a project.
    pub fn detections(&self, project_id: &str) -> AppResult<Vec<Detection>> {
        let raw: Vec<(String, String, Option<String>, Option<String>)> = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT provider_id, external_id, external_label, config_json
                 FROM provider_links WHERE project_id = ?1 ORDER BY provider_id",
            )?;
            let rows = stmt
                .query_map([project_id], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })?;

        let mut detections = Vec::new();
        for (provider, external_id, external_label, config_json) in raw {
            let Ok(provider_id) = provider.parse::<ProviderId>() else {
                continue;
            };
            let parsed = config_json
                .as_deref()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok());
            let source_file = parsed
                .as_ref()
                .and_then(|value| value.get("sourceFile"))
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string();
            let confidence = match parsed
                .as_ref()
                .and_then(|value| value.get("confidence"))
                .and_then(|value| value.as_str())
            {
                Some("exact") => Confidence::Exact,
                _ => Confidence::NameOnly,
            };

            detections.push(Detection {
                provider: provider_id,
                source_file,
                external_id: if external_id.is_empty() {
                    None
                } else {
                    Some(external_id)
                },
                external_label,
                confidence,
            });
        }
        Ok(detections)
    }

    pub fn count_links(&self, project_id: &str) -> AppResult<i64> {        self.db.with(|conn| {
            Ok(conn.query_row(
                "SELECT count(*) FROM provider_links WHERE project_id = ?1",
                [project_id],
                |row| row.get(0),
            )?)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::error::ErrorCode;
    use crate::domain::provider::ProviderId;
    use crate::providers::Confidence;
    use std::path::PathBuf;

    fn repo() -> ProjectRepo {
        ProjectRepo::new(Db::open_in_memory().unwrap())
    }

    fn project(name: &str, path: &str) -> NewProject {
        NewProject {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string(),
            path: PathBuf::from(path),
            remote_url: Some(format!("https://github.com/mla/{name}.git")),
            default_branch: Some("main".to_string()),
            github_owner: Some("mla".to_string()),
            github_repo: Some(name.to_string()),
            github_id: None,
        }
    }

    fn detection(provider: ProviderId, external_id: Option<&str>) -> Detection {
        Detection {
            provider,
            source_file: "vercel.json".to_string(),
            external_id: external_id.map(str::to_string),
            external_label: external_id.map(str::to_string),
            confidence: if external_id.is_some() {
                Confidence::Exact
            } else {
                Confidence::NameOnly
            },
        }
    }

    #[test]
    fn insert_is_idempotent_by_path() {
        let repo = repo();
        repo.insert(&project("demo", "C:/demo")).unwrap();
        let err = repo.insert(&project("otro", "C:/demo")).unwrap_err();
        assert_eq!(err.code, ErrorCode::Config);
    }

    #[test]
    fn link_twice_keeps_single_deploy_row() {
        let repo = repo();
        let stored = repo.insert(&project("demo", "C:/demo")).unwrap();
        repo.link_provider(&stored.id, &detection(ProviderId::Vercel, Some("prj_1")))
            .unwrap();
        repo.link_provider(&stored.id, &detection(ProviderId::Vercel, Some("prj_1")))
            .unwrap();

        assert_eq!(repo.count_links(&stored.id).unwrap(), 1);
        let statuses: i64 = repo
            .db
            .with(|conn| {
                Ok(conn.query_row("SELECT count(*) FROM deploy_status", [], |row| row.get(0))?)
            })
            .unwrap();
        assert_eq!(statuses, 1);
    }

    #[test]
    fn link_without_external_id_is_stored_pending() {
        let repo = repo();
        let stored = repo.insert(&project("demo", "C:/demo")).unwrap();
        repo.link_provider(&stored.id, &detection(ProviderId::Vercel, None))
            .unwrap();

        let external_id: String = repo
            .db
            .with(|conn| {
                Ok(conn.query_row(
                    "SELECT external_id FROM provider_links WHERE project_id = ?1",
                    [&stored.id],
                    |row| row.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(external_id, "");
    }

    #[test]
    fn list_keeps_stable_order_after_touch() {
        let repo = repo();
        let first = repo.insert(&project("a", "C:/a")).unwrap();
        let second = repo.insert(&project("b", "C:/b")).unwrap();
        repo.touch(&second.id).unwrap();

        let listed = repo.list().unwrap();
        assert_eq!(listed[0].id, first.id);
        assert_eq!(listed[1].id, second.id);
    }

    #[test]
    fn find_by_path_returns_registered_project() {
        let repo = repo();
        let stored = repo.insert(&project("demo", "C:/demo")).unwrap();
        assert_eq!(
            repo.find_by_path("C:/demo").unwrap().map(|p| p.id),
            Some(stored.id.clone())
        );
        assert!(repo.find_by_path("C:/nope").unwrap().is_none());
    }
}
