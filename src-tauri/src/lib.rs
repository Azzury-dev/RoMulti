//! RoMulti : point d'entrée Tauri. L'architecture est décrite dans docs/ARCHITECTURE.md.

mod commands;
mod multi;
mod settings;
mod win;

use std::sync::Arc;

use tauri::Manager;

use crate::multi::MultiInstance;

pub struct AppState {
    pub multi: Arc<MultiInstance>,
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let (settings, settings_error) = match settings::load(&settings_path) {
                Ok(s) => (s, None),
                Err(e) => (settings::Settings::default(), Some(e)),
            };

            // Prendre les objets nommés le plus tôt possible, avant que l'utilisateur ne lance
            // un client.
            let multi = Arc::new(MultiInstance::new(
                settings.singleton_objects,
                settings_error,
            ));
            multi.refresh(false);
            multi::spawn_monitor(app.handle().clone(), multi.clone());

            app.manage(AppState { multi });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::multi::multi_status,
            commands::multi::multi_retry,
        ])
        .run(tauri::generate_context!())
        .expect("erreur au démarrage de Tauri");
}
