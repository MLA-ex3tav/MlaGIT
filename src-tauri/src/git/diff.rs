use git2::{Delta, Diff, DiffOptions, Patch, Repository};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::git::{DiffHunk, DiffLine, FileDiff};

use super::service::{head_commit, map_git_error};
use super::status::kind_from_delta;

/// Hard cap per file so a huge generated file never freezes the webview.
const MAX_LINES_PER_FILE: usize = 5000;

pub fn worktree_diff(repo: &Repository, path: Option<&str>) -> AppResult<Vec<FileDiff>> {
    let mut options = base_options(path);
    options.include_untracked(true);
    let diff = repo
        .diff_index_to_workdir(None, Some(&mut options))
        .map_err(|err| map_git_error(err, "diff del worktree"))?;
    serialize(repo, &diff)
}

pub fn staged_diff(repo: &Repository, path: Option<&str>) -> AppResult<Vec<FileDiff>> {
    let head_tree = match head_commit(repo)? {
        Some(commit) => Some(
            commit
                .tree()
                .map_err(|err| map_git_error(err, "leer árbol de HEAD"))?,
        ),
        None => None,
    };
    let mut options = base_options(path);
    let diff = repo
        .diff_tree_to_index(head_tree.as_ref(), None, Some(&mut options))
        .map_err(|err| map_git_error(err, "diff staged"))?;
    serialize(repo, &diff)
}

pub fn commit_diff(repo: &Repository, sha: &str, path: Option<&str>) -> AppResult<Vec<FileDiff>> {
    let oid = git2::Oid::from_str(sha)
        .map_err(|_| AppError::new(ErrorCode::NotFound, "commit no encontrado"))?;
    let commit = repo
        .find_commit(oid)
        .map_err(|err| map_git_error(err, "leer commit"))?;
    let tree = commit
        .tree()
        .map_err(|err| map_git_error(err, "leer árbol del commit"))?;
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

    let mut options = base_options(path);
    let diff = repo
        .diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(&mut options))
        .map_err(|err| map_git_error(err, "diff del commit"))?;
    serialize(repo, &diff)
}

fn base_options(path: Option<&str>) -> DiffOptions {
    let mut options = DiffOptions::new();
    options
        .context_lines(3)
        .include_typechange(true)
        .ignore_whitespace(false);
    if let Some(path) = path {
        options.pathspec(path);
    }
    options
}

fn serialize(repo: &Repository, diff: &Diff<'_>) -> AppResult<Vec<FileDiff>> {
    let mut files = Vec::new();

    for index in 0..diff.deltas().len() {
        let Some(delta) = diff.get_delta(index) else {
            continue;
        };
        let old_path = delta
            .old_file()
            .path()
            .map(|path| path.to_string_lossy().into_owned());
        let new_path = delta
            .new_file()
            .path()
            .map(|path| path.to_string_lossy().into_owned());
        let path = new_path
            .clone()
            .or_else(|| old_path.clone())
            .unwrap_or_default();

        let patch = Patch::from_diff(diff, index)
            .map_err(|err| map_git_error(err, "leer parche"))?;
        let (mut additions, deletions) = match &patch {
            Some(patch) => {
                let (_context, additions, deletions) = patch
                    .line_stats()
                    .map_err(|err| map_git_error(err, "contar líneas"))?;
                (additions as u32, deletions as u32)
            }
            None => (0, 0),
        };

        let mut hunks = Vec::new();
        let mut total_lines = 0usize;
        let mut truncated = false;
        let mut binary = patch.is_none() || delta.flags().is_binary();

        if let Some(patch) = &patch {
            for hunk_index in 0..patch.num_hunks() {
                if total_lines >= MAX_LINES_PER_FILE {
                    truncated = true;
                    break;
                }
                let (hunk, line_count) = patch
                    .hunk(hunk_index)
                    .map_err(|err| map_git_error(err, "leer hunk"))?;

                let mut lines = Vec::with_capacity(line_count);
                for line_index in 0..line_count {
                    if total_lines >= MAX_LINES_PER_FILE {
                        truncated = true;
                        break;
                    }
                    let line = patch
                        .line_in_hunk(hunk_index, line_index)
                        .map_err(|err| map_git_error(err, "leer línea"))?;
                    lines.push(DiffLine {
                        origin: line.origin().to_string(),
                        content: String::from_utf8_lossy(line.content())
                            .trim_end_matches(|c| c == '\r' || c == '\n')
                            .to_string(),
                    });
                    total_lines += 1;
                }

                hunks.push(DiffHunk {
                    id: hunk_index as u32,
                    header: String::from_utf8_lossy(hunk.header())
                        .trim_end_matches(|c| c == '\r' || c == '\n')
                        .to_string(),
                    old_start: hunk.old_start().max(0) as u32,
                    old_lines: hunk.old_lines().max(0) as u32,
                    new_start: hunk.new_start().max(0) as u32,
                    new_lines: hunk.new_lines().max(0) as u32,
                    lines,
                });

                if truncated {
                    break;
                }
            }
        }

        // libgit2 does not build a patch for untracked files; synthesize it
        // from the worktree content so the UI can still show it.
        if hunks.is_empty() && delta.status() == Delta::Untracked {
            if let Some((untracked_hunks, lines, is_binary, was_truncated)) =
                untracked_patch(repo, &path)
            {
                hunks = untracked_hunks;
                if !is_binary {
                    additions = lines;
                }
                binary = is_binary;
                truncated = truncated || was_truncated;
            }
        }

        files.push(FileDiff {
            path,
            old_path,
            kind: kind_from_delta(delta.status()),
            additions,
            deletions,
            binary,
            truncated,
            hunks,
        });
    }

    Ok(files)
}

fn untracked_patch(
    repo: &Repository,
    path: &str,
) -> Option<(Vec<DiffHunk>, u32, bool, bool)> {
    let workdir = repo.workdir()?;
    let bytes = std::fs::read(workdir.join(path)).ok()?;
    if bytes.contains(&0) {
        return Some((Vec::new(), 0, true, false));
    }

    let text = String::from_utf8_lossy(&bytes);
    let mut lines = Vec::new();
    let mut truncated = false;
    for (index, line) in text.lines().enumerate() {
        if index >= MAX_LINES_PER_FILE {
            truncated = true;
            break;
        }
        lines.push(DiffLine {
            origin: "+".to_string(),
            content: line.to_string(),
        });
    }

    let new_lines = lines.len() as u32;
    let hunk = DiffHunk {
        id: 0,
        header: format!("@@ -0,0 +1,{new_lines} @@"),
        old_start: 0,
        old_lines: 0,
        new_start: 1,
        new_lines,
        lines,
    };
    Some((vec![hunk], new_lines, false, truncated))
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

    #[test]
    fn worktree_diff_has_hunks_and_line_counts() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "uno\ndos\ntres\n").unwrap();
        commit_all(&repo, "init");

        fs::write(dir.path().join("a.txt"), "uno\ndos cambiado\ntres\n").unwrap();
        let files = worktree_diff(&repo, Some("a.txt")).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "a.txt");
        assert_eq!(files[0].additions, 1);
        assert_eq!(files[0].deletions, 1);
        assert_eq!(files[0].hunks.len(), 1);
        assert!(files[0].hunks[0].lines.iter().any(|line| line.origin == "+"));
    }

    #[test]
    fn staged_diff_only_shows_index_changes() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "uno\n").unwrap();
        commit_all(&repo, "init");

        fs::write(dir.path().join("a.txt"), "uno\ndos\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new("a.txt")).unwrap();
        index.write().unwrap();

        let staged = staged_diff(&repo, None).unwrap();
        assert_eq!(staged.len(), 1);
        assert_eq!(staged[0].additions, 1);

        let worktree = worktree_diff(&repo, None).unwrap();
        assert!(worktree.is_empty());
    }

    #[test]
    fn commit_diff_compares_against_first_parent() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "uno\n").unwrap();
        commit_all(&repo, "init");
        let first = repo.head().unwrap().target().unwrap().to_string();

        fs::write(dir.path().join("a.txt"), "uno\ndos\n").unwrap();
        commit_all(&repo, "segundo");

        let files = commit_diff(&repo, &first, None).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].additions >= 1);
    }

    #[test]
    fn diff_of_untracked_file_is_visible() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("nuevo.txt"), "hola\n").unwrap();

        let files = worktree_diff(&repo, Some("nuevo.txt")).unwrap();
        assert_eq!(files.len(), 1);
        assert!(!files[0].hunks.is_empty());
    }
}
