use git2::{Branch, Delta, DiffDelta, Repository, Status, StatusOptions};

use crate::domain::error::AppResult;
use crate::domain::git::{FileChange, FileChangeKind, WorktreeStatus};

use super::service::{head_branch_name, map_git_error};

pub fn status(repo: &Repository) -> AppResult<WorktreeStatus> {
    let detached = repo
        .head_detached()
        .map_err(|err| map_git_error(err, "leer HEAD"))?;
    let branch = if detached {
        None
    } else {
        head_branch_name(repo)?
    };
    let (upstream, ahead, behind) = upstream_info(repo);

    let mut options = StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .renames_head_to_index(true)
        .renames_index_to_workdir(true);

    let statuses = repo
        .statuses(Some(&mut options))
        .map_err(|err| map_git_error(err, "leer el estado"))?;

    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    let mut untracked = Vec::new();
    let mut conflicted = Vec::new();

    for entry in statuses.iter() {
        let state = entry.status();
        let path = entry.path().unwrap_or_default().to_string();

        if state.contains(Status::CONFLICTED) {
            conflicted.push(path.clone());
        }

        if state.intersects(
            Status::INDEX_NEW
                | Status::INDEX_MODIFIED
                | Status::INDEX_DELETED
                | Status::INDEX_RENAMED
                | Status::INDEX_TYPECHANGE,
        ) {
            staged.push(file_change(entry.head_to_index(), &path));
        }

        if state.contains(Status::WT_NEW) {
            untracked.push(path.clone());
        } else if state.intersects(
            Status::WT_MODIFIED
                | Status::WT_DELETED
                | Status::WT_RENAMED
                | Status::WT_TYPECHANGE,
        ) {
            unstaged.push(file_change(entry.index_to_workdir(), &path));
        }
    }

    staged.sort_by(|a, b| a.path.cmp(&b.path));
    unstaged.sort_by(|a, b| a.path.cmp(&b.path));
    untracked.sort();
    conflicted.sort();
    conflicted.dedup();

    let clean =
        staged.is_empty() && unstaged.is_empty() && untracked.is_empty() && conflicted.is_empty();

    Ok(WorktreeStatus {
        branch,
        detached,
        upstream,
        ahead,
        behind,
        staged,
        unstaged,
        untracked,
        conflicted,
        clean,
    })
}

fn upstream_info(repo: &Repository) -> (Option<String>, u32, u32) {
    let Ok(head) = repo.head() else {
        return (None, 0, 0);
    };
    let branch = Branch::wrap(head);
    let Ok(upstream) = branch.upstream() else {
        return (None, 0, 0);
    };

    let upstream_name = upstream
        .get()
        .shorthand()
        .ok()
        .map(|name| name.to_string());

    let (ahead, behind) = match (branch.get().target(), upstream.get().target()) {
        (Some(local), Some(remote)) => repo
            .graph_ahead_behind(local, remote)
            .map(|(ahead, behind)| (ahead as u32, behind as u32))
            .unwrap_or((0, 0)),
        _ => (0, 0),
    };

    (upstream_name, ahead, behind)
}

fn file_change(delta: Option<DiffDelta<'_>>, fallback_path: &str) -> FileChange {
    match delta {
        Some(delta) => {
            let old_path = delta
                .old_file()
                .path()
                .map(|path| path.to_string_lossy().into_owned());
            let new_path = delta
                .new_file()
                .path()
                .map(|path| path.to_string_lossy().into_owned());
            FileChange {
                path: new_path
                    .clone()
                    .or_else(|| old_path.clone())
                    .unwrap_or_else(|| fallback_path.to_string()),
                old_path,
                kind: kind_from_delta(delta.status()),
                additions: 0,
                deletions: 0,
            }
        }
        None => FileChange {
            path: fallback_path.to_string(),
            old_path: None,
            kind: FileChangeKind::Modified,
            additions: 0,
            deletions: 0,
        },
    }
}

pub fn kind_from_delta(delta: Delta) -> FileChangeKind {
    match delta {
        Delta::Added => FileChangeKind::Added,
        Delta::Deleted => FileChangeKind::Deleted,
        Delta::Modified => FileChangeKind::Modified,
        Delta::Renamed => FileChangeKind::Renamed,
        Delta::Typechange => FileChangeKind::Typechange,
        Delta::Untracked => FileChangeKind::Untracked,
        Delta::Conflicted => FileChangeKind::Conflicted,
        _ => FileChangeKind::Modified,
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
        let parent_refs: Vec<&git2::Commit<'_>> = parents.iter().collect();
        repo.commit(
            Some("HEAD"),
            &signature,
            &signature,
            message,
            &tree,
            &parent_refs,
        )
        .unwrap();
    }

    #[test]
    fn status_reports_staged_and_unstaged_separately() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "uno\n").unwrap();
        commit_all(&repo, "init");

        fs::write(dir.path().join("a.txt"), "uno\ndos\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new("a.txt")).unwrap();
        index.write().unwrap();
        fs::write(dir.path().join("a.txt"), "uno\ndos\ntres\n").unwrap();
        fs::write(dir.path().join("nuevo.txt"), "x").unwrap();

        let status = status(&repo).unwrap();
        assert_eq!(status.staged.len(), 1);
        assert_eq!(status.staged[0].path, "a.txt");
        assert_eq!(status.unstaged.len(), 1);
        assert_eq!(status.unstaged[0].path, "a.txt");
        assert_eq!(status.untracked, vec!["nuevo.txt".to_string()]);
        assert!(!status.clean);
    }
    #[test]
    fn status_works_on_unborn_repository() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "x").unwrap();

        let status = status(&repo).unwrap();
        assert!(!status.detached);
        assert!(status.branch.is_some());
        assert_eq!(status.untracked, vec!["a.txt".to_string()]);
    }
}
