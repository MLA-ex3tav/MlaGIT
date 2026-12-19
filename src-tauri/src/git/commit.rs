use git2::{Oid, Repository};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::git::CommitResult;

use super::service::{head_commit, map_git_error};

pub fn commit(repo: &Repository, message: &str, amend: bool) -> AppResult<CommitResult> {    let message = message.trim();
    if message.is_empty() {
        return Err(AppError::new(
            ErrorCode::Config,
            "el mensaje del commit no puede estar vacío",
        ));
    }

    let head = head_commit(repo)?;
    let parent_ids: Vec<Oid> = match &head {
        Some(head) if amend => head.parent_ids().collect(),
        Some(head) => vec![head.id()],
        None if amend => {
            return Err(AppError::new(
                ErrorCode::Config,
                "no hay commit que enmendar",
            ));
        }
        None => Vec::new(),
    };

    let oid = if amend {
        let oid = create_commit_object(repo, message, &parent_ids)?;
        move_head(repo, oid)?;
        oid
    } else {
        create_commit(repo, message, &parent_ids)?
    };
    let commit = repo
        .find_commit(oid)
        .map_err(|err| map_git_error(err, "leer commit creado"))?;
    let short_sha = commit
        .id()
        .to_string()
        .chars()
        .take(7)
        .collect::<String>();

    Ok(CommitResult {
        sha: oid.to_string(),
        short_sha,
        summary: commit
            .summary()
            .ok()
            .flatten()
            .unwrap_or_default()
            .to_string(),
        files_changed: files_changed(repo, &commit)?,
    })
}

/// Asegura que el repositorio tenga al menos un commit para poder subirlo a un
/// remoto recién creado. Usa una identidad local de respaldo si Git no tiene
/// `user.name`/`user.email` configurados.
pub fn ensure_initial_commit(
    repo: &Repository,
    message: &str,
    fallback_name: &str,
) -> AppResult<()> {
    if head_commit(repo)?.is_some() {
        return Ok(());
    }
    if repo.signature().is_err() {
        let mut config = repo
            .config()
            .map_err(|err| map_git_error(err, "abrir configuración"))?;
        config
            .set_str("user.name", fallback_name)
            .map_err(|err| map_git_error(err, "configurar usuario"))?;
        config
            .set_str(
                "user.email",
                &format!("{fallback_name}@users.noreply.github.com"),
            )
            .map_err(|err| map_git_error(err, "configurar correo"))?;
    }
    let created = commit_all(repo, message)?;
    if created.is_none() && head_commit(repo)?.is_none() {
        create_commit(repo, message, &[])?;
    }
    Ok(())
}

/// Stages every pending change (including untracked files and deletions) and
/// creates a commit. Returns `None` when the worktree is already clean.
pub fn commit_all(repo: &Repository, message: &str) -> AppResult<Option<CommitResult>> {
    let status = super::status::status(repo)?;
    if !status.conflicted.is_empty() {
        return Err(AppError::new(
            ErrorCode::GitConflict,
            "resuelve los conflictos antes de publicar",
        ));
    }
    if status.clean {
        return Ok(None);
    }

    let mut paths: Vec<String> = Vec::new();
    paths.extend(status.staged.iter().map(|change| change.path.clone()));
    paths.extend(status.unstaged.iter().map(|change| change.path.clone()));
    paths.extend(status.untracked.iter().cloned());
    paths.sort();
    paths.dedup();

    super::stage::stage_paths(repo, &paths)?;
    Ok(Some(commit(repo, message, false)?))
}

/// Creates a commit from the current index with the given parents. Used by
/// regular commits and by merge commits.
pub(crate) fn create_commit(
    repo: &Repository,
    message: &str,
    parent_ids: &[Oid],
) -> AppResult<Oid> {
    let oid = create_commit_object(repo, message, parent_ids)?;
    move_head(repo, oid)?;
    Ok(oid)
}

/// Writes the commit object without touching any ref. Used by `--amend`, which
/// must replace the tip (whose id is not the new commit's first parent).
fn create_commit_object(
    repo: &Repository,
    message: &str,
    parent_ids: &[Oid],
) -> AppResult<Oid> {
    let signature = repo.signature().map_err(|err| {
        AppError::new(
            ErrorCode::Config,
            "configura user.name y user.email en Git antes de commitear",
        )
        .with_details(err.to_string())
    })?;

    let mut index = repo.index().map_err(|err| map_git_error(err, "abrir index"))?;
    let tree_id = index
        .write_tree()
        .map_err(|err| map_git_error(err, "escribir árbol"))?;
    let tree = repo
        .find_tree(tree_id)
        .map_err(|err| map_git_error(err, "leer árbol"))?;

    let parents: Vec<git2::Commit<'_>> = parent_ids
        .iter()
        .map(|id| repo.find_commit(*id))
        .collect::<Result<_, _>>()
        .map_err(|err| map_git_error(err, "leer padres"))?;
    let parent_refs: Vec<&git2::Commit<'_>> = parents.iter().collect();

    repo.commit(None, &signature, &signature, message, &tree, &parent_refs)
        .map_err(|err| map_git_error(err, "crear commit"))
}

fn move_head(repo: &Repository, oid: Oid) -> AppResult<()> {
    let head = repo
        .find_reference("HEAD")
        .map_err(|err| map_git_error(err, "leer HEAD"))?;
    let target = head
        .symbolic_target()
        .ok()
        .flatten()
        .map(|target| target.to_string());

    match target {
        Some(target) => {
            repo.reference(&target, oid, true, "commit")
                .map_err(|err| map_git_error(err, "mover branch"))?;
            repo.set_head(&target)
                .map_err(|err| map_git_error(err, "mover HEAD"))?;
        }
        None => {
            repo.set_head_detached(oid)
                .map_err(|err| map_git_error(err, "mover HEAD desacoplado"))?;
        }
    }
    Ok(())
}

fn files_changed(repo: &Repository, commit: &git2::Commit<'_>) -> AppResult<u32> {
    let tree = commit
        .tree()
        .map_err(|err| map_git_error(err, "leer árbol"))?;
    let parent_tree = if commit.parent_count() > 0 {
        Some(
            commit
                .parent(0)
                .and_then(|parent| parent.tree())
                .map_err(|err| map_git_error(err, "leer árbol del padre"))?,
        )
    } else {
        None
    };

    let diff = repo
        .diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), None)
        .map_err(|err| map_git_error(err, "diff del commit"))?;
    let stats = diff
        .stats()
        .map_err(|err| map_git_error(err, "estadísticas del commit"))?;
    Ok(stats.files_changed() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::status::status;
    use std::fs;

    #[test]
    fn commit_all_stages_tracked_and_untracked_changes() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "uno\n").unwrap();

        let first = commit_all(&repo, "uno")
            .unwrap()
            .expect("debe crear el primer commit");
        assert_eq!(first.files_changed, 1);
        assert!(status(&repo).unwrap().clean);

        fs::write(dir.path().join("a.txt"), "uno\ndos\n").unwrap();
        fs::write(dir.path().join("b.txt"), "nuevo\n").unwrap();
        let second = commit_all(&repo, "dos")
            .unwrap()
            .expect("debe crear el segundo commit");
        assert_eq!(second.files_changed, 2);
        assert!(status(&repo).unwrap().clean);
    }

    #[test]
    fn commit_all_returns_none_on_clean_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "uno\n").unwrap();
        commit_all(&repo, "uno").unwrap();

        assert!(commit_all(&repo, "sin cambios").unwrap().is_none());
    }

    #[test]
    fn commits_on_unborn_repository() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "hola\n").unwrap();

        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new("a.txt")).unwrap();
        index.write().unwrap();

        let result = commit(&repo, "  primer commit  ", false).unwrap();
        assert_eq!(result.summary, "primer commit");
        assert_eq!(result.files_changed, 1);
        assert!(status(&repo).unwrap().clean);
    }

    #[test]
    fn rejects_empty_message() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let err = commit(&repo, "   ", false).unwrap_err();
        assert_eq!(err.code, ErrorCode::Config);
    }

    #[test]
    fn amend_replaces_the_tip() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "hola\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new("a.txt")).unwrap();
        index.write().unwrap();

        commit(&repo, "uno", false).unwrap();
        fs::write(dir.path().join("b.txt"), "b\n").unwrap();
        index = repo.index().unwrap();
        index.add_path(std::path::Path::new("b.txt")).unwrap();
        index.write().unwrap();

        let amended = commit(&repo, "dos", true).unwrap();
        assert_eq!(amended.summary, "dos");
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.parent_count(), 0);
        assert_eq!(head.id().to_string(), amended.sha);
    }

    #[test]
    fn amend_without_commits_fails() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let err = commit(&repo, "x", true).unwrap_err();
        assert_eq!(err.code, ErrorCode::Config);
    }
}
