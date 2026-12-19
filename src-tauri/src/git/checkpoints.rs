use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, MutexGuard};

use chrono::{DateTime, Utc};
use git2::{Commit, Oid, Repository, RepositoryState, Signature};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::service::map_git_error;
use crate::domain::error::{AppError, AppResult, ErrorCode};

const REFS: &str = "refs/mlagit/web-checkpoints/";
static OPERATIONS: Mutex<()> = Mutex::new(());

#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WebCheckpoint {
    pub id: String,
    pub created_at: String,
    pub automatic: bool,
}

#[derive(Serialize, Deserialize)]
struct Metadata {
    created_at: DateTime<Utc>,
    automatic: bool,
}

pub fn list(repo: &Repository) -> AppResult<Vec<WebCheckpoint>> {
    let refs = repo
        .references_glob(&format!("{REFS}*"))
        .map_err(|err| map_git_error(err, "leer versiones locales"))?;
    let mut versions = Vec::new();
    for reference in refs {
        let reference = reference.map_err(|err| map_git_error(err, "leer versión local"))?;
        let Some(id) = reference
            .name()
            .ok()
            .and_then(|name| name.strip_prefix(REFS))
        else {
            continue;
        };
        if Uuid::parse_str(id).is_err() {
            continue;
        }
        let commit = reference
            .peel_to_commit()
            .map_err(|err| map_git_error(err, "leer versión local"))?;
        let metadata: Metadata = serde_json::from_slice(commit.message_bytes())?;
        versions.push(to_checkpoint(id.to_owned(), metadata));
    }
    versions.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(versions)
}

pub fn save(repo: &Repository) -> AppResult<WebCheckpoint> {
    let _operation = begin(repo)?;
    let temp = tempfile::tempdir_in(repo.path())?;
    let tree = capture_tree(repo, &temp.path().join("index"))?;
    persist(repo, tree, false)
}

pub fn restore(repo: &Repository, id: &str) -> AppResult<()> {
    let _operation = begin(repo)?;
    let id = Uuid::parse_str(id)
        .map_err(|_| AppError::new(ErrorCode::NotFound, "Versión local no encontrada."))?;
    let target = repo
        .find_reference(&format!("{REFS}{id}"))
        .and_then(|reference| reference.peel_to_commit())
        .map_err(|err| map_git_error(err, "abrir versión local"))?;

    let temp = tempfile::tempdir_in(repo.path())?;
    let index = temp.path().join("index");
    let current_tree = capture_tree(repo, &index)?;
    if current_tree == target.tree_id() {
        return Ok(());
    }

    protect_unsaved_paths(repo, current_tree, &target)?;
    // Keep the backup even if a file changes concurrently or Windows denies a write.
    persist(repo, current_tree, true)?;
    restore_worktree(repo, &index, current_tree, &target)
}

fn protect_unsaved_paths(repo: &Repository, current: Oid, target: &Commit<'_>) -> AppResult<()> {
    let current = repo
        .find_tree(current)
        .map_err(|err| map_git_error(err, "leer árbol local"))?;
    let target = target
        .tree()
        .map_err(|err| map_git_error(err, "leer versión local"))?;
    let diff = repo
        .diff_tree_to_tree(Some(&current), Some(&target), None)
        .map_err(|err| map_git_error(err, "comparar versiones locales"))?;
    let worktree = repo.workdir().ok_or_else(|| {
        AppError::new(
            ErrorCode::GitNotRepo,
            "El proyecto necesita un directorio de trabajo Git.",
        )
    })?;
    for delta in diff
        .deltas()
        .filter(|delta| delta.status() == git2::Delta::Added)
    {
        let Some(path) = delta.new_file().path() else {
            continue;
        };
        // Check parents from the root so we never traverse an unsaved symlink.
        let mut parents: Vec<_> = path
            .ancestors()
            .skip(1)
            .filter(|parent| !parent.as_os_str().is_empty())
            .collect();
        parents.reverse();
        for parent in parents {
            if let Some(metadata) = file_metadata(&worktree.join(parent))? {
                if !metadata.is_dir() && current.get_path(parent).is_err() {
                    return Err(unsaved_path(parent));
                }
            }
        }
        require_saved_path(worktree, path, &current)?;
    }
    Ok(())
}

fn require_saved_path(worktree: &Path, path: &Path, current: &git2::Tree<'_>) -> AppResult<()> {
    let Some(metadata) = file_metadata(&worktree.join(path))? else {
        return Ok(());
    };
    if current.get_path(path).is_err() {
        return Err(unsaved_path(path));
    }
    if metadata.is_dir() {
        for child in fs::read_dir(worktree.join(path))? {
            require_saved_path(worktree, &path.join(child?.file_name()), current)?;
        }
    }
    Ok(())
}

fn file_metadata(path: &Path) -> AppResult<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(err)
            if matches!(
                err.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(err) => Err(err.into()),
    }
}

fn unsaved_path(path: &Path) -> AppError {
    AppError::new(
        ErrorCode::GitConflict,
        format!(
            "La restauración sobrescribiría un archivo fuera de la copia: {}",
            path.display()
        ),
    )
}

fn begin(repo: &Repository) -> AppResult<MutexGuard<'static, ()>> {
    let guard = OPERATIONS.lock().map_err(|_| {
        AppError::new(
            ErrorCode::Internal,
            "No se pudo acceder a las versiones locales.",
        )
    })?;
    if repo.state() != RepositoryState::Clean {
        return Err(AppError::new(
            ErrorCode::GitConflict,
            "Termina la operación de Git en curso antes de guardar o restaurar una versión.",
        ));
    }
    Ok(guard)
}

fn capture_tree(repo: &Repository, index: &Path) -> AppResult<Oid> {
    let real_index = repo
        .index()
        .map_err(|err| map_git_error(err, "leer index"))?;
    if let Some(path) = real_index.path().filter(|path| path.is_file()) {
        fs::copy(path, index)?;
    }
    // Git's temporary index sees staged and tracked files, then takes their on-disk
    // contents and adds non-ignored new files without changing the project's stage.
    git(
        repo,
        index,
        &["add", "--all", "--", ".", ":(top,exclude,icase)MlaGIT"],
    )?;
    git(
        repo,
        index,
        &[
            "rm",
            "-r",
            "-f",
            "--cached",
            "--ignore-unmatch",
            "--",
            "MlaGIT",
        ],
    )?;
    let tree = git(repo, index, &["write-tree"])?;
    Oid::from_str(tree.trim()).map_err(|err| map_git_error(err, "leer árbol local"))
}

fn restore_worktree(
    repo: &Repository,
    index: &Path,
    current: Oid,
    target: &Commit<'_>,
) -> AppResult<()> {
    let current = current.to_string();
    let target = target.tree_id().to_string();
    git(
        repo,
        index,
        &[
            "read-tree",
            "-m",
            "-u",
            "--no-sparse-checkout",
            &current,
            &target,
        ],
    )
    .map(|_| ())
    .map_err(|error| {
        AppError::new(
            error.code,
            "No se pudo completar la restauración. El estado anterior está en Versiones locales.",
        )
        .with_details(error.details.unwrap_or(error.message))
    })
}

fn persist(repo: &Repository, tree: Oid, automatic: bool) -> AppResult<WebCheckpoint> {
    let metadata = Metadata {
        created_at: Utc::now(),
        automatic,
    };
    let id = Uuid::new_v4().to_string();
    let signature = Signature::now("MlaGIT", "checkpoint@mlagit.local")
        .map_err(|err| map_git_error(err, "crear versión local"))?;
    let tree = repo
        .find_tree(tree)
        .map_err(|err| map_git_error(err, "leer árbol local"))?;
    repo.commit(
        Some(&format!("{REFS}{id}")),
        &signature,
        &signature,
        &serde_json::to_string(&metadata)?,
        &tree,
        &[],
    )
    .map_err(|err| map_git_error(err, "guardar versión local"))?;
    Ok(to_checkpoint(id, metadata))
}

fn to_checkpoint(id: String, metadata: Metadata) -> WebCheckpoint {
    WebCheckpoint {
        id,
        created_at: metadata
            .created_at
            .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
        automatic: metadata.automatic,
    }
}

fn git(repo: &Repository, index: &Path, args: &[&str]) -> AppResult<String> {
    let worktree = repo.workdir().ok_or_else(|| {
        AppError::new(
            ErrorCode::GitNotRepo,
            "El proyecto necesita un directorio de trabajo Git.",
        )
    })?;
    let mut command = Command::new("git");
    command
        .current_dir(worktree)
        .env("GIT_DIR", repo.path())
        .env("GIT_WORK_TREE", worktree)
        .env("GIT_INDEX_FILE", index)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .args(["-c", "core.fsmonitor=false", "-c", "core.splitIndex=false"])
        .args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let output = command.output().map_err(|err| {
        AppError::new(
            ErrorCode::Io,
            "No se pudo iniciar Git para las versiones locales.",
        )
        .with_details(err.to_string())
    })?;
    if !output.status.success() {
        return Err(
            AppError::new(ErrorCode::Io, "Git no pudo preparar la versión local.")
                .with_details(String::from_utf8_lossy(&output.stderr)),
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_worktree_and_keeps_a_local_backup_without_moving_head_or_stage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let repo = Repository::init(path).unwrap();
        fs::write(path.join("index.html"), "committed").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("index.html")).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = Signature::now("Test", "test@example.test").unwrap();
        let head = repo
            .commit(Some("HEAD"), &sig, &sig, "initial", &tree, &[])
            .unwrap();

        fs::write(path.join(".gitignore"), ".env.local\n").unwrap();
        fs::write(path.join("index.html"), "staged").unwrap();
        index.add_path(Path::new("index.html")).unwrap();
        index.write().unwrap();
        let stage = fs::read(repo.path().join("index")).unwrap();
        fs::write(path.join("index.html"), "working copy").unwrap();
        fs::write(path.join("image.bin"), [0u8, 255, 8]).unwrap();
        fs::write(path.join(".env.local"), "before").unwrap();
        fs::create_dir(path.join("MlaGIT")).unwrap();
        fs::write(path.join("MlaGIT/log.txt"), "before").unwrap();
        let saved = save(&repo).unwrap();
        assert_eq!(fs::read(path.join("index.html")).unwrap(), b"working copy");
        assert_eq!(list(&repo).unwrap().len(), 1);

        fs::write(path.join("index.html"), "after").unwrap();
        fs::rename(path.join("image.bin"), path.join("renamed.bin")).unwrap();
        fs::write(path.join(".env.local"), "keep current").unwrap();
        fs::write(path.join("MlaGIT/log.txt"), "keep current log").unwrap();
        restore(&repo, &saved.id).unwrap();
        assert_eq!(fs::read(path.join("index.html")).unwrap(), b"working copy");
        assert_eq!(fs::read(path.join("image.bin")).unwrap(), [0u8, 255, 8]);
        assert!(!path.join("renamed.bin").exists());
        assert_eq!(fs::read(path.join(".env.local")).unwrap(), b"keep current");
        assert_eq!(
            fs::read(path.join("MlaGIT/log.txt")).unwrap(),
            b"keep current log"
        );
        assert_eq!(fs::read(repo.path().join("index")).unwrap(), stage);
        assert_eq!(repo.head().unwrap().target(), Some(head));

        let versions = list(&repo).unwrap();
        assert_eq!(versions.len(), 2);
        assert!(versions[0].automatic);
        restore(&repo, &versions[0].id).unwrap();
        assert_eq!(fs::read(path.join("index.html")).unwrap(), b"after");
        assert!(path.join("renamed.bin").exists());
    }

    #[test]
    fn restores_an_unborn_repository_and_protects_ignored_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let repo = Repository::init(path).unwrap();
        fs::write(path.join("index.html"), "one").unwrap();
        let saved = save(&repo).unwrap();
        fs::write(path.join("index.html"), "two").unwrap();
        restore(&repo, &saved.id).unwrap();
        assert_eq!(fs::read(path.join("index.html")).unwrap(), b"one");
        assert!(repo.head().is_err());

        fs::write(path.join(".gitignore"), "index.html\n").unwrap();
        fs::write(path.join("index.html"), "ignored content").unwrap();
        assert!(restore(&repo, &saved.id).is_err());
        assert_eq!(
            fs::read(path.join("index.html")).unwrap(),
            b"ignored content"
        );
    }
}
