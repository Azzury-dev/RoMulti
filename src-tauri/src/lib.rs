//! RoMulti : point d'entrée Tauri. L'architecture est décrite dans docs/ARCHITECTURE.md.

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![])
        .run(tauri::generate_context!())
        .expect("erreur au démarrage de Tauri");
}
