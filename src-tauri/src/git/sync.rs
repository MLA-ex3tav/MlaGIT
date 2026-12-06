use std::sync::{Arc, Mutex};

use git2::{BranchType, Cred, FetchOptions, PushOptions, RemoteCallbacks, Repository};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::git::{MergeResult, SyncOutcome};

use super::branches::merge_annotated;
use super::service::{ensure_clean_worktree, map_git_error, require_branch};

fn ensure_remote(repo: &Repository) -> AppResult<git2::Remote<'_>> {
    repo.find_remote("origin").map_err(|_| {
        AppError::new(
            ErrorCode::NotFound,
            "el proyecto no tiene un remoto 'origin'",
        )
    })
}

pub fn fetch(repo: &Repository, pat: Option<&str>) -> AppResult<()> {
    let mut remote = ensure_remote(repo)?;
    let mut options = FetchOptions::new();
    options.remote_callbacks(credentials(pat));

    remote
        .fetch(&[] as &[&str], Some(&mut options), None)
        .map_err(|err| map_git_error(err, "fetch"))?;
    Ok(())
}

/// Returns the branch that was pushed.
pub fn push(repo: &Repository, pat: Option<&str>) -> AppResult<String> {
    let branch = require_branch(repo)?;
    let mut remote = ensure_remote(repo)?;
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");

    let rejected: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let rejected_cb = Arc::clone(&rejected);
    let mut callbacks = credentials(pat);
    callbacks.push_update_reference(move |_refname, status| {
        if let Some(status) = status {
            if let Ok(mut slot) = rejected_cb.lock() {
                *slot = Some(status.to_string());
            }
        }
        Ok(())
    });

    let mut options = PushOptions::new();
    options.remote_callbacks(callbacks);

    remote
        .push(&[refspec.as_str()], Some(&mut options))
        .map_err(|err| map_git_error(err, "push"))?;

    if let Some(message) = rejected.lock().ok().and_then(|mut slot| slot.take()) {
        return Err(AppError::new(
            ErrorCode::GitAuth,
            "el remoto rechazó el push (¿tienes permiso o hay cambios nuevos?)",
        )
        .with_details(message));
    }

    configure_upstream(repo, &branch)?;
    Ok(branch)
}

pub fn pull(repo: &Repository, pat: Option<&str>) -> AppResult<MergeResult> {
    ensure_clean_worktree(repo)?;
    fetch(repo, pat)?;

    let branch_name = require_branch(repo)?;
    let branch = repo
        .find_branch(&branch_name, BranchType::Local)
        .map_err(|err| map_git_error(err, "leer branch actual"))?;
    let upstream = branch.upstream().map_err(|_| {
        AppError::new(
            ErrorCode::NotFound,
            "la branch no tiene upstream; haz push primero",
        )
    })?;
    let upstream_name = upstream
        .name()
        .ok()
        .flatten()
        .unwrap_or("upstream")
        .to_string();
    let oid = upstream.get().target().ok_or_else(|| {
        AppError::new(ErrorCode::NotFound, "no se pudo resolver el upstream")
    })?;

    let annotated = repo
        .find_annotated_commit(oid)
        .map_err(|err| map_git_error(err, "resolver upstream"))?;

    let mut result = merge_annotated(repo, &annotated, &upstream_name)?;
    if result.outcome == SyncOutcome::UpToDate {
        result.message = "ya estás al día".to_string();
    }
    Ok(result)
}

fn credentials(pat: Option<&str>) -> RemoteCallbacks<'static> {
    let token = pat.map(str::to_string);
    let mut callbacks = RemoteCallbacks::new();
    callbacks.credentials(move |_url, _username, _allowed| match &token {
        Some(token) => Cred::userpass_plaintext("x-access-token", token),
        None => Cred::default(),
    });
    callbacks
}

fn configure_upstream(repo: &Repository, branch: &str) -> AppResult<()> {
    let mut config = repo
        .config()
        .map_err(|err| map_git_error(err, "abrir configuración"))?;
    let remote_key = format!("branch.{branch}.remote");
    if config.get_string(&remote_key).is_err() {
        config
            .set_str(&remote_key, "origin")
            .map_err(|err| map_git_error(err, "configurar upstream"))?;
        config
            .set_str(
                &format!("branch.{branch}.merge"),
                &format!("refs/heads/{branch}"),
            )
            .map_err(|err| map_git_error(err, "configurar upstream"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn file_url(path: &Path) -> String {
        format!("file:///{}", path.to_string_lossy().replace('\\', "/"))
    }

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

    fn setup() -> (tempfile::TempDir, tempfile::TempDir, git2::Repository, String) {
        let origin_dir = tempfile::tempdir().unwrap();
        git2::Repository::init_bare(origin_dir.path()).unwrap();

        let work_dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(work_dir.path()).unwrap();
        fs::write(work_dir.path().join("a.txt"), "uno\n").unwrap();
        commit_all(&repo, "init");
        repo.remote("origin", &file_url(origin_dir.path())).unwrap();

        let branch = repo.head().unwrap().shorthand().unwrap().to_string();
        (origin_dir, work_dir, repo, branch)
    }

    #[test]
    fn pushes_and_configures_upstream() {
        let (origin_dir, _work_dir, repo, branch) = setup();
        let pushed = push(&repo, None).unwrap();
        assert_eq!(pushed, branch);

        let bare = git2::Repository::open_bare(origin_dir.path()).unwrap();
        assert!(bare
            .find_reference(&format!("refs/heads/{branch}"))
            .is_ok());

        let config = repo.config().unwrap();
        assert_eq!(
            config
                .get_string(&format!("branch.{branch}.remote"))
                .unwrap(),
            "origin"
        );
    }

    #[test]
    fn pulls_a_fast_forward_update() {
        let (origin_dir, work_dir, repo, branch) = setup();
        push(&repo, None).unwrap();

        let other_dir = tempfile::tempdir().unwrap();
        let other_path = other_dir.path().join("other");
        let other = git2::Repository::clone(&file_url(origin_dir.path()), &other_path).unwrap();
        fs::write(other_path.join("b.txt"), "b\n").unwrap();
        commit_all(&other, "remote change");
        let mut remote = other.find_remote("origin").unwrap();
        remote
            .push(&[format!("refs/heads/{branch}:refs/heads/{branch}").as_str()], None)
            .unwrap();

        let result = pull(&repo, None).unwrap();
        assert_eq!(result.outcome, SyncOutcome::FastForward);
        let content = fs::read_to_string(work_dir.path().join("b.txt")).unwrap();
        assert_eq!(content.replace("\r\n", "\n"), "b\n");
    }

    #[test]
    fn refuses_to_pull_with_dirty_worktree() {        let (_origin, work_dir, repo, _branch) = setup();
        fs::write(work_dir.path().join("a.txt"), "cambio local\n").unwrap();

        let err = pull(&repo, None).unwrap_err();
        assert_eq!(err.code, ErrorCode::GitDirtyWorktree);
    }

    #[test]
    fn missing_remote_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let err = fetch(&repo, None).unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);
    }
}
