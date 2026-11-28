//! Settings commands: read and write `settings.json` (no secret).

use serde::Serialize;
use tauri::State;

use crate::AppState;
use crate::error::AppError;
use crate::roblox::client_locator;
use crate::settings;

/// Settings exposed to the frontend (the subset editable from the UI).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub locale: String,
    pub client_path: Option<String>,
    pub launch_stagger_ms: u64,
    pub close_to_tray: bool,
}

fn view(settings: &settings::Settings) -> SettingsView {
    SettingsView {
        locale: settings.locale.clone(),
        client_path: settings.client_path.clone(),
        launch_stagger_ms: settings.launch_stagger_ms,
        close_to_tray: settings.close_to_tray,
    }
}

#[tauri::command(async)]
pub fn settings_get(state: State<'_, AppState>) -> SettingsView {
    view(&state.settings.lock().unwrap_or_else(|e| e.into_inner()))
}

#[tauri::command(async)]
pub fn settings_set(
    state: State<'_, AppState>,
    locale: String,
    client_path: Option<String>,
    launch_stagger_ms: u64,
    close_to_tray: bool,
) -> Result<SettingsView, AppError> {
    // The path is checked on save (the error is shown in the options dialog), then stored
    // normalized: without quotes, and completed with RobloxPlayerBeta.exe when it is a folder.
    let client_path = match client_path.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => Some(
            client_locator::configured_path(p)?
                .to_string_lossy()
                .into_owned(),
        ),
        _ => None,
    };

    let mut settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
    settings.locale = normalize_locale(&locale);
    settings.client_path = client_path;
    // Capped at 60 s: beyond that, the value was entered by mistake.
    settings.launch_stagger_ms = launch_stagger_ms.min(60_000);
    settings.close_to_tray = close_to_tray;
    settings::save(&state.settings_path, &settings).map_err(AppError::Settings)?;
    Ok(view(&settings))
}

fn normalize_locale(input: &str) -> String {
    let locale = input.trim();
    if locale.is_empty() {
        "en_us".to_string()
    } else {
        locale.to_string()
    }
}
