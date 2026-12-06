use std::path::{Path, PathBuf};

use git2::build::RepoBuilder;
use git2::{Cred, FetchOptions, RemoteCallbacks};

use crate::domain::error::{AppError, AppResult, ErrorCode};

/// GitHub repo names are `owner/name` with a conservative charset. Validated
/// before any filesystem or network work.
pub fn validate_repo_full_name(full_name: &str) -> AppResult<()> {
    let trimmed = full_name.trim();
    let re = regex::Regex::new(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$").expect("valid regex");
    let parts = trimmed.split_once('/');
    let has_valid_parts = matches!(parts, Some((owner, repo))
        if owner != "." && owner != ".." && repo != "." && repo != "..");
    if !re.is_match(trimmed) || !has_valid_parts {
        return Err(AppError::new(
            ErrorCode::Config,
            "el nombre del repositorio debe tener la forma owner/repo",
        )
        .with_details(trimmed.to_string()));
    }
    Ok(())
}

/// Clones over HTTPS (or a test `file://` URL) into `dest`. `dest` must not
/// exist or be empty.
pub fn clone_with_url(url: &str, dest: &Path, pat: Option<&str>) -> AppResult<PathBuf> {
    if dest.exists() {
        let mut entries = std::fs::read_dir(dest)?;
        if entries.next().is_some() {
            return Err(AppError::new(
                ErrorCode::Io,
                "la carpeta destino ya existe y no está vacía",
            )
            .with_details(dest.display().to_string()));
        }
    } else if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let token = pat.map(str::to_string);
    let mut callbacks = RemoteCallbacks::new();
    callbacks.credentials(move |_url, _username, _allowed| match &token {
        Some(token) => Cred::userpass_plaintext("x-access-token", token),
        None => Cred::default(),
    });

    let mut fetch_options = FetchOptions::new();
    fetch_options.remote_callbacks(callbacks);

    let mut builder = RepoBuilder::new();
    builder.fetch_options(fetch_options);

    builder.clone(url, dest).map_err(|err| {
        let message = err.message().to_lowercase();
        let code = if message.contains("authentication")
            || message.contains("401")
            || message.contains("403")
        {
            ErrorCode::GitAuth
        } else {
            ErrorCode::Network
        };
        let error = AppError::new(code, "no se pudo clonar el repositorio")
            .with_details(err.to_string());
        if code == ErrorCode::Network {
            error.retryable()
        } else {
            error
        }
    })?;

    dunce::canonicalize(dest).map_err(|_| {
        AppError::new(ErrorCode::Io, "el clon se completó pero la carpeta no es accesible")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn commit_file(repo: &git2::Repository) {
        fs::write(repo.workdir().unwrap().join("a.txt"), "hola").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("a.txt")).unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let signature = git2::Signature::now("Test", "test@example.com").unwrap();
        repo.commit(Some("HEAD"), &signature, &signature, "init", &tree, &[])
            .unwrap();
    }

    fn file_url(path: &Path) -> String {
        format!("file:///{}", path.to_string_lossy().replace('\\', "/"))
    }

    #[test]
    fn clones_from_a_local_origin() {
        let source = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(source.path()).unwrap();
        commit_file(&repo);

        let target = tempfile::tempdir().unwrap();
        let dest = target.path().join("clon");
        let cloned = clone_with_url(&file_url(source.path()), &dest, None).unwrap();

        assert!(cloned.join(".git").exists());
        assert_eq!(fs::read_to_string(cloned.join("a.txt")).unwrap(), "hola");
    }

    #[test]
    fn rejects_non_empty_destination() {
        let source = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(source.path()).unwrap();
        commit_file(&repo);

        let target = tempfile::tempdir().unwrap();
        let dest = target.path().join("ocupado");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("x"), "x").unwrap();

        let err = clone_with_url(&file_url(source.path()), &dest, None).unwrap_err();
        assert_eq!(err.code, ErrorCode::Io);
    }

    #[test]
    fn validates_repo_full_name() {
        for valid in ["mla/demo", "Mla-Ex/r.git", "a_b/c.d"] {
            assert!(validate_repo_full_name(valid).is_ok(), "{valid}");
        }
        for invalid in ["", "demo", "../r", "a/b/c", "a b/c", "a//b"] {
            assert!(validate_repo_full_name(invalid).is_err(), "{invalid}");
        }
    }
}
