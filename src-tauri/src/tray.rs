//! Notification-area icon (next to the clock).
//!
//! When the `closeToTray` option is on, the main window's close button hides it instead of
//! quitting: RoMulti keeps holding the multi-instance named objects while the Roblox clients are
//! running. Clicking the icon shows the window again; the menu offers Show / Quit.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Window};

use crate::AppState;

const MENU_SHOW: &str = "show";
const MENU_QUIT: &str = "quit";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, MENU_SHOW, "Show RoMulti", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &separator, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("RoMulti")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_SHOW => show_main_window(app),
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    // Tauri keeps the icon alive until the app exits.
    builder.build(app)?;
    Ok(())
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Called when the user closes a window: hides the main window instead of quitting when the
/// option is on. Returns true when the close should be cancelled. The Roblox login window is
/// never affected.
pub fn hide_instead_of_close(window: &Window) -> bool {
    if window.label() != "main" {
        return false;
    }
    let close_to_tray = window.try_state::<AppState>().is_none_or(|state| {
        state
            .settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .close_to_tray
    });
    if close_to_tray {
        let _ = window.hide();
    }
    close_to_tray
}
