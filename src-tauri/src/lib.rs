//! RoMulti: Tauri entry point. The architecture is described in docs/ARCHITECTURE.md.

// Public so that the guarantees of `RobloxCookie` can be checked by doctests.
pub mod accounts;
mod commands;
mod error;
mod instances;
mod launcher;
mod links;
mod login;
mod multi;
mod roblox;
mod settings;
mod tray;
mod win;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tauri::{Manager, WindowEvent};

use crate::accounts::store::AccountStore;
use crate::instances::LaunchRegistry;
use crate::multi::MultiInstance;
use crate::roblox::http::RobloxClient;
use crate::settings::Settings;

pub struct AppState {
    pub multi: Arc<MultiInstance>,
    pub accounts: Mutex<AccountStore>,
    pub roblox: RobloxClient,
    pub settings: Mutex<Settings>,
    /// Clients launched by RoMulti during this session (PID -> account).
    pub instances: LaunchRegistry,
    /// Path to `settings.json`, so changed settings can be written back.
    pub settings_path: PathBuf,
}

pub fn run() {
    tauri::Builder::default()
        // First: starting RoMulti again brings the existing window back (often hidden in the
        // notification area) instead of opening a second RoMulti that would fight over the named
        // objects.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app)
        }))
        .setup(|app| {
            // Everything lives in %LOCALAPPDATA%\io.github.azzury-dev.romulti\: local to the
            // machine, never synced by a roaming profile.
            let data_dir = app.path().app_local_data_dir()?;
            let settings_path = data_dir.join("settings.json");

            let (settings, settings_error) = match settings::load(&settings_path) {
                Ok(s) => (s, None),
                Err(e) => (Settings::default(), Some(e)),
            };

            // Claim the named objects as early as possible, before the user launches a client.
            let multi = Arc::new(MultiInstance::new(
                settings.singleton_objects.clone(),
                settings_error,
            ));
            multi.refresh(false);
            multi::spawn_monitor(app.handle().clone(), multi.clone());

            app.manage(AppState {
                multi,
                accounts: Mutex::new(AccountStore::open(&data_dir)),
                roblox: RobloxClient::new()?,
                settings: Mutex::new(settings),
                instances: LaunchRegistry::default(),
                settings_path,
            });
            tray::create(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && tray::hide_instead_of_close(window)
            {
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::multi::multi_status,
            commands::multi::multi_retry,
            commands::accounts::accounts_list,
            commands::accounts::account_add_cookie,
            commands::accounts::account_add_login,
            commands::accounts::account_revalidate,
            commands::accounts::account_update,
            commands::accounts::accounts_reorder,
            commands::accounts::account_remove,
            commands::accounts::vault_status,
            commands::launch::link_resolve,
            commands::launch::launch,
            commands::launch::client_check,
            commands::instances::instances_list,
            commands::instances::instance_close,
            commands::instances::instance_set_eco,
            commands::settings::settings_get,
            commands::settings::settings_set,
            commands::app::app_quit,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Tauri");
}
