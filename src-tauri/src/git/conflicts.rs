use std::path::Path;

use git2::{Index, IndexConflict, Repository};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::git::ConflictFile;

use super::service::map_git_error;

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

pub(crate) fn conflict_paths(index: &Index) -> AppResult<Vec<String>> {
    let mut paths: Vec<String> = index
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
