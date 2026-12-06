pub mod commands;
pub mod db;
pub mod domain;
pub mod git;
pub mod github;
pub mod projects;
pub mod providers;
pub mod secrets;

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
            commands::projects::projects_add_local,
            commands::projects::projects_clone,
            commands::projects::projects_detections,
            commands::projects::projects_remove,
            commands::projects::projects_touch,
            commands::github::github_connect,
            commands::github::github_connection,
            commands::github::github_allowlist,
            commands::github::github_disconnect,
        ])
        .typ::<Project>()
        .typ::<ProviderId>()
        .typ::<Allowlist>()
        .typ::<GithubAccount>()
        .typ::<GithubConnectionDto>()
        .typ::<commands::projects::ProjectAdded>()
        .typ::<Detection>()
        .typ::<Confidence>()
        .typ::<domain::error::AppError>()
}

use commands::github::GithubConnection as GithubConnectionDto;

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

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(builder.invoke_handler())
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

            app.manage(AppState {
                db,
                secrets,
                github,
                allowlist: RwLock::new(allowlist),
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
