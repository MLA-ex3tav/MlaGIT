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
pub mod vault;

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
            commands::projects::projects_relocate_missing,
            commands::projects::projects_logos,
            commands::projects::projects_set_icon,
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
            commands::github::github_create_repo_for_project,
            commands::git::git_init,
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
            commands::publish::preview_round_corners,
            commands::publish::preview_clear_cache,
            commands::web::web_preflight,
            commands::web::project_env_report,
            commands::web::project_env_compare,
            commands::web::preview_diagnostics,
            commands::web::preview_capture,
            commands::terminal::terminal_open,
            commands::terminal::terminal_write,
            commands::terminal::terminal_resize,
            commands::terminal::terminal_close,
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
            commands::env::env_cleanup_scan,
            commands::env::env_cleanup_run,
            commands::wireless::wireless_status,
            commands::wireless::wireless_pair,
            commands::wireless::wireless_connect,
            commands::wireless::wireless_disconnect,
            commands::wireless::wireless_run,
            commands::wireless::wireless_stop,
            commands::wireless::wireless_qr_start,
            commands::wireless::wireless_qr_poll,
            commands::wireless::wireless_qr_cancel,
            commands::vault::vault_list,
            commands::vault::vault_sync,
            commands::vault::vault_add_file,
            commands::vault::vault_restore,
            commands::vault::vault_remove_entry,
            commands::vault::vault_export,
            commands::vault::vault_import,
            commands::vault::vault_passphrase_status,
            commands::vault::vault_set_passphrase,
            commands::vault::vault_reveal_entry,
            commands::vault::vault_save_plain_entry,
            commands::vault::vault_export_plain_folder,
        ])
        .typ::<Project>()
        .typ::<ProviderId>()
        .typ::<Allowlist>()
        .typ::<GithubAccount>()
        .typ::<GithubConnectionDto>()
        .typ::<commands::projects::ProjectAdded>()
        .typ::<commands::projects::ProjectLogo>()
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
        .typ::<domain::publish::BuildTarget>()
        .typ::<domain::publish::WirelessStatus>()
        .typ::<domain::publish::WirelessQrPairing>()
        .typ::<domain::publish::WirelessQrPoll>()
        .typ::<domain::publish::WirelessDevice>()
        .typ::<domain::publish::MdnsService>()
        .typ::<domain::publish::WirelessSessionStatus>()
        .typ::<domain::publish::BuildResult>()
        .typ::<domain::publish::PreflightReport>()
        .typ::<domain::publish::PreflightStep>()
        .typ::<domain::publish::ProjectEnvReport>()
        .typ::<domain::publish::EnvVariable>()
        .typ::<commands::terminal::TerminalSessionInfo>()
        .typ::<domain::publish::SigningCandidate>()
        .typ::<domain::publish::GeneratedSigning>()
        .typ::<domain::publish::LastVersion>()
        .typ::<domain::publish::UpdateSimulation>()
        .typ::<domain::publish::ProviderDeployResult>()
        .typ::<domain::publish::PublishProgress>()
        .typ::<env::dependencies::DependencyUpdateProgress>()
        .typ::<env::cleanup::CleanupItem>()
        .typ::<env::cleanup::CleanupReport>()
        .typ::<env::cleanup::CleanupResult>()
        .typ::<env::dependencies::DependencyProgressItem>()
        .typ::<vault::VaultEntry>()
        .typ::<vault::VaultSyncResult>()
        .typ::<vault::VaultRestoreResult>()
        .typ::<vault::VaultExportResult>()
        .typ::<vault::VaultRevealedEntry>()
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
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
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

            let vault_dir = data_dir.join("vault");

            app.manage(AppState {
                db,
                secrets,
                github,
                allowlist: RwLock::new(allowlist),
                preview_mobile,
                terminals: Arc::new(commands::terminal::TerminalManager::new()),
                vault_dir,
            });

            builder.mount_events(app);

            // The main window is created here instead of tauri.conf.json so a
            // transient WebView2 profile lock (for example right after another
            // instance exits) can be retried instead of aborting setup.
            let mut last_error = None;
            for attempt in 0..4 {
                match tauri::WebviewWindowBuilder::new(
                    app,
                    "main",
                    tauri::WebviewUrl::App("index.html".into()),
                )
                .title("MlaGIT")
                .inner_size(1280.0, 820.0)
                .min_inner_size(960.0, 640.0)
                .build()
                {
                    Ok(_) => {
                        last_error = None;
                        break;
                    }
                    Err(error) => {
                        last_error = Some(error);
                        if attempt < 3 {
                            std::thread::sleep(std::time::Duration::from_millis(400));
                        }
                    }
                }
            }
            if let Some(error) = last_error {
                eprintln!(
                    "MlaGIT no pudo crear la ventana WebView2: {error}. \
                     Cierra cualquier otra instancia de MlaGIT e inténtalo de nuevo."
                );
                app.handle().exit(1);
            }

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
