//! Login through the real Roblox page, in a dedicated WebView window.
//!
//! The window loads `roblox.com` (username + password, possibly 2FA/captcha: all of it handled by
//! Roblox, not by RoMulti). Once signed in, RoMulti reads the `.ROBLOSECURITY` cookie that the
//! browser stored for that session, then encrypts it like any other cookie.
//!
//! Guarantees:
//! - the window carries the label `roblox-login`, which is granted in **no** capability: the
//!   Roblox page therefore cannot call any RoMulti command (and `withGlobalTauri` is disabled);
//! - the window shares the app's WebView2 profile (WebView2 encrypts its cookies with DPAPI, like
//!   Edge). Before the login **and** on close, RoMulti clears the window's browsing data
//!   (`clear_all_browsing_data`): every login starts from a blank session and no Roblox session
//!   survives afterwards.
//!
//! Incognito mode is not used: WebView2 allows only one environment per process, so an incognito
//! window opened next to the main window would stay blank.

use std::time::Duration;

use tauri::{AppHandle, Manager, Runtime, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const LOGIN_LABEL: &str = "roblox-login";
const BLANK_URL: &str = "about:blank";
const LOGIN_URL: &str = "https://www.roblox.com/login";
const COOKIE_URL: &str = "https://www.roblox.com";
const ROBLOSECURITY: &str = ".ROBLOSECURITY";
/// Below this, the value is not a real session cookie (see `accounts::secret`).
const MIN_COOKIE_LEN: usize = 32;
/// Time given to WebView2 to finish clearing the session before opening the login page.
pub const RESET_DELAY: Duration = Duration::from_millis(600);

#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error("a login window is already open")]
    AlreadyOpen,
    #[error("could not open the login window: {0}")]
    Window(String),
    #[error("login cancelled (window closed)")]
    Cancelled,
    #[error("login timed out; try again")]
    TimedOut,
}

/// Opens the login window (blank at first). Fails when one is already open.
pub fn open_login_window<R: Runtime>(app: &AppHandle<R>) -> Result<WebviewWindow<R>, LoginError> {
    if app.get_webview_window(LOGIN_LABEL).is_some() {
        return Err(LoginError::AlreadyOpen);
    }
    let blank = Url::parse(BLANK_URL).expect("about:blank is valid");
    WebviewWindowBuilder::new(app, LOGIN_LABEL, WebviewUrl::External(blank))
        .title("Sign in to Roblox - RoMulti")
        .inner_size(480.0, 720.0)
        .focused(true)
        .build()
        .map_err(|e| LoginError::Window(e.to_string()))
}

pub fn clear_session<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.clear_all_browsing_data();
}

pub fn go_to_login<R: Runtime>(window: &WebviewWindow<R>) {
    if let Ok(url) = Url::parse(LOGIN_URL) {
        let _ = window.navigate(url);
    }
}

pub fn is_open<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(LOGIN_LABEL).is_some()
}

/// Reads the session's `.ROBLOSECURITY` cookie value, when present.
///
/// Must be called from an **async** command (off the main thread): otherwise WebView2's cookie
/// API deadlocks (see the docs of `WebviewWindow::cookies`).
pub fn read_roblosecurity<R: Runtime>(window: &WebviewWindow<R>) -> Option<String> {
    let url = Url::parse(COOKIE_URL).ok()?;
    let cookies = window.cookies_for_url(url).ok()?;
    cookies
        .into_iter()
        .find(|c| c.name() == ROBLOSECURITY)
        .map(|c| c.value().to_string())
        .filter(|value| value.len() >= MIN_COOKIE_LEN)
}

pub fn close_login_window<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.clear_all_browsing_data();
    let _ = window.close();
}
