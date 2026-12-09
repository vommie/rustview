//! The window system `RustView` runs on (X11, `XWayland` or native Wayland), chosen once at the start of `main`, before the first
//! window exists.
//!
//! An X11 session runs on X11. A Wayland session runs on native Wayland (user decision 2026-10-26 after the joint test of
//! `video-in-slint` M7, `docs/video_in_slint/WAYLAND.md`): videos and everything over them are drawn by Slint, the X11 features have
//! Wayland paths of their own (`KWin` keeps the window's place and the dialogs' parents, `system::kwin`; dragging files out,
//! `system::dnd::wayland_source`; the pointer lock, `ui::multiview::pointer_lock`); `RUSTVIEW_WINDOW_SYSTEM=x11` starts it as an
//! X11 program through `XWayland`. Every place
//! that depends on the window system (the clipboard tool, drag and drop, the logs) asks [`current`] instead of reading the
//! environment, which says "Wayland" while the windows are X11 windows.

mod choice;

pub use choice::{Choice, Decision, REQUEST_VARIABLE, RequestNote, SessionEnv, WaylandReason, WindowSystem, choose};

use slint::winit_030::SlintEvent;
use slint::winit_030::winit::event_loop::EventLoop;
use slint::winit_030::winit::platform::wayland::EventLoopBuilderExtWayland;
use slint::winit_030::winit::platform::x11::EventLoopBuilderExtX11;
use std::sync::OnceLock;

static CHOSEN: OnceLock<Choice> = OnceLock::new();

/// Reads what the choice needs from the environment of the process.
pub fn session_env() -> SessionEnv {
    let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    SessionEnv {
        wayland_display: set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET"),
        wayland_session: std::env::var("XDG_SESSION_TYPE").is_ok_and(|value| value.eq_ignore_ascii_case("wayland")),
        x11_display: set("DISPLAY"),
        request: std::env::var(REQUEST_VARIABLE).ok(),
    }
}

/// Chooses the window system (once; when `XWayland` is asked for, the X display is asked with one short connection), logs the choice and
/// keeps it for [`current`]. Called at the start of `main`, before Slint's backend is selected.
pub fn decide() -> Choice {
    *CHOSEN.get_or_init(|| {
        let decision = choose(&session_env(), || match crate::viewer::x11_display_answers() {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(%error, "[Startup: WindowSystem] XWayland does not answer");
                false
            }
        });
        log_decision(&decision);
        decision.choice
    })
}

/// The window system chosen at startup. Before [`decide`] ran (unit tests, the command line API) it is the environment's own
/// answer, without asking the X display.
pub fn current() -> Choice {
    CHOSEN
        .get()
        .copied()
        .unwrap_or_else(|| choose(&session_env(), || true).choice)
}

/// Makes Slint's winit backend open the chosen window system; winit itself would take Wayland whenever `WAYLAND_DISPLAY` is set.
/// The backend is forced through winit's event loop builder, not through the environment, so the programs `RustView` starts (a file
/// manager, "Open With" applications) still see the session as it is.
pub fn select_backend(selector: slint::BackendSelector, choice: Choice) -> slint::BackendSelector {
    let mut event_loop = EventLoop::<SlintEvent>::with_user_event();
    match choice.window_system() {
        Some(WindowSystem::X11) => {
            event_loop.with_x11();
            // The main window takes the cold start's startup id (`system::activation`).
            selector
                .with_winit_event_loop_builder(event_loop)
                .with_winit_window_attributes_hook(crate::system::activation::window_attributes_hook)
        }
        Some(WindowSystem::Wayland) => {
            event_loop.with_wayland();
            // Relative pointer motion for the minimap's pointer lock (Slint does not forward device events); the Multiview
            // fullscreen asks for its output before its window appears; the main window takes the cold start's activation token.
            selector
                .with_winit_event_loop_builder(event_loop)
                .with_winit_custom_application_handler(crate::ui::multiview::PointerLockEventHook)
                .with_winit_window_attributes_hook(|attributes| {
                    crate::system::activation::window_attributes_hook(crate::ui::multiview::fullscreen_attributes_hook(
                        attributes,
                    ))
                })
        }
        None => selector,
    }
}

fn log_decision(decision: &Decision) {
    match &decision.note {
        Some(RequestNote::Unknown(value)) => tracing::warn!(
            variable = REQUEST_VARIABLE,
            value = %value,
            "[Startup: WindowSystem] Unknown value ignored (known: wayland, x11, auto)"
        ),
        Some(RequestNote::WaylandUnavailable) => tracing::warn!(
            variable = REQUEST_VARIABLE,
            "[Startup: WindowSystem] Native Wayland was requested, but the session has no Wayland display"
        ),
        None => {}
    }
    let window_system = decision.choice.label();
    match decision.choice {
        Choice::X11Session => tracing::info!(
            window_system,
            "[Startup: WindowSystem] X11 session; RustView runs on X11"
        ),
        Choice::XWayland => tracing::info!(
            window_system,
            "[Startup: WindowSystem] Wayland session; RustView runs as an X11 program through XWayland"
        ),
        Choice::Wayland(reason) => {
            let why = match reason {
                WaylandReason::Session => "Wayland session",
                WaylandReason::Requested => "requested",
                WaylandReason::NoXDisplay => "XWayland was requested, but DISPLAY is not set",
                WaylandReason::XDisplayUnreachable => "XWayland was requested, but it does not answer",
            };
            tracing::info!(
                window_system,
                why,
                "[Startup: WindowSystem] RustView runs on native Wayland"
            );
        }
        Choice::NoDisplay => tracing::warn!(
            window_system,
            "[Startup: WindowSystem] Neither WAYLAND_DISPLAY nor DISPLAY is set; no window can be opened"
        ),
    }
}
