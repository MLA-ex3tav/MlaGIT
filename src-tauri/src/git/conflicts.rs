use std::path::Path;

use git2::{Index, IndexConflict, Repository};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::git::ConflictFile;

use super::service::map_git_error;
use super::stage::validate_rel_path;

pub fn list(repo: &Repository) -> AppResult<Vec<ConflictFile>> {
    let index = repo.index().map_err(|err| map_git_error(err, "abrir index"))?;
    let mut files = Vec::new();

    for item in index
        .conflicts()
        .map_err(|err| map_git_error(err, "leer conflictos"))?
    {
        let conflict = item.map_err(|err| map_git_error(err, "leer conflicto"))?;
        files.push(ConflictFile {
            path: conflict_path(&conflict),
            has_ours: conflict.our.is_some(),
            has_theirs: conflict.their.is_some(),
            has_ancestor: conflict.ancestor.is_some(),
        });
    }

    files.sort_by(|a, b| a.path.cmp(&b.path));
    files.dedup_by(|a, b| a.path == b.path);
    Ok(files)
}

/// Rewrites the file with ours/theirs and stages it at stage 0.
pub fn resolve(repo: &Repository, path: &str, ours: bool) -> AppResult<()> {
    let workdir = repo.workdir().ok_or_else(|| {
        AppError::new(ErrorCode::GitNotRepo, "el repositorio no tiene worktree")
    })?;
    let mut index = repo.index().map_err(|err| map_git_error(err, "abrir index"))?;

    let conflicts: Vec<IndexConflict> = index
        .conflicts()
        .map_err(|err| map_git_error(err, "leer conflictos"))?
        .collect::<Result<_, _>>()
        .map_err(|err| map_git_error(err, "leer conflicto"))?;

    let conflict = conflicts
        .iter()
        .find(|conflict| conflict_path(conflict) == path)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound, "conflicto no encontrado"))?;

    let chosen = if ours {
        &conflict.our
    } else {
        &conflict.their
    };

    let full_path = workdir.join(path);
    match chosen {
        Some(entry) => {
            let blob = repo
                .find_blob(entry.id)
                .map_err(|err| map_git_error(err, "leer versión del conflicto"))?;
            if let Some(parent) = full_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&full_path, blob.content())?;
            index
                .add_path(Path::new(path))
                .map_err(|err| map_git_error(err, "marcar conflicto resuelto"))?;
        }
        None => {
            let _ = std::fs::remove_file(&full_path);
            index
                .remove_path(Path::new(path))
                .map_err(|err| map_git_error(err, "resolver borrado"))?;
        }
    }

    index.write().map_err(|err| map_git_error(err, "guardar index"))?;
    Ok(())
}

pub(crate) fn conflict_paths(index: &Index) -> AppResult<Vec<String>> {    let mut paths: Vec<String> = index
        .conflicts()
        .map_err(|err| map_git_error(err, "leer conflictos"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| map_git_error(err, "leer conflicto"))?
        .iter()
        .map(conflict_path)
        .collect();

    paths.sort();
    paths.dedup();
    Ok(paths)
}

fn conflict_path(conflict: &IndexConflict) -> String {
    conflict
        .our
        .as_ref()
        .or(conflict.their.as_ref())
        .or(conflict.ancestor.as_ref())
        .map(|entry| String::from_utf8_lossy(&entry.path).into_owned())
        .unwrap_or_default()
}

/// Reads the conflicted file (with conflict markers) for manual editing.
pub fn read_conflicted(repo: &Repository, path: &str) -> AppResult<String> {
    validate_rel_path(path)?;
    ensure_conflicted(repo, path)?;
    let workdir = repo.workdir().ok_or_else(|| {
        AppError::new(ErrorCode::GitNotRepo, "el repositorio no tiene worktree")
    })?;
    let bytes = std::fs::read(workdir.join(path)).map_err(|err| {
        AppError::new(ErrorCode::NotFound, "no se pudo leer el archivo en conflicto")
            .with_details(err.to_string())
    })?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Writes the manually resolved content and stages it.
pub fn resolve_manual(repo: &Repository, path: &str, content: &str) -> AppResult<()> {
    validate_rel_path(path)?;
    ensure_conflicted(repo, path)?;
    let workdir = repo.workdir().ok_or_else(|| {
        AppError::new(ErrorCode::GitNotRepo, "el repositorio no tiene worktree")
    })?;
    let full_path = workdir.join(path);
    if let Some(parent) = full_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&full_path, content)?;

    let mut index = repo
        .index()
        .map_err(|err| map_git_error(err, "abrir index"))?;
    index
        .add_path(Path::new(path))
        .map_err(|err| map_git_error(err, "marcar conflicto resuelto"))?;
    index
        .write()
        .map_err(|err| map_git_error(err, "guardar index"))?;
    Ok(())
}

fn ensure_conflicted(repo: &Repository, path: &str) -> AppResult<()> {
    let index = repo
        .index()
        .map_err(|err| map_git_error(err, "abrir index"))?;
    let conflicted = conflict_paths(&index)?
        .iter()
        .any(|candidate| candidate == path);
    if conflicted {
        Ok(())
    } else {
        Err(AppError::new(
            ErrorCode::NotFound,
            "el archivo no está en conflicto",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn commit_all(repo: &git2::Repository, message: &str) {
        let mut index = repo.index().unwrap();
        index
            .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
            .unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let signature = git2::Signature::now("Test", "test@example.com").unwrap();
        let parents: Vec<git2::Commit<'_>> = repo
            .head()
            .ok()
            .and_then(|head| head.peel_to_commit().ok())
            .into_iter()
            .collect();
        let refs: Vec<&git2::Commit<'_>> = parents.iter().collect();
        repo.commit(Some("HEAD"), &signature, &signature, message, &tree, &refs)
            .unwrap();
    }

    fn conflict_repo() -> (tempfile::TempDir, git2::Repository) {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "base\n").unwrap();
        commit_all(&repo, "base");
        let main = repo.head().unwrap().shorthand().unwrap().to_string();

        super::super::branches::create(&repo, "feature", true).unwrap();
        fs::write(dir.path().join("a.txt"), "feature\n").unwrap();
        commit_all(&repo, "feature");

        super::super::branches::checkout_branch(&repo, &main).unwrap();
        fs::write(dir.path().join("a.txt"), "main\n").unwrap();
        commit_all(&repo, "main");

        let result = super::super::branches::merge(&repo, "feature").unwrap();
        assert_eq!(result.outcome, crate::domain::git::SyncOutcome::Conflicted);
        (dir, repo)
    }

    #[test]
    fn reads_conflict_markers_and_resolves_manually() {
        let (dir, repo) = conflict_repo();

        let content = read_conflicted(&repo, "a.txt").unwrap();
        assert!(content.contains("<<<<<<<"));
        assert!(content.contains("======="));

        resolve_manual(&repo, "a.txt", "resuelto\n").unwrap();
        assert!(list(&repo).unwrap().is_empty());
        assert_eq!(
            fs::read_to_string(dir.path().join("a.txt")).unwrap(),
            "resuelto\n"
        );
    }

    #[test]
    fn manual_resolution_requires_a_real_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let error = resolve_manual(&repo, "a.txt", "x").unwrap_err();
        assert_eq!(error.code, ErrorCode::NotFound);
    }
}
