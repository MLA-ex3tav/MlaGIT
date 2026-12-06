use git2::build::CheckoutBuilder;
use git2::{AnnotatedCommit, BranchType, ObjectType, Repository};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::git::{BranchInfo, MergeResult, SyncOutcome};

use super::commit::create_commit;
use super::conflicts::conflict_paths;
use super::service::{ensure_clean_worktree, head_commit, map_git_error};

pub fn list(repo: &Repository) -> AppResult<Vec<BranchInfo>> {
    let mut branches = Vec::new();
    let mut iter = repo
        .branches(Some(BranchType::Local))
        .map_err(|err| map_git_error(err, "listar branches"))?;

    while let Some(item) = iter.next() {
        let (branch, _) = item.map_err(|err| map_git_error(err, "leer branch"))?;
        let Some(name) = branch.name().ok().flatten().map(|name| name.to_string()) else {
            continue;
        };
        let is_current = branch.is_head();
        let upstream = branch
            .upstream()
            .ok()
            .and_then(|up| up.name().ok().flatten().map(|name| name.to_string()));

        branches.push(BranchInfo {
            name,
            is_current,
            is_remote: false,
            upstream,
        });
    }

    branches.sort_by(|a, b| {
        b.is_current
            .cmp(&a.is_current)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(branches)
}

pub fn create(repo: &Repository, name: &str, checkout: bool) -> AppResult<()> {
    let name = name.trim();
    validate_name(repo, name)?;

    let head = head_commit(repo)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "haz tu primer commit antes de crear una branch",
        )
    })?;
    repo.branch(name, &head, false)
        .map_err(|err| map_git_error(err, "crear branch"))?;

    if checkout {
        checkout_branch(repo, name)?;
    }
    Ok(())
}

pub fn checkout_branch(repo: &Repository, name: &str) -> AppResult<()> {
    let branch = repo
        .find_branch(name, BranchType::Local)
        .map_err(|_| AppError::new(ErrorCode::NotFound, "branch no encontrada"))?;
    let reference = branch.into_reference();
    let refname = reference
        .name()
        .map_err(|err| map_git_error(err, "leer referencia de branch"))?
        .to_string();
    let object = reference
        .peel(ObjectType::Commit)
        .map_err(|err| map_git_error(err, "resolver branch"))?;

    let mut checkout = CheckoutBuilder::new();
    checkout.safe();
    repo.checkout_tree(&object, Some(&mut checkout))
        .map_err(|err| {
            if err.class() == git2::ErrorClass::Checkout {
                AppError::new(
                    ErrorCode::GitDirtyWorktree,
                    "hay cambios locales que impiden cambiar de branch; haz commit o descártalos",
                )
                .with_details(err.to_string())
            } else {
                map_git_error(err, "cambiar de branch")
            }
        })?;

    repo.set_head(&refname)
        .map_err(|err| map_git_error(err, "mover HEAD"))?;
    Ok(())
}

pub fn delete(repo: &Repository, name: &str) -> AppResult<()> {
    let mut branch = repo
        .find_branch(name, BranchType::Local)
        .map_err(|_| AppError::new(ErrorCode::NotFound, "branch no encontrada"))?;
    if branch.is_head() {
        return Err(AppError::new(
            ErrorCode::Config,
            "no puedes borrar la branch actual",
        ));
    }
    branch
        .delete()
        .map_err(|err| map_git_error(err, "borrar branch"))?;
    Ok(())
}

pub fn merge(repo: &Repository, name: &str) -> AppResult<MergeResult> {
    let oid = repo
        .refname_to_id(&format!("refs/heads/{name}"))
        .map_err(|_| AppError::new(ErrorCode::NotFound, "branch no encontrada"))?;
    let annotated = repo
        .find_annotated_commit(oid)
        .map_err(|err| map_git_error(err, "resolver branch"))?;
    merge_annotated(repo, &annotated, name)
}

pub(crate) fn merge_annotated(
    repo: &Repository,
    annotated: &AnnotatedCommit<'_>,
    label: &str,
) -> AppResult<MergeResult> {
    ensure_clean_worktree(repo)?;

    let (analysis, _) = repo
        .merge_analysis(&[annotated])
        .map_err(|err| map_git_error(err, "analizar merge"))?;

    if analysis.is_up_to_date() {
        return Ok(MergeResult {
            outcome: SyncOutcome::UpToDate,
            conflicts: Vec::new(),
            message: "ya está al día".to_string(),
        });
    }

    if analysis.is_fast_forward() {
        fast_forward(repo, annotated)?;
        return Ok(MergeResult {
            outcome: SyncOutcome::FastForward,
            conflicts: Vec::new(),
            message: format!("avanzado a {label}"),
        });
    }

    repo.merge(&[annotated], None, None)
        .map_err(|err| map_git_error(err, "merge"))?;

    let index = repo.index().map_err(|err| map_git_error(err, "abrir index"))?;
    if index.has_conflicts() {
        let conflicts = conflict_paths(&index)?;
        return Ok(MergeResult {
            outcome: SyncOutcome::Conflicted,
            message: "merge con conflictos".to_string(),
            conflicts,
        });
    }
    drop(index);

    let head = head_commit(repo)?.ok_or_else(|| {
        AppError::new(ErrorCode::GitDetached, "no hay commit actual para el merge")
    })?;
    let other = repo
        .find_commit(annotated.id())
        .map_err(|err| map_git_error(err, "leer commit del merge"))?;

    create_commit(
        repo,
        &format!("Merge '{label}'"),
        &[head.id(), other.id()],
    )?;

    Ok(MergeResult {
        outcome: SyncOutcome::Merged,
        conflicts: Vec::new(),
        message: format!("merge de {label} completado"),
    })
}

fn fast_forward(repo: &Repository, annotated: &AnnotatedCommit<'_>) -> AppResult<()> {
    let head_reference = repo
        .head()
        .map_err(|err| map_git_error(err, "leer HEAD"))?;
    let refname = head_reference
        .name()
        .ok()
        .map(|name| name.to_string());

    let object = repo
        .find_object(annotated.id(), Some(ObjectType::Commit))
        .map_err(|err| map_git_error(err, "resolver commit del merge"))?;

    let mut checkout = CheckoutBuilder::new();
    checkout.safe();
    repo.checkout_tree(&object, Some(&mut checkout))
        .map_err(|err| map_git_error(err, "avanzar worktree"))?;

    match refname {
        Some(refname) => {
            repo.reference(&refname, annotated.id(), true, "merge: fast-forward")
                .map_err(|err| map_git_error(err, "mover branch"))?;
            repo.set_head(&refname)
                .map_err(|err| map_git_error(err, "mover HEAD"))?;
        }
        None => {
            repo.set_head_detached(annotated.id())
                .map_err(|err| map_git_error(err, "mover HEAD desacoplado"))?;
        }
    }
    Ok(())
}

fn validate_name(repo: &Repository, name: &str) -> AppResult<()> {
    if name.is_empty() || !git2::Reference::is_valid_name(&format!("refs/heads/{name}")) {
        return Err(AppError::new(
            ErrorCode::Config,
            "nombre de branch inválido",
        )
        .with_details(name.to_string()));
    }
    if repo.find_branch(name, BranchType::Local).is_ok() {
        return Err(AppError::new(
            ErrorCode::Config,
            "ya existe una branch con ese nombre",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::status::status;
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

    fn repo_with_commit() -> (tempfile::TempDir, git2::Repository) {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "uno\n").unwrap();
        commit_all(&repo, "init");
        (dir, repo)
    }

    #[test]
    fn creates_lists_and_switches_branches() {
        let (_dir, repo) = repo_with_commit();
        let original = repo.head().unwrap().shorthand().unwrap().to_string();
        create(&repo, "feature", true).unwrap();

        let branches = list(&repo).unwrap();
        assert_eq!(branches.len(), 2);
        assert_eq!(
            branches.iter().find(|branch| branch.is_current).unwrap().name,
            "feature"
        );

        checkout_branch(&repo, &original).unwrap();
        assert_eq!(
            repo.head().unwrap().shorthand().unwrap().to_string(),
            original
        );
    }

    #[test]
    fn rejects_invalid_and_duplicate_names() {
        let (_dir, repo) = repo_with_commit();
        create(&repo, "feature", false).unwrap();
        assert_eq!(create(&repo, "feature", false).unwrap_err().code, ErrorCode::Config);
        assert_eq!(create(&repo, "bad name", false).unwrap_err().code, ErrorCode::Config);
    }

    #[test]
    fn deletes_only_non_current_branch() {
        let (_dir, repo) = repo_with_commit();
        create(&repo, "otra", false).unwrap();
        delete(&repo, "otra").unwrap();

        let current = repo.head().unwrap().shorthand().unwrap().to_string();
        assert_eq!(delete(&repo, &current).unwrap_err().code, ErrorCode::Config);
    }

    #[test]
    fn fast_forwards_merge() {
        let (_dir, repo) = repo_with_commit();
        let main = repo.head().unwrap().shorthand().unwrap().to_string();
        create(&repo, "feature", true).unwrap();
        fs::write(repo.workdir().unwrap().join("b.txt"), "b\n").unwrap();
        commit_all(&repo, "feature commit");

        checkout_branch(&repo, &main).unwrap();

        let result = merge(&repo, "feature").unwrap();
        assert_eq!(result.outcome, SyncOutcome::FastForward);
        assert!(status(&repo).unwrap().clean);
    }

    #[test]
    fn merge_conflict_is_reported_and_resolvable() {
        let (dir, repo) = repo_with_commit();
        let main = repo.head().unwrap().shorthand().unwrap().to_string();

        create(&repo, "feature", true).unwrap();
        fs::write(dir.path().join("a.txt"), "feature\n").unwrap();
        commit_all(&repo, "feature change");

        checkout_branch(&repo, &main).unwrap();
        fs::write(dir.path().join("a.txt"), "main\n").unwrap();
        commit_all(&repo, "main change");

        let result = merge(&repo, "feature").unwrap();
        assert_eq!(result.outcome, SyncOutcome::Conflicted);
        assert_eq!(result.conflicts, vec!["a.txt".to_string()]);

        let conflicts = crate::git::conflicts::list(&repo).unwrap();
        assert_eq!(conflicts.len(), 1);
        assert!(conflicts[0].has_ours && conflicts[0].has_theirs);

        crate::git::conflicts::resolve(&repo, "a.txt", true).unwrap();
        assert!(crate::git::conflicts::list(&repo).unwrap().is_empty());
        assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "main\n");
    }
}
