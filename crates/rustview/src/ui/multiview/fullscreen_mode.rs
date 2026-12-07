//! Puts the Multiview fullscreen window into the fullscreen state on the chosen monitor, for the window system `RustView` runs on.
//!
//! X11 (also through `XWayland`): `_NET_WM_STATE` and `_NET_WM_FULLSCREEN_MONITORS` on the window's XID (`viewer::x11::wm_state`).
//! Native Wayland has no XID and the client cannot place a window, but it can ask for the fullscreen on an output before its window
//! appears: the window is made with winit's borderless fullscreen on the monitor's output ([`window_attributes_hook`]), so the
//! compositor maps it there in the fullscreen state from its first frame (`xdg_toplevel.set_fullscreen(output)` before the first
//! commit; `KWin` 6 places the window on that output). Asking only after the window is shown would show it first where the compositor
//! puts new windows (the output of the last pointer motion) at its normal size, then move and grow it.

use crate::system::MonitorInfo;
use crate::system::window_system::{self, WindowSystem};
use crate::viewer::{force_x11_fullscreen_on_monitor, get_raw_window_xid, is_x11_window_fullscreen};
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::monitor::MonitorHandle;
use slint::winit_030::winit::window::{Fullscreen, WindowAttributes};
use slint::{ComponentHandle, Timer};
use std::cell::RefCell;
use std::time::Duration;

thread_local! {
    /// The fullscreen the next window Slint makes gets from its first frame (native Wayland); taken by that window.
    static OPENING: RefCell<Option<Opening>> = const { RefCell::new(None) };
}

/// The output a window that is being made starts fullscreen on; `None` lets the compositor choose.
struct Opening(Option<MonitorHandle>);

/// Slint's hook for the winit attributes of every window it makes (native Wayland, see `system::window_system::select_backend`):
/// the window made inside [`make_fullscreen_on`] starts in the fullscreen state on its output, every other window is left as it is.
pub fn window_attributes_hook(attributes: WindowAttributes) -> WindowAttributes {
    match OPENING.with(|o| o.borrow_mut().take()) {
        Some(Opening(output)) => attributes.with_fullscreen(Some(Fullscreen::Borderless(output))),
        None => attributes,
    }
}

/// Runs `make` (which makes one Slint window) so that its window starts fullscreen on `output` (native Wayland).
pub(super) fn make_fullscreen_on<T>(output: Option<MonitorHandle>, make: impl FnOnce() -> T) -> T {
    OPENING.with(|o| *o.borrow_mut() = Some(Opening(output)));
    let made = make();
    OPENING.with(|o| o.borrow_mut().take());
    made
}

/// The Wayland output of `monitor` among the outputs `window` knows: by connector name (winit has the compositor's output name), else
/// by position.
pub(super) fn output_of(window: &slint::Window, monitor: &MonitorInfo) -> Option<MonitorHandle> {
    window
        .with_winit_window(|w| {
            let outputs: Vec<MonitorHandle> = w.available_monitors().collect();
            outputs
                .iter()
                .find(|m| m.name().is_some_and(|n| n.eq_ignore_ascii_case(&monitor.connector)))
                .or_else(|| {
                    outputs.iter().find(|m| {
                        let p = m.position();
                        p.x == monitor.x && p.y == monitor.y
                    })
                })
                .cloned()
        })
        .flatten()
}

/// The name of the output the compositor shows `window` on (the first it entered), `None` before winit knows it.
pub(super) fn current_output(window: &slint::Window) -> Option<String> {
    window
        .with_winit_window(|w| w.current_monitor().and_then(|m| m.name()))
        .flatten()
}

/// When the fullscreen state is checked after the request, and how often it is asked for again. On X11 the window is reused for
/// every fullscreen; when it is shown again the request can be lost: it can reach the window manager before it manages the window
/// again, which then maximizes the screen-sized window instead (2 of 9 opens on the virtualized test machine). On native Wayland the
/// window starts fullscreen (it is made anew for every open), so the check only logs the output it landed on, and asks again only when
/// the compositor did not take the state.
const CONFIRM_DELAY: Duration = Duration::from_millis(200);
const CONFIRM_TRIES: u32 = 3;

/// Whether the window system runs the fullscreen without an X11 window.
pub(super) fn is_wayland() -> bool {
    window_system::current().window_system() == Some(WindowSystem::Wayland)
}

/// The window's handle for the fullscreen once it exists: its XID on X11, `Some(0)` on native Wayland as soon as winit made the
/// window and Slint knows its size, `None` before. On Wayland the window exists before Slint took the size of the compositor's
/// first configure: tiles laid out then were made for a 1x1 window and showed only the background until the next resize.
pub(super) fn native_handle(window: &slint::Window) -> Option<u64> {
    if is_wayland() {
        let size = window.size();
        (window.has_winit_window() && size.width > 1 && size.height > 1).then_some(0)
    } else {
        get_raw_window_xid(window)
    }
}

/// Enters the fullscreen state on `monitor`; `xid` is the window's XID from [`native_handle`] (0 on Wayland). The state is checked
/// again shortly afterwards and asked for once more when the window manager did not take it.
/// On native Wayland the window was made fullscreen on its output already ([`make_fullscreen_on`]): it is only asked again when it is
/// not, because asking a shown window moves and resizes it in view.
pub(super) fn enter<C: ComponentHandle + 'static>(component: &C, xid: u64, monitor: &MonitorInfo) {
    if xid != 0 || is_fullscreen(component.window(), xid) != Some(true) {
        request(component.window(), xid, monitor);
    }
    confirm(component.as_weak(), xid, monitor.clone(), 1);
}

fn request(window: &slint::Window, xid: u64, monitor: &MonitorInfo) {
    if xid != 0 {
        force_x11_fullscreen_on_monitor(xid, monitor.index, monitor.x, monitor.y, monitor.width, monitor.height);
        return;
    }
    let output = output_of(window, monitor);
    let matched = window.with_winit_window(|w| {
        let matched = output.is_some();
        // Leaving the state first makes the request a real change for the compositor after the window was hidden fullscreen.
        w.set_fullscreen(None);
        w.set_fullscreen(Some(Fullscreen::Borderless(output)));
        matched
    });
    tracing::info!(
        monitor = monitor.index,
        output_matched = matched.unwrap_or(false),
        "[Multiview: Open] Wayland borderless fullscreen requested"
    );
}

/// Whether the window is shown in the fullscreen state; `None` when that cannot be told. On Wayland it is the state of the
/// compositor's last configure that winit keeps.
fn is_fullscreen(window: &slint::Window, xid: u64) -> Option<bool> {
    if xid != 0 {
        is_x11_window_fullscreen(xid)
    } else {
        window.with_winit_window(|w| w.fullscreen().is_some())
    }
}

fn confirm<C: ComponentHandle + 'static>(component: slint::Weak<C>, xid: u64, monitor: MonitorInfo, attempt: u32) {
    Timer::single_shot(CONFIRM_DELAY, move || {
        let Some(component) = component.upgrade() else {
            return;
        };
        let window = component.window();
        if !window.is_visible() {
            return;
        }
        let state = is_fullscreen(window, xid);
        if state != Some(false) {
            if xid == 0 && attempt == 1 {
                let output = current_output(window);
                let on_target = output
                    .as_deref()
                    .is_some_and(|o| o.eq_ignore_ascii_case(&monitor.connector));
                if on_target {
                    tracing::info!(output = %monitor.connector, "[Multiview: Open] Fullscreen on the chosen output");
                } else {
                    tracing::warn!(
                        target_output = %monitor.connector,
                        output = output.as_deref().unwrap_or("unknown"),
                        "[Multiview: Open] The compositor shows the fullscreen on another output"
                    );
                }
            }
            return;
        }
        tracing::warn!(
            window_xid = xid,
            attempt,
            "[Multiview: Open] The window manager did not take the fullscreen state; asking again"
        );
        request(window, xid, &monitor);
        if attempt < CONFIRM_TRIES {
            confirm(component.as_weak(), xid, monitor, attempt + 1);
        }
    });
}
