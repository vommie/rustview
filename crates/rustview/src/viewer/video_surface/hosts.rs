//! The Slint windows that show videos (the main window, every Multiview fullscreen window), on the UI thread.
//!
//! Each window registers a model of images (`video-frames` in Slint; a video tile shows the row its surface got) and forwards
//! its rendering notifier here. At `RenderingSetup` the share group of the window's GL context is captured and every surface
//! attached to the window gets its render context there; at `BeforeRendering` the newest frame of each surface becomes the image
//! of its row; at `RenderingTeardown` the surfaces lose their render context (a window that is hidden for good).

use super::exchange::{Binding, Channel, Fence};
use super::gl_api::{NativeApi, describe, glow_context};
use super::share_group::ShareGroup;
use crate::viewer::mpv_engine::NativeDisplay;
use glow::HasContext as _;
use slint::{Model as _, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// A window that can show videos.
pub type HostWindowId = u64;

/// The main window (tab view and tab grid).
pub const MAIN_WINDOW: HostWindowId = 1;
/// The Multiview fullscreen window (one window, shown again for every fullscreen).
pub const FULLSCREEN_WINDOW: HostWindowId = 2;

/// What the window's GL context turned out to be (Settings > Debug).
#[derive(Debug, Clone, Default)]
pub struct HostGlFacts {
    pub api: Option<NativeApi>,
    pub description: String,
    pub error: Option<String>,
}

struct Attached {
    surface: u64,
    channel: Arc<Channel>,
    row: usize,
    /// The texture slot whose texture the row shows.
    shown: Option<usize>,
    /// The binding the surface got from this window.
    epoch: u64,
    /// How often its render context was made again because the window did not share its objects.
    reshared: u8,
}

struct HostWindow {
    frames: Rc<VecModel<slint::Image>>,
    redraw: Arc<dyn Fn() + Send + Sync>,
    display: Box<dyn Fn() -> NativeDisplay>,
    group: Option<ShareGroup>,
    gl: Option<glow::Context>,
    /// `group` was seen current while the window rendered (Slint's context; checked once per capture).
    verified: bool,
    attached: Vec<Attached>,
    facts: HostGlFacts,
    /// Counted for the log when the window's GL context goes: how often a video asked for a redraw, how often the window
    /// painted, and how many video frames it showed (a video that asks but is not painted shows here).
    redraws: Arc<std::sync::atomic::AtomicU64>,
    paints: u64,
    frames_shown: u64,
}

/// How often a surface's render context is made again for a window that does not share its objects, before the frames are shown
/// as they are.
const MAX_RESHARES: u8 = 3;

thread_local! {
    static HOSTS: RefCell<HashMap<HostWindowId, HostWindow>> = RefCell::new(HashMap::new());
}

/// Registers a window that shows videos. `frames` is the model behind its `video-frames` property, `redraw` asks it for a new
/// frame from any thread, `display` names its native display once it exists.
pub fn register_window(
    id: HostWindowId,
    frames: Rc<VecModel<slint::Image>>,
    redraw: Arc<dyn Fn() + Send + Sync>,
    display: Box<dyn Fn() -> NativeDisplay>,
) {
    let redraws = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let counted = Arc::clone(&redraws);
    let redraw: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        redraw();
    });
    HOSTS.with_borrow_mut(|hosts| {
        hosts.insert(
            id,
            HostWindow {
                frames,
                redraw,
                display,
                group: None,
                gl: None,
                verified: false,
                attached: Vec::new(),
                facts: HostGlFacts::default(),
                redraws,
                paints: 0,
                frames_shown: 0,
            },
        );
    });
    tracing::debug!(window = id, "[VideoSurface: Host] Window registered");
}

/// Forgets a window; its surfaces lose their render context.
pub fn unregister_window(id: HostWindowId) {
    let removed = HOSTS.with_borrow_mut(|hosts| hosts.remove(&id));
    if let Some(window) = removed {
        for attached in &window.attached {
            rebind(&attached.channel, None);
        }
        tracing::debug!(
            window = id,
            surfaces = window.attached.len(),
            "[VideoSurface: Host] Window unregistered"
        );
    }
}

/// What the GL context of a window is (`None` until it rendered once).
pub fn gl_facts(id: HostWindowId) -> Option<HostGlFacts> {
    HOSTS.with_borrow(|hosts| hosts.get(&id).map(|w| w.facts.clone()))
}

/// The share group of a window, once it rendered (the self-test renders into it).
pub fn share_group(id: HostWindowId) -> Option<(ShareGroup, NativeDisplay)> {
    HOSTS.with_borrow(|hosts| hosts.get(&id).and_then(|w| w.group.map(|g| (g, display_for(w, g)))))
}

/// The window's rendering notifier, forwarded.
pub fn on_rendering(id: HostWindowId, state: &slint::RenderingState, api: &slint::GraphicsAPI<'_>) {
    match state {
        slint::RenderingState::RenderingSetup => setup(id, api),
        slint::RenderingState::BeforeRendering => take_frames(id),
        slint::RenderingState::RenderingTeardown => teardown(id),
        _ => {}
    }
}

fn display_for(window: &HostWindow, group: ShareGroup) -> NativeDisplay {
    match group.x11_display() {
        Some(display) => NativeDisplay::X11(display.cast()),
        None => (window.display)(),
    }
}

fn binding_of(window: &HostWindow) -> Option<Binding> {
    let group = window.group?;
    Some(Binding {
        group,
        display: display_for(window, group),
        redraw: Arc::clone(&window.redraw),
    })
}

/// Gives the surface a new binding (another window, or none); the render thread follows on its next wake-up.
fn rebind(channel: &Channel, binding: Option<Binding>) -> u64 {
    let mut state = channel.lock();
    state.binding = binding;
    state.epoch += 1;
    state.ready_epoch = 0;
    let epoch = state.epoch;
    channel.notify_locked(state);
    epoch
}

fn setup(id: HostWindowId, api: &slint::GraphicsAPI<'_>) {
    let captured = match api {
        slint::GraphicsAPI::NativeOpenGL { .. } => NativeApi::current()
            .ok_or_else(|| "no current GLX or EGL context".to_owned())
            .and_then(|native| {
                let gl = glow_context(native);
                ShareGroup::capture(native, &gl).map(|group| (native, gl, group))
            }),
        _ => Err("the renderer does not use OpenGL".to_owned()),
    };
    HOSTS.with_borrow_mut(|hosts| {
        let Some(window) = hosts.get_mut(&id) else {
            return;
        };
        match captured {
            Ok((native, gl, group)) => {
                let version = group.version();
                window.facts = HostGlFacts {
                    api: Some(native),
                    description: describe(&gl),
                    error: None,
                };
                tracing::info!(
                    window = id,
                    api = native.name(),
                    gl = %window.facts.description,
                    es = version.es,
                    core = version.core,
                    context = format_args!("{:#x}", group.handle()),
                    "[VideoSurface: Host] GL context of the window captured; videos render in its share group"
                );
                if id == MAIN_WINDOW {
                    crate::system::diagnostics::graphics::record_video_path(&format!(
                        "mpv's render API, {}",
                        native.name()
                    ));
                }
                window.group = Some(group);
                window.gl = Some(gl);
                window.verified = false;
                let binding = binding_of(window);
                for attached in &mut window.attached {
                    attached.shown = None;
                    attached.epoch = rebind(&attached.channel, binding.clone());
                }
            }
            Err(e) => {
                tracing::error!(window = id, error = %e, "[VideoSurface: Host] Videos cannot be drawn in this window");
                window.facts = HostGlFacts {
                    api: None,
                    description: String::new(),
                    error: Some(e),
                };
            }
        }
    });
}

fn teardown(id: HostWindowId) {
    HOSTS.with_borrow_mut(|hosts| {
        let Some(window) = hosts.get_mut(&id) else {
            return;
        };
        for attached in &mut window.attached {
            window.frames.set_row_data(attached.row, slint::Image::default());
            attached.shown = None;
            attached.epoch = rebind(&attached.channel, None);
        }
        window.group = None;
        window.gl = None;
        tracing::debug!(
            window = id,
            redraws = window.redraws.load(std::sync::atomic::Ordering::Relaxed),
            paints = window.paints,
            frames_shown = window.frames_shown,
            "[VideoSurface: Host] GL context of the window gone"
        );
    });
}

/// Shows the newest frame of every surface of the window (Slint's context is current).
fn take_frames(id: HostWindowId) {
    HOSTS.with_borrow_mut(|hosts| {
        let Some(window) = hosts.get_mut(&id) else {
            return;
        };
        window.paints += 1;
        if !window.verified {
            verify_group(id, window);
        }
        let Some(gl) = window.gl.as_ref() else {
            return;
        };
        let mut unshared = Vec::new();
        for (index, attached) in window.attached.iter_mut().enumerate() {
            let mut state = attached.channel.lock();
            if state.hold || state.ready.as_ref().is_none_or(|f| f.epoch != attached.epoch) {
                continue;
            }
            let Some(frame) = state.ready.take() else {
                continue;
            };
            // SAFETY: Slint's context is current; the fence is only looked up here, never waited on when it is not ours.
            if attached.shown.is_none() && attached.reshared < MAX_RESHARES && !unsafe { gl.is_sync(frame.fence.0) } {
                // The render context does not share its objects with this window (seen on VirGL, now and then, with a
                // window made a moment before): the texture would be drawn as nothing. The frame goes back to its render
                // context, which is made again below.
                state.ready = Some(frame);
                drop(state);
                attached.reshared += 1;
                unshared.push(index);
                continue;
            }
            if state.still.take().is_some() {
                tracing::debug!(
                    window = id,
                    surface = attached.surface,
                    "[VideoSurface: Still] First frame in the new window replaces the still"
                );
            }
            // SAFETY: Slint's context is current; the fence belongs to its share group and is waited on and deleted once.
            unsafe {
                gl.wait_sync(frame.fence.0, 0, glow::TIMEOUT_IGNORED);
                gl.delete_sync(frame.fence.0);
            }
            if attached.shown.is_none() {
                tracing::debug!(
                    window = id,
                    surface = attached.surface,
                    remade = attached.reshared,
                    "[VideoSurface: Show] First frame shown in the window"
                );
            }
            if let Some(old) = attached.shown.replace(frame.slot) {
                // Everything that read the old texture was submitted before this fence; the render thread waits for it before
                // it renders into that texture again.
                // SAFETY: Slint's context is current.
                let release = unsafe {
                    let fence = gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0).ok();
                    gl.flush();
                    fence
                };
                state.released.push((old, release.map(Fence)));
                attached.channel.notify_locked(state);
            } else {
                drop(state);
            }
            // SAFETY: the texture belongs to the window's share group and stays alive until this row stops showing it: the render
            // thread reuses or deletes it only after the UI gave its slot back or the binding changed (which clears the row).
            let image = unsafe {
                slint::BorrowedOpenGLTextureBuilder::new_gl_2d_rgba_texture(frame.texture.0, frame.size.into())
            }
            .origin(slint::BorrowedOpenGLTextureOrigin::TopLeft)
            .build();
            window.frames.set_row_data(attached.row, image);
            window.frames_shown += 1;
        }
        for &index in &unshared {
            let attached = &window.attached[index];
            tracing::warn!(
                window = id,
                surface = attached.surface,
                attempt = attached.reshared,
                "[VideoSurface: Show] The window does not share the video's texture; its render context is made again"
            );
        }
        remake(window, &unshared);
    });
}

/// Gives the surfaces at `indexes` a new render context in the window's (current) share group; mpv's video track is selected
/// again once it exists.
fn remake(window: &mut HostWindow, indexes: &[usize]) {
    if indexes.is_empty() {
        return;
    }
    let binding = binding_of(window);
    for &index in indexes {
        let attached = &mut window.attached[index];
        attached.shown = None;
        let restore = attached.channel.lock().track_restore.clone();
        if let Some(action) = restore.and_then(|restore| restore()) {
            attached.channel.lock().on_ready.push(action);
        }
        attached.epoch = rebind(&attached.channel, binding.clone());
    }
}

/// Checks, while Slint renders the window (its context is current), that the share group captured at `RenderingSetup` is that
/// context's. A window's setup may be reported while another window's context is current; its videos would then render into
/// textures this window cannot see. Captured again from the right context then.
fn verify_group(id: HostWindowId, window: &mut HostWindow) {
    let (Some(group), Some(gl)) = (window.group, window.gl.as_ref()) else {
        return;
    };
    window.verified = true;
    if group.is_current() {
        return;
    }
    let captured = NativeApi::current()
        .ok_or_else(|| "no current GLX or EGL context".to_owned())
        .and_then(|native| ShareGroup::capture(native, gl));
    match captured {
        Ok(current) => {
            tracing::warn!(
                window = id,
                captured = format_args!("{:#x}", group.handle()),
                current = format_args!("{:#x}", current.handle()),
                "[VideoSurface: Host] The window renders with another GL context than the one captured at setup; captured again"
            );
            window.group = Some(current);
            let all: Vec<usize> = (0..window.attached.len()).collect();
            remake(window, &all);
        }
        Err(e) => tracing::error!(
            window = id,
            error = %e,
            "[VideoSurface: Host] The window's GL context could not be captured again"
        ),
    }
}

/// Attaches a surface to a window: returns the row of `video-frames` that shows it (the still of a video that comes from another
/// window until its first frame here). The surface gets the window's binding now or, when the window has not rendered yet, at its
/// `RenderingSetup`.
pub(super) fn attach(id: HostWindowId, surface: u64, channel: &Arc<Channel>) -> Option<usize> {
    HOSTS.with_borrow_mut(|hosts| {
        let Some(window) = hosts.get_mut(&id) else {
            tracing::warn!(window = id, surface, "[VideoSurface: Host] Attach to an unknown window");
            rebind(channel, None);
            return None;
        };
        let used: Vec<usize> = window.attached.iter().map(|a| a.row).collect();
        let row = (0..window.frames.row_count())
            .find(|r| !used.contains(r))
            .unwrap_or_else(|| {
                window.frames.push(slint::Image::default());
                window.frames.row_count() - 1
            });
        let still = channel.lock().still.clone();
        let shows_still = still.is_some();
        window
            .frames
            .set_row_data(row, still.map(slint::Image::from_rgba8).unwrap_or_default());
        let epoch = rebind(channel, binding_of(window));
        window.attached.push(Attached {
            surface,
            channel: Arc::clone(channel),
            row,
            shown: None,
            epoch,
            reshared: 0,
        });
        tracing::debug!(
            window = id,
            surface,
            row,
            shows_still,
            "[VideoSurface: Host] Surface attached"
        );
        Some(row)
    })
}

/// The row of a surface shows nothing until its next frame is taken (the surface keeps its render context and textures).
pub(super) fn blank(id: HostWindowId, surface: u64) {
    HOSTS.with_borrow_mut(|hosts| {
        let Some(window) = hosts.get_mut(&id) else { return };
        if let Some(attached) = window.attached.iter().find(|a| a.surface == surface) {
            window.frames.set_row_data(attached.row, slint::Image::default());
        }
    });
}

/// Detaches a surface from a window: its row shows nothing from now on and the surface loses its render context. Returns the
/// epoch of that change (`None` when the surface was not attached there).
pub(super) fn detach(id: HostWindowId, surface: u64) -> Option<u64> {
    HOSTS.with_borrow_mut(|hosts| {
        let window = hosts.get_mut(&id)?;
        let index = window.attached.iter().position(|a| a.surface == surface)?;
        let attached = window.attached.swap_remove(index);
        window.frames.set_row_data(attached.row, slint::Image::default());
        let epoch = rebind(&attached.channel, None);
        tracing::debug!(window = id, surface, "[VideoSurface: Host] Surface detached");
        Some(epoch)
    })
}
