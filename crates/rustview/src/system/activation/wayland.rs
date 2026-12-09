//! `xdg_activation_v1` on the connection of Slint's winit windows (libwayland's foreign display, like `system::dnd::wayland_source`):
//! winit applies an activation token only to a window it creates, so the token another start forwards is handed to the compositor
//! here, for the main window's own surface. The protocol object has no events, so its queue is never dispatched after the bind.

use std::sync::OnceLock;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

struct Shared {
    connection: Connection,
    activation: XdgActivationV1,
    surface: WlSurface,
}

/// Made once, on the first activation (`None` when the compositor has no `xdg_activation_v1` or the window no surface yet).
static SHARED: OnceLock<Option<Shared>> = OnceLock::new();

struct State;

/// Asks the compositor to activate the main window with `token`. `Err` when that cannot be asked (the compositor may still refuse
/// the token, e.g. when the user clicked elsewhere meanwhile; Wayland does not tell).
pub fn activate(window: &slint::Window, token: &str) -> Result<(), String> {
    let shared = SHARED.get_or_init(|| match connect(window) {
        Ok(shared) => Some(shared),
        Err(reason) => {
            tracing::warn!(%reason, "[SingleInstance: Activate] No xdg-activation on this connection");
            None
        }
    });
    let shared = shared.as_ref().ok_or("xdg-activation is not available")?;
    shared.activation.activate(token.to_owned(), &shared.surface);
    shared.connection.flush().map_err(|e| e.to_string())
}

fn connect(window: &slint::Window) -> Result<Shared, String> {
    let handle = window.window_handle();
    let (Ok(win), Ok(display)) = (handle.window_handle(), handle.display_handle()) else {
        return Err("the window has no native handle".into());
    };
    let (RawWindowHandle::Wayland(win), RawDisplayHandle::Wayland(display)) = (win.as_raw(), display.as_raw()) else {
        return Err("not a Wayland window".into());
    };
    // SAFETY: the display pointer comes from winit's live `wl_display`, which outlives every window and so this connection.
    let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
    let connection = Connection::from_backend(backend);
    // SAFETY: the surface pointer is the main window's live `wl_surface` proxy on that display; the main window exists until the
    // process exits (it is only hidden at shutdown).
    let surface_id = unsafe { ObjectId::from_ptr(WlSurface::interface(), win.surface.as_ptr().cast()) }
        .map_err(|e| format!("the window's surface: {e:?}"))?;
    let surface = WlSurface::from_id(&connection, surface_id).map_err(|e| format!("the window's surface: {e}"))?;
    let (globals, queue) = registry_queue_init::<State>(&connection).map_err(|e| e.to_string())?;
    let activation: XdgActivationV1 = globals
        .bind(&queue.handle(), 1..=1, ())
        .map_err(|e| format!("xdg_activation_v1: {e}"))?;
    Ok(Shared {
        connection,
        activation,
        surface,
    })
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgActivationV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &XdgActivationV1,
        _: <XdgActivationV1 as Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
