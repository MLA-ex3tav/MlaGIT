use tauri::{AppHandle, Emitter, State};

use crate::commands::{blocking, AppState};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::project::Project;
use crate::domain::git::{
    BranchInfo, CommitResult, CommitSummary, ConflictFile, FileDiff, MergeResult, WorktreeStatus,
};
use crate::git::{branches, commit, conflicts, diff, history, stage, status, sync};

#[tauri::command]
#[specta::specta]
pub async fn git_init(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Project> {
    let service = state.git_service();
    let row = blocking(move || service.init_repository(&project_id)).await?;
    let project = crate::commands::project_dto(&row);
    let _ = app.emit("project://touched", &project.id);
    Ok(project)
}

#[tauri::command]
#[specta::specta]
pub async fn git_status(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<WorktreeStatus> {
    let service = state.git_service();
    blocking(move || service.with_repo(&project_id, |repo, _| status::status(repo))).await
}

#[tauri::command]
#[specta::specta]
pub async fn git_diff(
    state: State<'_, AppState>,
    project_id: String,
    staged: bool,
    path: Option<String>,
) -> AppResult<Vec<FileDiff>> {
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| {
            if staged {
                diff::staged_diff(repo, path.as_deref())
            } else {
                diff::worktree_diff(repo, path.as_deref())
            }
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_commit_diff(
    state: State<'_, AppState>,
    project_id: String,
    sha: String,
    path: Option<String>,
) -> AppResult<Vec<FileDiff>> {
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| {
            diff::commit_diff(repo, &sha, path.as_deref())
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_stage(
    state: State<'_, AppState>,
    project_id: String,
    paths: Vec<String>,
) -> AppResult<()> {
    let service = state.git_service();
    blocking(move || service.with_repo(&project_id, |repo, _| stage::stage_paths(repo, &paths)))
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_unstage(
    state: State<'_, AppState>,
    project_id: String,
    paths: Vec<String>,
) -> AppResult<()> {
    let service = state.git_service();
    blocking(move || service.with_repo(&project_id, |repo, _| stage::unstage_paths(repo, &paths)))
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_stage_hunks(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    hunk_ids: Vec<u32>,
) -> AppResult<()> {
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| {
            stage::stage_hunks(repo, &path, &hunk_ids)
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_commit(
    state: State<'_, AppState>,
    project_id: String,
    message: String,
    amend: bool,
) -> AppResult<CommitResult> {
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| commit::commit(repo, &message, amend))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_fetch(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    let service = state.git_service();
    blocking(move || service.with_repo(&project_id, |repo, pat| sync::fetch(repo, pat.as_deref())))
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_pull(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<MergeResult> {
    let service = state.git_service();
    blocking(move || service.with_repo(&project_id, |repo, pat| sync::pull(repo, pat.as_deref())))
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_push(state: State<'_, AppState>, project_id: String) -> AppResult<String> {
    let service = state.git_service();
    blocking(move || service.with_repo(&project_id, |repo, pat| sync::push(repo, pat.as_deref())))
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_log(
    state: State<'_, AppState>,
    project_id: String,
    limit: Option<u32>,
    skip: Option<u32>,
) -> AppResult<Vec<CommitSummary>> {
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| {
            history::log(
                repo,
                limit.unwrap_or(50) as usize,
                skip.unwrap_or(0) as usize,
            )
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_commit_detail(
    state: State<'_, AppState>,
    project_id: String,
    sha: String,
) -> AppResult<Vec<FileDiff>> {
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| {
            history::commit_detail(repo, &sha).map(|(_, files)| files)
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_branches(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<BranchInfo>> {
    let service = state.git_service();
    blocking(move || service.with_repo(&project_id, |repo, _| branches::list(repo))).await
}

#[tauri::command]
#[specta::specta]
pub async fn git_create_branch(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    checkout: bool,
) -> AppResult<()> {
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| {
            branches::create(repo, &name, checkout)
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_checkout(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
) -> AppResult<()> {
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| branches::checkout_branch(repo, &name))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_delete_branch(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
) -> AppResult<()> {
    let service = state.git_service();
    blocking(move || service.with_repo(&project_id, |repo, _| branches::delete(repo, &name)))
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_merge(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
) -> AppResult<MergeResult> {
    let service = state.git_service();
    blocking(move || service.with_repo(&project_id, |repo, _| branches::merge(repo, &name))).await
}

#[tauri::command]
#[specta::specta]
pub async fn git_conflicts(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<ConflictFile>> {
    let service = state.git_service();
    blocking(move || service.with_repo(&project_id, |repo, _| conflicts::list(repo))).await
}

#[tauri::command]
#[specta::specta]
pub async fn git_resolve_conflict(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    strategy: String,
) -> AppResult<()> {
    let ours = match strategy.as_str() {
        "ours" => true,
        "theirs" => false,
        _ => {
            return Err(AppError::new(
                ErrorCode::Config,
                "estrategia de resolución inválida",
            ))
        }
    };
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| {
            conflicts::resolve(repo, &path, ours)
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_conflict_content(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> AppResult<String> {
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| {
            conflicts::read_conflicted(repo, &path)
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_resolve_conflict_manual(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    content: String,
) -> AppResult<()> {
    let service = state.git_service();
    blocking(move || {
        service.with_repo(&project_id, |repo, _| {
            conflicts::resolve_manual(repo, &path, &content)
        })
    })
    .await
}
