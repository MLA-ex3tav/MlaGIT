use serde::{Deserialize, Serialize};

/// A project registered in the app. Path is always canonical.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub remote_url: Option<String>,
    pub default_branch: Option<String>,
    pub github_owner: Option<String>,
    pub github_repo: Option<String>,
    pub created_at: String,
    pub last_opened_at: Option<String>,
    /// `false` cuando la carpeta registrada todavía no es un repositorio Git.
    pub is_git_repo: Option<bool>,
    /// `false` cuando la carpeta registrada ya no existe en el disco.
    pub path_exists: Option<bool>,
    /// `true` cuando el proyecto usa un icono elegido por el usuario.
    pub has_custom_icon: Option<bool>,
}

/// Reference to a GitHub repository in `owner/repo` form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GithubRepoRef {
    pub owner: String,
    pub repo: String,
}

impl GithubRepoRef {
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }
}
