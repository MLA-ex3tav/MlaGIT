pub mod commands;
pub mod db;
pub mod domain;
pub mod env;
pub mod git;
pub mod github;
pub mod projects;
pub mod providers;
pub mod publish;
pub mod secrets;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use tauri::Manager;
use tauri_specta::Builder;

use commands::AppState;
use db::Db;
use domain::project::Project;
use domain::provider::ProviderId;
use github::{Allowlist, GithubAccount, GithubClient};
use providers::{Confidence, Detection};
use secrets::{KeyringStore, SecretStore};

#[cfg(debug_assertions)]
const BINDINGS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/lib/bindings.ts");

#[tauri::command]
#[specta::specta]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Single source of truth for the typed IPC surface. Used by `run()` and by
/// the bindings export test so the frontend never imports a stale DTO.
pub fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(tauri_specta::collect_commands![
            app_version,
            commands::projects::projects_list,
            commands::projects::open_project_path,
            commands::projects::projects_add_local,
            commands::projects::projects_clone,
            commands::projects::projects_detections,
            commands::projects::projects_remove,
            commands::projects::projects_touch,
            commands::github::github_connect,
            commands::github::github_connection,
            commands::github::github_device_start,
            commands::github::github_device_poll,
            commands::github::github_allowlist,
            commands::github::github_disconnect,
            commands::github::github_pulls,
            commands::github::github_pull_detail,
            commands::github::github_create_pull,
            commands::github::github_actions,
            commands::github::github_releases,
            commands::github::github_create_release,
            commands::github::github_rate_limit,
            commands::github::github_detect_cli,
            commands::github::github_import_cli,
            commands::git::git_status,
            commands::git::git_diff,
            commands::git::git_commit_diff,
            commands::git::git_stage,
            commands::git::git_unstage,
            commands::git::git_stage_hunks,
            commands::git::git_commit,
            commands::git::git_fetch,
            commands::git::git_pull,
            commands::git::git_push,
            commands::git::git_log,
            commands::git::git_commit_detail,
            commands::git::git_branches,
            commands::git::git_create_branch,
            commands::git::git_checkout,
            commands::git::git_delete_branch,
            commands::git::git_merge,
            commands::git::git_conflicts,
            commands::git::git_resolve_conflict,
            commands::git::git_conflict_content,
            commands::git::git_resolve_conflict_manual,
            commands::providers::providers_list,
            commands::providers::providers_set_token,
            commands::providers::providers_test,
            commands::providers::providers_clear_token,
            commands::providers::providers_deploys,
            commands::providers::providers_deploy_history,
            commands::providers::providers_deploy,
            commands::providers::providers_cancel_deployment,
            commands::operations::cancel_operation,
            commands::providers::providers_detect,
            commands::providers::providers_import_detected,
            commands::publish::publish_info,
            commands::publish::publish_dev_status,
            commands::publish::publish_dev_run,
            commands::publish::publish_dev_stop,
            commands::publish::publish_web_preview,
            commands::publish::preview_touch_cursor,
            commands::web::web_preflight,
            commands::web::project_env_report,
            commands::web::project_env_compare,
            commands::web::preview_diagnostics,
            commands::web::preview_capture,
            commands::checkpoints::web_checkpoints_list,
            commands::checkpoints::web_checkpoint_save,
            commands::checkpoints::web_checkpoint_restore,
            commands::publish::publish_build,
            commands::publish::publish_release_preview,
            commands::publish::publish_release,
            commands::publish::publish_last_version,
            commands::publish::publish_simulate_update,
            commands::publish::publish_set_signing,
            commands::publish::publish_clear_signing,
            commands::publish::publish_import_signing,
            commands::publish::publish_generate_signing,
            commands::env::env_status,
            commands::env::env_run,
            commands::env::env_stop,
            commands::env::env_log,
            commands::env::env_dependencies,
            commands::env::env_update_dependency,
            commands::env::env_update_dependencies,
        ])
        .typ::<Project>()
        .typ::<ProviderId>()
        .typ::<Allowlist>()
        .typ::<GithubAccount>()
        .typ::<GithubConnectionDto>()
        .typ::<commands::projects::ProjectAdded>()
        .typ::<Detection>()
        .typ::<Confidence>()
        .typ::<domain::git::WorktreeStatus>()
        .typ::<domain::git::FileDiff>()
        .typ::<domain::git::CommitSummary>()
        .typ::<domain::git::BranchInfo>()
        .typ::<domain::git::MergeResult>()
        .typ::<domain::git::CommitResult>()
        .typ::<domain::git::ConflictFile>()
        .typ::<domain::git::SyncOutcome>()
        .typ::<domain::git::FileChangeKind>()
        .typ::<domain::github_api::PullRequestSummary>()
        .typ::<domain::github_api::PullRequestDetail>()
        .typ::<domain::github_api::CheckRun>()
        .typ::<domain::github_api::CreatePullRequest>()
        .typ::<domain::github_api::WorkflowRun>()
        .typ::<domain::github_api::ReleaseInfo>()
        .typ::<domain::github_api::CreateRelease>()
        .typ::<domain::github_api::RateLimit>()
        .typ::<domain::github_api::PublishedRelease>()
        .typ::<domain::github_api::GithubConnection>()
        .typ::<domain::github_api::DeviceCode>()
        .typ::<domain::github_api::DevicePoll>()
        .typ::<domain::deploy::DeployCard>()
        .typ::<domain::deploy::DeployState>()
        .typ::<domain::deploy::ProviderInfo>()
        .typ::<domain::deploy::ProviderHealth>()
        .typ::<domain::deploy::DetectedCredential>()
        .typ::<domain::github_api::DetectedGithubToken>()
        .typ::<domain::publish::BuildInfo>()
        .typ::<domain::publish::EnvironmentInfo>()
        .typ::<domain::publish::EnvironmentCommands>()
        .typ::<domain::publish::EnvSessionStatus>()
        .typ::<domain::publish::BuildResult>()
        .typ::<domain::publish::PreflightReport>()
        .typ::<domain::publish::PreflightStep>()
        .typ::<domain::publish::ProjectEnvReport>()
        .typ::<domain::publish::EnvVariable>()
        .typ::<domain::publish::SigningCandidate>()
        .typ::<domain::publish::GeneratedSigning>()
        .typ::<domain::publish::LastVersion>()
        .typ::<domain::publish::UpdateSimulation>()
        .typ::<domain::publish::ProviderDeployResult>()
        .typ::<domain::error::AppError>()
}

use domain::github_api::GithubConnection as GithubConnectionDto;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = specta_builder();

    #[cfg(debug_assertions)]
    builder
        .export(
            specta_typescript::Typescript::default(),
            BINDINGS_PATH,
        )
        .expect("failed to export typescript bindings");

    let preview_mobile = Arc::new(AtomicBool::new(false));
    let page_load_preview_mobile = Arc::clone(&preview_mobile);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(builder.invoke_handler())
        .on_page_load(move |webview, payload| {
            if webview.label().starts_with("web-preview-") {
                let _ = webview.eval(commands::web::DIAGNOSTICS_INSTALL_SCRIPT);
                if payload.event() == tauri::webview::PageLoadEvent::Finished
                    && page_load_preview_mobile.load(Ordering::SeqCst) {
                    let _ = webview.eval(commands::publish::TOUCH_CURSOR_SCRIPT);
                }
            }
        })
        .setup(move |app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("no se pudo resolver el directorio de datos");
            let db = Db::open(&data_dir.join("mlagit.db")).expect("no se pudo abrir la base de datos");

            let allowlist_json = db
                .with(|conn| db::queries::get_setting(conn, "github.allowlist"))
                .expect("no se pudo leer la allowlist");
            let allowlist: Vec<String> = allowlist_json
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();

            let secrets: Arc<dyn SecretStore> = Arc::new(KeyringStore::new());
            let github = GithubClient::new().expect("no se pudo crear el cliente de GitHub");

            // Precalienta el runtime Node en segundo plano mientras WebView2
            // carga la interfaz: el primer publish_info ya lo encuentra cacheado.
            std::thread::spawn(|| {
                let _ = crate::env::runtime::resolve_system_runtime("node");
            });

            app.manage(AppState {
                db,
                secrets,
                github,
                allowlist: RwLock::new(allowlist),
                preview_mobile,
            });

            builder.mount_events(app);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    #[test]
    fn exports_typescript_bindings() {
        let builder = super::specta_builder();
        builder
            .export(
                specta_typescript::Typescript::default(),
                super::BINDINGS_PATH,
            )
            .expect("bindings export failed");
    }
}
