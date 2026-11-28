//! Commands of the application itself.

/// Quits RoMulti (File > Quit menu). The window's close button, on the other hand, may only hide
/// it to the notification area (see `tray.rs`).
#[tauri::command]
pub fn app_quit(app: tauri::AppHandle) {
    app.exit(0);
}
