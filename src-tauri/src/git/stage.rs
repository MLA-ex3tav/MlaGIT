use std::collections::HashSet;
use std::path::Path;

use git2::{ApplyLocation, ApplyOptions, DiffOptions, Repository};

use crate::domain::error::{AppError, AppResult, ErrorCode};

use super::service::{head_commit, map_git_error};

pub fn stage_paths(repo: &Repository, paths: &[String]) -> AppResult<()> {
    let workdir = repo.workdir().ok_or_else(|| {
        AppError::new(ErrorCode::GitNotRepo, "el repositorio no tiene worktree")
    })?;
    let mut index = repo.index().map_err(|err| map_git_error(err, "abrir index"))?;

    for path in paths {
        validate_rel_path(path)?;
        let full = workdir.join(path);
        if full.exists() {
            index
                .add_path(Path::new(path))
                .map_err(|err| map_git_error(err, "stagear archivo"))?;
        } else {
            index
                .remove_path(Path::new(path))
                .map_err(|err| map_git_error(err, "stagear borrado"))?;
        }
    }

    index.write().map_err(|err| map_git_error(err, "guardar index"))?;
    Ok(())
}

pub fn unstage_paths(repo: &Repository, paths: &[String]) -> AppResult<()> {
    for path in paths {
        validate_rel_path(path)?;
    }

    let head = head_commit(repo)?;
    let target = head.as_ref().map(|commit| commit.as_object());
    let specs: Vec<&str> = paths.iter().map(String::as_str).collect();

    repo.reset_default(target, specs)
        .map_err(|err| map_git_error(err, "quitar del stage"))?;
    Ok(())
}

/// Applies only the selected hunks of one file to the index.
pub fn stage_hunks(repo: &Repository, path: &str, hunk_ids: &[u32]) -> AppResult<()> {
    validate_rel_path(path)?;
    let wanted: HashSet<u32> = hunk_ids.iter().copied().collect();
    if wanted.is_empty() {
        return Ok(());
    }

    let mut options = DiffOptions::new();
    options
        .pathspec(path)
        .context_lines(3)
        .include_untracked(true);

    let diff = repo
        .diff_index_to_workdir(None, Some(&mut options))
        .map_err(|err| map_git_error(err, "diff para stage parcial"))?;

    let mut seen = 0u32;
    let mut apply_options = ApplyOptions::new();
    apply_options.hunk_callback(|_| {
        let id = seen;
        seen += 1;
        wanted.contains(&id)
    });

    repo.apply(&diff, ApplyLocation::Index, Some(&mut apply_options))
        .map_err(|err| map_git_error(err, "stagear hunks"))?;
    Ok(())
}

pub(crate) fn validate_rel_path(path: &str) -> AppResult<()> {
    if path.is_empty()
        || path.starts_with('/')
        || path.contains("..")
        || path.contains('\\')
        || path.contains(':')
    {
        return Err(AppError::new(
            ErrorCode::Config,
            "ruta de archivo inválida",
        )
        .with_details(path.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::diff::{staged_diff, worktree_diff};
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

    fn repo_with_file() -> (tempfile::TempDir, git2::Repository) {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let content: String = (1..=20).map(|n| format!("linea {n}\n")).collect();
        fs::write(dir.path().join("a.txt"), content).unwrap();
        commit_all(&repo, "init");
        (dir, repo)
    }

    #[test]
    fn stages_and_unstages_a_single_file() {
        let (dir, repo) = repo_with_file();
        fs::write(dir.path().join("a.txt"), "cambiada\n").unwrap();

        stage_paths(&repo, &["a.txt".to_string()]).unwrap();
        assert_eq!(staged_diff(&repo, None).unwrap().len(), 1);
        assert!(worktree_diff(&repo, None).unwrap().is_empty());

        unstage_paths(&repo, &["a.txt".to_string()]).unwrap();
        assert!(staged_diff(&repo, None).unwrap().is_empty());
        assert_eq!(worktree_diff(&repo, None).unwrap().len(), 1);
    }

    #[test]
    fn stages_only_the_selected_hunk() {
        let (dir, repo) = repo_with_file();
        let mut lines: Vec<String> = (1..=20).map(|n| format!("linea {n}\n")).collect();
        lines[1] = "linea 2 cambiada\n".to_string();
        lines[17] = "linea 18 cambiada\n".to_string();
        fs::write(dir.path().join("a.txt"), lines.concat()).unwrap();

        let hunks = worktree_diff(&repo, Some("a.txt")).unwrap()[0].hunks.len();
        assert_eq!(hunks, 2, "el fixture debe producir dos hunks");

        stage_hunks(&repo, "a.txt", &[0]).unwrap();

        let staged = staged_diff(&repo, Some("a.txt")).unwrap();
        assert_eq!(staged[0].hunks.len(), 1);
        assert_eq!(staged[0].additions, 1);

        let pending = worktree_diff(&repo, Some("a.txt")).unwrap();
        assert_eq!(pending[0].hunks.len(), 1);
        assert_eq!(pending[0].additions, 1);
    }

    #[test]
    fn rejects_path_traversal() {
        let (_dir, repo) = repo_with_file();
        let err = stage_paths(&repo, &["../secreto".to_string()]).unwrap_err();
        assert_eq!(err.code, ErrorCode::Config);
    }

    #[test]
    fn stages_deleted_file() {
        let (dir, repo) = repo_with_file();
        fs::remove_file(dir.path().join("a.txt")).unwrap();
        stage_paths(&repo, &["a.txt".to_string()]).unwrap();

        let staged = staged_diff(&repo, None).unwrap();
        assert_eq!(staged.len(), 1);
        assert_eq!(staged[0].kind, crate::domain::git::FileChangeKind::Deleted);
    }
}
