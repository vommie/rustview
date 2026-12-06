//! Dragging files to other programs on native Wayland (the X11 side is `viewer::x11::xdnd`). Wayland drags are started by the
//! client with `wl_data_device.start_drag`, which needs the serial of the pointer press that began the drag; neither winit nor
//! Slint hands it out. So `RustView` keeps a few Wayland objects of its own on the same connection as its windows (libwayland's
//! foreign display): a pointer that only records the serials of button presses, a data device and the data device manager, all on
//! an event queue of their own that a worker thread dispatches. When a media drag leaves the main window, [`start`] offers the
//! files as `text/uri-list` (and plain text paths) with the "copy" action, the drag ghost as the drag icon, and the compositor runs
//! the drag from there; the worker answers the target's data requests.
//!
//! `RustView` takes no drops through this data device (drops onto `RustView` are not a feature): offers that reach it are refused.

use std::io::Write;
use std::os::fd::{AsFd, OwnedFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::WlDataOffer;
use wayland_client::protocol::wl_data_source::{self, WlDataSource};
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child};

use crate::viewer::x11::GhostPixels;

const URI_LIST: &str = "text/uri-list";
const PLAIN_UTF8: &str = "text/plain;charset=utf-8";
const PLAIN: &str = "text/plain";

/// The objects of `RustView`'s own on its Wayland connection, made once after the main window's first frame.
struct Shared {
    connection: Connection,
    queue: QueueHandle<State>,
    manager: WlDataDeviceManager,
    device: WlDataDevice,
    compositor: WlCompositor,
    shm: WlShm,
    /// The main window's surface: the origin of every drag.
    origin: WlSurface,
}

static SHARED: OnceLock<Option<Shared>> = OnceLock::new();
/// The serial of the newest left button press on one of `RustView`'s surfaces (0 = none yet).
static PRESS_SERIAL: AtomicU32 = AtomicU32::new(0);
/// The drag icon of the newest drag: destroyed when the next drag starts (the compositor shows it until the drag ends).
static LAST_ICON: Mutex<Option<WlSurface>> = Mutex::new(None);
/// The ghost card of the drag in progress, drawn ahead (`prepare_icon`).
static PREPARED_ICON: Mutex<Option<GhostPixels>> = Mutex::new(None);

/// The worker's state: what the data offers that reach `RustView` are (refused) and nothing else.
#[derive(Default)]
struct State {
    offer: Option<WlDataOffer>,
}

/// What one drag offers.
struct Payload {
    uri_list: Vec<u8>,
    text: Vec<u8>,
    files: usize,
}

/// Makes the objects on the connection of `window` (the main window) and starts the worker. Does nothing off native Wayland or
/// when called again; failures are logged, dragging out then stays unavailable.
pub fn attach(window: &slint::Window) {
    SHARED.get_or_init(|| match connect(window) {
        Ok(shared) => {
            tracing::info!("[SystemDnd: Wayland] Ready to drag files to other programs");
            Some(shared)
        }
        Err(error) => {
            tracing::warn!(%error, "[SystemDnd: Wayland] Dragging files to other programs is not available");
            None
        }
    });
}

/// Whether [`start`] can run (native Wayland, the objects exist and a press was seen).
pub fn available() -> bool {
    SHARED.get().is_some_and(Option::is_some)
}

fn connect(window: &slint::Window) -> Result<Shared, String> {
    let handle = window.window_handle();
    let (Ok(win), Ok(display)) = (handle.window_handle(), handle.display_handle()) else {
        return Err("the window has no native handle".into());
    };
    let (RawWindowHandle::Wayland(win), RawDisplayHandle::Wayland(display)) = (win.as_raw(), display.as_raw()) else {
        return Err("not a Wayland window".into());
    };
    // SAFETY: the display pointer comes from winit's live `wl_display`, which outlives every window and so this connection (the
    // objects made here are never used after the event loop ends: the process exits).
    let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
    let connection = Connection::from_backend(backend);
    // SAFETY: the surface pointer is the main window's live `wl_surface` proxy on that display; the main window exists until the
    // process exits (it is only hidden at shutdown).
    let origin_id = unsafe { ObjectId::from_ptr(WlSurface::interface(), win.surface.as_ptr().cast()) }
        .map_err(|e| format!("the window's surface: {e:?}"))?;
    let origin = WlSurface::from_id(&connection, origin_id).map_err(|e| format!("the window's surface: {e}"))?;
    let (globals, mut queue) = registry_queue_init::<State>(&connection).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let seat: WlSeat = globals.bind(&qh, 1..=7, ()).map_err(|e| format!("wl_seat: {e}"))?;
    let manager: WlDataDeviceManager = globals
        .bind(&qh, 3..=3, ())
        .map_err(|e| format!("wl_data_device_manager: {e}"))?;
    let compositor: WlCompositor = globals
        .bind(&qh, 1..=4, ())
        .map_err(|e| format!("wl_compositor: {e}"))?;
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).map_err(|e| format!("wl_shm: {e}"))?;
    seat.get_pointer(&qh, ());
    let device = manager.get_data_device(&seat, &qh, ());
    connection.flush().map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("wayland-dnd".into())
        .spawn(move || {
            let mut state = State::default();
            while let Ok(_n) = queue.blocking_dispatch(&mut state) {}
            tracing::debug!("[SystemDnd: Wayland] The event queue ended");
        })
        .map_err(|e| e.to_string())?;
    Ok(Shared {
        connection,
        queue: qh,
        manager,
        device,
        compositor,
        shm,
        origin,
    })
}

/// Draws the drag icon (the ghost card) on a worker thread at the start of a media drag, ready when the drag leaves the window.
pub fn prepare_icon(title: String, count: usize, thumbnail: Option<PathBuf>) {
    if let Ok(mut icon) = PREPARED_ICON.lock() {
        *icon = None;
    }
    let spawned = std::thread::Builder::new()
        .name("wayland-dnd-icon".into())
        .spawn(move || {
            let spec = super::ghost_image::GhostSpec {
                title: &title,
                count,
                thumbnail: thumbnail.as_deref(),
            };
            let pixels = super::ghost_image::render(&spec, false);
            if let Ok(mut icon) = PREPARED_ICON.lock() {
                *icon = pixels;
            }
        });
    if let Err(error) = spawned {
        tracing::debug!(%error, "[SystemDnd: Wayland] No drag icon");
    }
}

/// Hands a media drag that left the main window to the compositor, with the icon [`prepare_icon`] drew.
pub fn hand_over(paths: &[PathBuf]) -> bool {
    let icon = PREPARED_ICON.lock().ok().and_then(|mut i| i.take());
    start(paths, icon.as_ref())
}

/// Hands the drag of `paths` to the compositor (the left button must still be down). `icon` is the drag ghost. Returns whether
/// the compositor took the drag; then `RustView`'s own drag is over and the drop belongs to the program under the pointer.
pub fn start(paths: &[PathBuf], icon: Option<&GhostPixels>) -> bool {
    let Some(Some(shared)) = SHARED.get() else { return false };
    let serial = PRESS_SERIAL.load(Ordering::Acquire);
    if serial == 0 || paths.is_empty() {
        return false;
    }
    let payload = Payload {
        uri_list: super::SystemDndHandler::format_uri_list(paths).into_bytes(),
        text: format!("{}\n", super::SystemDndHandler::format_plain_paths(paths)).into_bytes(),
        files: paths.len(),
    };
    let source = shared.manager.create_data_source(&shared.queue, payload);
    for mime in [URI_LIST, PLAIN_UTF8, PLAIN] {
        source.offer(mime.to_owned());
    }
    source.set_actions(DndAction::Copy);
    let icon_surface = icon.and_then(|pixels| icon_surface(shared, pixels));
    shared
        .device
        .start_drag(Some(&source), &shared.origin, icon_surface.as_ref(), serial);
    if let Some(surface) = &icon_surface {
        surface.commit();
    }
    if let Ok(mut last) = LAST_ICON.lock()
        && let Some(old) = std::mem::replace(&mut *last, icon_surface.clone())
    {
        old.destroy();
    }
    if let Err(error) = shared.connection.flush() {
        tracing::warn!(%error, "[SystemDnd: Wayland] The drag could not be sent to the compositor");
        return false;
    }
    tracing::info!(
        files = paths.len(),
        icon = icon_surface.is_some(),
        "[SystemDnd: Wayland] Drag handed to the compositor"
    );
    true
}

/// A surface showing the drag ghost (shared memory, ARGB8888 = the ghost's premultiplied BGRA bytes).
fn icon_surface(shared: &Shared, pixels: &GhostPixels) -> Option<WlSurface> {
    let width = i32::from(pixels.width);
    let height = i32::from(pixels.height);
    let stride = width * 4;
    let size = usize::try_from(stride * height).ok()?;
    if size == 0 || pixels.bgra.len() < size {
        return None;
    }
    let fd: OwnedFd = rustix::fs::memfd_create("rustview-drag-icon", rustix::fs::MemfdFlags::CLOEXEC).ok()?;
    let mut file = std::fs::File::from(fd);
    file.write_all(&pixels.bgra[..size]).ok()?;
    let pool = shared.shm.create_pool(file.as_fd(), stride * height, &shared.queue, ());
    let buffer = pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, &shared.queue, ());
    pool.destroy();
    let surface = shared.compositor.create_surface(&shared.queue, ());
    surface.attach(Some(&buffer), 0, 0);
    surface.damage(0, 0, width, height);
    Some(surface)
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

impl Dispatch<WlPointer, ()> for State {
    fn event(_: &mut Self, _: &WlPointer, event: wl_pointer::Event, (): &(), _: &Connection, _: &QueueHandle<Self>) {
        // BTN_LEFT of linux/input-event-codes.h.
        const BTN_LEFT: u32 = 0x110;
        if let wl_pointer::Event::Button {
            serial,
            button: BTN_LEFT,
            state: WEnum::Value(wl_pointer::ButtonState::Pressed),
            ..
        } = event
        {
            PRESS_SERIAL.store(serial, Ordering::Release);
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            // An offer that reaches RustView (a drag over its windows, the clipboard): not taken.
            wl_data_device::Event::Enter { serial, id, .. } => {
                if let Some(offer) = &id {
                    offer.accept(serial, None);
                    offer.set_actions(DndAction::empty(), DndAction::empty());
                }
                if let Some(old) = std::mem::replace(&mut state.offer, id) {
                    old.destroy();
                }
            }
            wl_data_device::Event::Leave | wl_data_device::Event::Drop => {
                if let Some(old) = state.offer.take() {
                    old.destroy();
                }
            }
            wl_data_device::Event::Selection { id: Some(offer) } => offer.destroy(),
            _ => {}
        }
    }

    event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

impl Dispatch<WlDataSource, Payload> for State {
    fn event(
        _: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        payload: &Payload,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                let bytes = if mime_type == URI_LIST {
                    &payload.uri_list
                } else {
                    &payload.text
                };
                let mut file = std::fs::File::from(fd);
                if let Err(error) = file.write_all(bytes) {
                    tracing::warn!(%error, "[SystemDnd: Wayland] The files could not be handed to the target");
                }
                tracing::debug!(mime = %mime_type, bytes = bytes.len(), "[SystemDnd: Wayland] The target took the data");
            }
            wl_data_source::Event::DndFinished => {
                tracing::info!(files = payload.files, "[SystemDnd: Wayland] The drop was taken");
                source.destroy();
            }
            wl_data_source::Event::Cancelled => {
                tracing::info!("[SystemDnd: Wayland] The drag ended without a drop");
                source.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, ()> for State {
    fn event(
        _: &mut Self,
        buffer: &WlBuffer,
        event: wayland_client::protocol::wl_buffer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wayland_client::protocol::wl_buffer::Event::Release) {
            buffer.destroy();
        }
    }
}

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore WlDataDeviceManager);
delegate_noop!(State: ignore WlDataOffer);
delegate_noop!(State: ignore WlCompositor);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlShmPool);
delegate_noop!(State: ignore WlSurface);
