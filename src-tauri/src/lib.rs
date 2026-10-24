//! RoMulti : point d'entrée Tauri. L'architecture est décrite dans docs/ARCHITECTURE.md.

// Public pour que les garanties de `RobloxCookie` soient vérifiées par des doctests.
pub mod accounts;
mod commands;
mod error;
mod launcher;
mod links;
mod multi;
mod roblox;
mod settings;
mod win;

use std::sync::{Arc, Mutex};

use tauri::Manager;

use crate::accounts::store::AccountStore;
use crate::multi::MultiInstance;
use crate::roblox::http::RobloxClient;
use crate::settings::Settings;

pub struct AppState {
    pub multi: Arc<MultiInstance>,
    pub accounts: Mutex<AccountStore>,
    pub roblox: RobloxClient,
    pub settings: Mutex<Settings>,
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // Toutes les données dans %LOCALAPPDATA%\io.github.azzury-dev.romulti\ :
            // local à la machine, jamais synchronisé par un profil itinérant.
            let data_dir = app.path().app_local_data_dir()?;

            let (settings, settings_error) = match settings::load(&data_dir.join("settings.json")) {
                Ok(s) => (s, None),
                Err(e) => (Settings::default(), Some(e)),
            };

            // Prendre les objets nommés le plus tôt possible, avant que l'utilisateur ne lance
            // un client.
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
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::multi::multi_status,
            commands::multi::multi_retry,
            commands::accounts::accounts_list,
            commands::accounts::account_add_cookie,
            commands::accounts::account_revalidate,
            commands::accounts::account_remove,
            commands::accounts::vault_status,
            commands::launch::link_resolve,
            commands::launch::launch,
        ])
        .run(tauri::generate_context!())
        .expect("erreur au démarrage de Tauri");
}
