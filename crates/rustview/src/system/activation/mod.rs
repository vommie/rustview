//! The focus for windows a launching program asked for (`docs/system_viewer.md`, "Focus and activation").
//!
//! - **Cold start**: the launcher's token (`XDG_ACTIVATION_TOKEN` on Wayland, `DESKTOP_STARTUP_ID` on X11) goes into the main
//!   window's attributes ([`create_main_window`]); winit hands it to the compositor when it makes the window. The variables are
//!   taken out of the environment at once ([`StartupTokens::take_from_env`]), so the programs `RustView` starts do not reuse them.
//! - **A start forwarded its files**: the running main window is activated with the forwarded token: on native Wayland through
//!   `xdg_activation_v1` (`wayland.rs`), without a token through `KWin` (`system::kwin::activate`); on X11 with
//!   `_NET_ACTIVE_WINDOW` (`viewer::x11::active_window`). A minimized window is restored; the window never moves.

mod wayland;

use crate::system::window_system::{self, WindowSystem};
use slint::winit_030::winit::platform::startup_notify::WindowAttributesExtStartupNotify;
use slint::winit_030::winit::window::{ActivationToken, WindowAttributes};
use std::sync::Mutex;

/// The launcher's tokens of this process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupTokens {
    /// `XDG_ACTIVATION_TOKEN` (Wayland).
    pub activation_token: Option<String>,
    /// `DESKTOP_STARTUP_ID` (X11 startup notification).
    pub startup_id: Option<String>,
}

impl StartupTokens {
    /// Reads both variables and removes them from the environment. Call it first thing in `main`, while no other thread runs.
    pub fn take_from_env() -> Self {
        let take = |name: &str| {
            let value = std::env::var(name).ok().filter(|v| !v.is_empty());
            // SAFETY: called at the very start of `main`, before any thread exists (nothing reads the environment concurrently).
            unsafe { std::env::remove_var(name) };
            value
        };
        Self {
            activation_token: take("XDG_ACTIVATION_TOKEN"),
            startup_id: take("DESKTOP_STARTUP_ID"),
        }
    }

    /// The token winit takes for a new window on `window_system`.
    fn for_window_system(&self, window_system: Option<WindowSystem>) -> Option<&str> {
        match window_system? {
            WindowSystem::Wayland => self.activation_token.as_deref(),
            WindowSystem::X11 => self.startup_id.as_deref(),
        }
    }
}

/// The cold start's token while the main window is made (taken by [`window_attributes_hook`]).
static MAKING_MAIN: Mutex<Option<String>> = Mutex::new(None);

/// Makes the main window (`make`) with the launcher's token in its attributes, so the compositor focuses it like the launch asked.
pub fn create_main_window<T>(tokens: &StartupTokens, make: impl FnOnce() -> T) -> T {
    let token = tokens.for_window_system(window_system::current().window_system());
    tracing::debug!(
        with_token = token.is_some(),
        "[SingleInstance: Activate] Making the main window"
    );
    if let Ok(mut slot) = MAKING_MAIN.lock() {
        *slot = token.map(str::to_owned);
    }
    let made = make();
    if let Ok(mut slot) = MAKING_MAIN.lock() {
        *slot = None;
    }
    made
}

/// The window attributes hook of Slint's winit backend (every window): the main window gets the cold start's token.
pub fn window_attributes_hook(attributes: WindowAttributes) -> WindowAttributes {
    match MAKING_MAIN.lock().ok().and_then(|mut slot| slot.take()) {
        Some(token) => attributes.with_activation_token(ActivationToken::from_raw(token)),
        None => attributes,
    }
}

/// Brings the main window to the front for a forwarded start (UI thread).
pub fn activate_main_window(window: &slint::Window, activation_token: Option<&str>, startup_id: Option<&str>) {
    activate(window, activation_token, startup_id, true);
}

/// Brings another window of `RustView` (the Multiview fullscreen) to the front for a forwarded start (UI thread). `KWin`'s
/// helper knows the main window only, so it is not asked: without a usable token the compositor decides.
pub fn activate_window(window: &slint::Window, activation_token: Option<&str>, startup_id: Option<&str>) {
    activate(window, activation_token, startup_id, false);
}

fn activate(window: &slint::Window, activation_token: Option<&str>, startup_id: Option<&str>, main: bool) {
    let activate_through_kwin = || {
        if main {
            activate_through_kwin();
        }
    };
    window.set_minimized(false);
    match window_system::current().window_system() {
        Some(WindowSystem::Wayland) => {
            let handed = activation_token.map(|token| wayland::activate(window, token));
            match handed {
                Some(Ok(())) => tracing::info!("[SingleInstance: Activate] The forwarded token went to the compositor"),
                Some(Err(reason)) => {
                    tracing::warn!(%reason, "[SingleInstance: Activate] The forwarded token could not be used; asking KWin");
                    activate_through_kwin();
                }
                None => activate_through_kwin(),
            }
        }
        Some(WindowSystem::X11) => {
            let activated = crate::viewer::get_raw_window_xid(window)
                .is_some_and(|xid| crate::viewer::activate_x11_window(xid, startup_id));
            tracing::info!(
                activated,
                with_timestamp = startup_id.and_then(crate::viewer::x11::startup_timestamp).is_some(),
                "[SingleInstance: Activate] _NET_ACTIVE_WINDOW sent"
            );
            // KWin weighs the request of an XWayland client against the Wayland window that has the focus and may refuse it.
            activate_through_kwin();
        }
        None => {}
    }
}

/// Without a usable token: `KWin` activates the window; without `KWin` the compositor decides.
fn activate_through_kwin() {
    crate::system::kwin::activate::activate_main_window(crate::system::app_dirs::runtime_dir());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_window_system_takes_its_own_token() {
        let tokens = StartupTokens {
            activation_token: Some("wl".into()),
            startup_id: Some("x_TIME1".into()),
        };
        assert_eq!(tokens.for_window_system(Some(WindowSystem::Wayland)), Some("wl"));
        assert_eq!(tokens.for_window_system(Some(WindowSystem::X11)), Some("x_TIME1"));
        assert_eq!(tokens.for_window_system(None), None);
    }
}
