use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use git2::Repository;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::project::GithubRepoRef;

use super::remote::{parse_remote, sanitize_remote};

/// Maximum size read from a single config file while scanning.
const MAX_CONFIG_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoScan {
    pub root: PathBuf,
    pub remote_url: Option<String>,
    pub github: Option<GithubRepoRef>,
    pub default_branch: Option<String>,
    pub files: BTreeMap<String, String>,
}

/// Canonicalizes an existing directory. `dunce` strips the Windows `\\?\`
/// prefix so stored paths stay readable while still resolving `..` and links.
pub fn canonical_project_path(path: &Path) -> AppResult<PathBuf> {
    let canonical = dunce::canonicalize(path)
        .map_err(|_| AppError::new(ErrorCode::Io, "la ruta no existe o no es accesible"))?;
    if !canonical.is_dir() {
        return Err(AppError::new(
            ErrorCode::Io,
            "la ruta seleccionada no es un directorio",
        ));
    }
    Ok(canonical)
}

pub fn open_or_init(path: &Path, init: bool) -> AppResult<Repository> {
    match Repository::open(path) {
        Ok(repo) => Ok(repo),
        Err(_open_error) if init => Repository::init(path).map_err(|err| {
            AppError::new(ErrorCode::GitNotRepo, "no se pudo inicializar el repositorio")
                .with_details(err.to_string())
        }),
        Err(open_error) => Err(
            AppError::new(ErrorCode::GitNotRepo, "la carpeta no es un repositorio Git")
                .with_details(open_error.to_string()),
        ),
    }
}

pub fn scan(path: &Path, config_files: &[&str]) -> AppResult<RepoScan> {
    let root = canonical_project_path(path)?;
    let repo = open_or_init(&root, false)?;

    let remote_url = repo
        .find_remote("origin")
        .ok()
        .and_then(|remote| remote.url().ok().map(|url| sanitize_remote(url)));
    let github = remote_url.as_deref().and_then(parse_remote);
    let default_branch = repo
        .head()
        .ok()
        .and_then(|head| head.shorthand().ok().map(|name| name.to_string()));

    let mut files = BTreeMap::new();
    for relative in config_files {
        let candidate = root.join(relative);
        match std::fs::metadata(&candidate) {
            Ok(metadata) if metadata.is_file() && metadata.len() <= MAX_CONFIG_BYTES => {}
            _ => continue,
        }
        let bytes = match std::fs::read(&candidate) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        files.insert((*relative).to_string(), String::from_utf8_lossy(&bytes).into_owned());
    }

    Ok(RepoScan {
        root,
        remote_url,
        github,
        default_branch,
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use git2::Repository;

    fn temp_repo() -> (tempfile::TempDir, Repository) {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        (dir, repo)
    }

    #[test]
    fn scan_reads_remote_default_branch_and_requested_files() {
        let (dir, repo) = temp_repo();
        repo.remote("origin", "https://github.com/o/r.git").unwrap();
        std::fs::write(dir.path().join("vercel.json"), "{}").unwrap();
        std::fs::write(dir.path().join("otro.txt"), "x").unwrap();

        let scan = scan(dir.path(), &["vercel.json"]).unwrap();
        assert_eq!(scan.github.unwrap().full_name(), "o/r");
        assert!(scan.files.contains_key("vercel.json"));
        assert!(!scan.files.contains_key("otro.txt"));
        assert_eq!(scan.files["vercel.json"], "{}");
    }

    #[test]
    fn scan_works_with_spaces_and_unicode_in_path() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("proyecto ñandú con espacios");
        std::fs::create_dir(&folder).unwrap();
        Repository::init(&folder).unwrap();

        let scan = scan(&folder, &[]).unwrap();
        assert!(scan.root.ends_with("proyecto ñandú con espacios"));
        assert!(scan.github.is_none());
    }

    #[test]
    fn scan_rejects_missing_or_file_paths() {
        let dir = tempfile::tempdir().unwrap();
        assert!(scan(&dir.path().join("nope"), &[]).is_err());

        let file = dir.path().join("file.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(scan(&file, &[]).is_err());
    }

    #[test]
    fn scan_ignores_oversized_config() {
        let (dir, _) = temp_repo();
        std::fs::write(dir.path().join("big.json"), vec![b'x'; 300 * 1024]).unwrap();
        let scan = scan(dir.path(), &["big.json"]).unwrap();
        assert!(!scan.files.contains_key("big.json"));
    }

    #[test]
    fn dotdot_segments_resolve_to_the_same_canonical_path() {
        let dir = tempfile::tempdir().unwrap();
        let inside = dir.path().join("sub");
        std::fs::create_dir(&inside).unwrap();
        let roundabout = inside.join("..").join("sub");
        assert_eq!(
            canonical_project_path(&inside).unwrap(),
            canonical_project_path(&roundabout).unwrap()
        );
    }
}
