use git2::{Repository, Sort};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::git::CommitSummary;

use super::service::map_git_error;

pub fn log(repo: &Repository, limit: usize, skip: usize) -> AppResult<Vec<CommitSummary>> {
    let mut walk = repo
        .revwalk()
        .map_err(|err| map_git_error(err, "abrir historial"))?;

    if walk.push_head().is_err() {
        // Unborn HEAD: no commits yet.
        return Ok(Vec::new());
    }

    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)
        .map_err(|err| map_git_error(err, "ordenar historial"))?;

    let limit = limit.clamp(1, 500);
    let mut commits = Vec::new();

    for oid in walk.skip(skip).take(limit) {
        let oid = oid.map_err(|err| map_git_error(err, "recorrer historial"))?;
        let commit = repo
            .find_commit(oid)
            .map_err(|err| map_git_error(err, "leer commit"))?;
        let author = commit.author();
        let sha = oid.to_string();

        commits.push(CommitSummary {
            short_sha: sha.chars().take(7).collect(),
            sha,
            summary: commit
                .summary()
                .ok()
                .flatten()
                .unwrap_or_default()
                .to_string(),
            author_name: author.name().unwrap_or_default().to_string(),
            author_email: author.email().unwrap_or_default().to_string(),
            timestamp: commit.time().seconds().max(0) as u32,
            parent_count: commit.parent_count() as u32,
        });
    }

    Ok(commits)
}

pub fn commit_detail(
    repo: &Repository,
    sha: &str,
) -> AppResult<(CommitSummary, Vec<crate::domain::git::FileDiff>)> {
    let oid = git2::Oid::from_str(sha)
        .map_err(|_| AppError::new(ErrorCode::NotFound, "commit no encontrado"))?;
    let commit = repo
        .find_commit(oid)
        .map_err(|err| map_git_error(err, "leer commit"))?;
    let author = commit.author();
    let summary = CommitSummary {
        sha: oid.to_string(),
        short_sha: oid.to_string().chars().take(7).collect(),
        summary: commit
            .summary()
            .ok()
            .flatten()
            .unwrap_or_default()
            .to_string(),
        author_name: author.name().unwrap_or_default().to_string(),
        author_email: author.email().unwrap_or_default().to_string(),
        timestamp: commit.time().seconds().max(0) as u32,
        parent_count: commit.parent_count() as u32,
    };
    let files = super::diff::commit_diff(repo, sha, None)?;
    Ok((summary, files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn commit_file(repo: &git2::Repository, name: &str, message: &str) {
        fs::write(repo.workdir().unwrap().join(name), "x\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new(name)).unwrap();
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
    fn returns_commits_newest_first_with_pagination() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        commit_file(&repo, "a", "uno");
        commit_file(&repo, "b", "dos");
        commit_file(&repo, "c", "tres");

        let all = log(&repo, 10, 0).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].summary, "tres");
        assert_eq!(all[0].parent_count, 1);

        let page = log(&repo, 1, 1).unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].summary, "dos");
    }

    #[test]
    fn unborn_repository_returns_empty_log() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        assert!(log(&repo, 10, 0).unwrap().is_empty());
    }
}
