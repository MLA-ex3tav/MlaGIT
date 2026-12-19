use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use git2::Repository;
use serde_json::Value as JsonValue;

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
    // Una carpeta sin repositorio Git también es un proyecto válido: se puede
    // inicializar más adelante. Si no hay repo, no hay remoto ni branch aún.
    let (remote_url, default_branch) = match Repository::open(&root) {
        Ok(repo) => {
            let remote_url = repo
                .find_remote("origin")
                .ok()
                .and_then(|remote| remote.url().ok().map(|url| sanitize_remote(url)));
            let default_branch = repo
                .head()
                .ok()
                .and_then(|head| head.shorthand().ok().map(|name| name.to_string()));
            (remote_url, default_branch)
        }
        Err(_) => (None, None),
    };
    let github = remote_url
        .as_deref()
        .and_then(parse_remote)
        .or_else(|| github_from_manifests(&root));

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

/// Detects a GitHub repository from the project manifests when the Git remote
/// is missing. Electron's `build.publish`, `repository` and `homepage` in
/// `package.json`, plus Cargo's `package.repository`, are supported.
pub fn github_from_manifests(root: &Path) -> Option<GithubRepoRef> {
    github_from_package_json(root).or_else(|| github_from_cargo(root))
}

fn github_from_package_json(root: &Path) -> Option<GithubRepoRef> {
    let bytes = read_manifest(&root.join("package.json"))?;
    let json: JsonValue = serde_json::from_slice(&bytes).ok()?;

    if let Some(repository) = json.get("repository") {
        if let Some(parsed) = parse_repository_value(repository) {
            return Some(parsed);
        }
    }

    if let Some(publish) = json
        .get("build")
        .and_then(|build| build.get("publish"))
    {
        if let Some(parsed) = parse_publish_value(publish) {
            return Some(parsed);
        }
    }

    json.get("homepage")
        .and_then(JsonValue::as_str)
        .and_then(parse_github_url)
}

fn github_from_cargo(root: &Path) -> Option<GithubRepoRef> {
    let text = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let value: toml::Value = toml::from_str(&text).ok()?;
    let repository = value.get("package")?.get("repository")?.as_str()?;
    parse_github_url(repository)
}

fn read_manifest(path: &Path) -> Option<Vec<u8>> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_CONFIG_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

fn parse_github_url(raw: &str) -> Option<GithubRepoRef> {
    let trimmed = raw.trim().trim_start_matches("git+");
    if let Some(shorthand) = trimmed.strip_prefix("github:") {
        return repo_full_name(shorthand);
    }
    parse_remote(trimmed).or_else(|| repo_full_name(trimmed))
}

fn repo_full_name(value: &str) -> Option<GithubRepoRef> {
    let (owner, repo) = value.trim().split_once('/')?;
    if repo.contains('/') {
        return None;
    }
    repo_ref(owner, repo)
}

fn parse_repository_value(value: &JsonValue) -> Option<GithubRepoRef> {
    let url = match value {
        JsonValue::String(url) => url.as_str(),
        JsonValue::Object(fields) => fields.get("url")?.as_str()?,
        _ => return None,
    };
    parse_github_url(url)
}

fn parse_publish_value(value: &JsonValue) -> Option<GithubRepoRef> {
    let candidates = match value {
        JsonValue::Array(items) => items.as_slice(),
        JsonValue::Object(_) => std::slice::from_ref(value),
        _ => return None,
    };

    for candidate in candidates {
        let provider = candidate.get("provider").and_then(JsonValue::as_str);
        if !provider
            .map(|provider| provider.eq_ignore_ascii_case("github"))
            .unwrap_or(false)
        {
            continue;
        }
        let Some(owner) = candidate.get("owner").and_then(JsonValue::as_str) else {
            continue;
        };
        let Some(repo) = candidate.get("repo").and_then(JsonValue::as_str) else {
            continue;
        };
        if let Some(parsed) = repo_ref(owner, repo) {
            return Some(parsed);
        }
    }
    None
}

fn repo_ref(owner: &str, repo: &str) -> Option<GithubRepoRef> {
    fn valid(value: &str) -> bool {
        !value.is_empty()
            && value
                .chars()
                .all(|character| {
                    character.is_ascii_alphanumeric()
                        || matches!(character, '-' | '_' | '.')
                })
    }

    let owner = owner.trim();
    let repo = repo.trim();
    if valid(owner) && valid(repo) {
        Some(GithubRepoRef {
            owner: owner.to_string(),
            repo: repo.to_string(),
        })
    } else {
        None
    }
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
    fn scan_links_github_from_electron_publish_config() {
        let (dir, _repo) = temp_repo();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"build":{"publish":{"provider":"github","owner":"mla","repo":"demo"}}}"#,
        )
        .unwrap();

        let scan = scan(dir.path(), &[]).unwrap();
        assert_eq!(scan.github.unwrap().full_name(), "mla/demo");
    }

    #[test]
    fn scan_links_github_from_repository_url() {
        let (dir, _repo) = temp_repo();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"repository":"git+https://github.com/mla/demo.git"}"#,
        )
        .unwrap();

        let scan = scan(dir.path(), &[]).unwrap();
        assert_eq!(scan.github.unwrap().full_name(), "mla/demo");
    }

    #[test]
    fn remote_takes_precedence_over_manifest() {
        let (dir, repo) = temp_repo();
        repo.remote("origin", "https://github.com/otro/r.git").unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"build":{"publish":{"provider":"github","owner":"mla","repo":"demo"}}}"#,
        )
        .unwrap();

        let scan = scan(dir.path(), &[]).unwrap();
        assert_eq!(scan.github.unwrap().full_name(), "otro/r");
    }

    #[test]
    fn scan_links_github_from_cargo_repository() {
        let (dir, _repo) = temp_repo();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nrepository = \"https://github.com/mla/demo\"\n",
        )
        .unwrap();

        let scan = scan(dir.path(), &[]).unwrap();
        assert_eq!(scan.github.unwrap().full_name(), "mla/demo");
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
