//! The pointer lock of the minimap drag on native Wayland. The compositor locks the pointer where it was pressed
//! (`zwp_pointer_constraints`, winit's `CursorGrabMode::Locked`), hides nothing by itself and sends no more motion to the window;
//! how far the user moves the mouse arrives as relative motion (`zwp_relative_pointer`, winit's `DeviceEvent::MouseMotion`), which
//! Slint does not forward. [`EventHook`] (installed into Slint's winit backend on Wayland) takes that motion while a lock is held
//! and nudges the host window with a pointer move at the press position, so the minimap handler runs and asks [`take_delta`].
//! The release (or the window losing the focus) ends the lock; the pointer stays where it was pressed, as on X11 after the warp
//! back.

use rustview_core::util::cast::{Az, FloatToInt};
use slint::winit_030::winit;
use slint::winit_030::{EventResult, WinitWindowAccessor};
use std::cell::RefCell;
use std::rc::Rc;
use winit::event::{DeviceEvent, ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{CursorGrabMode, WindowId};

/// Runs `f` with the host window, while it exists.
type Access = Rc<dyn Fn(&dyn Fn(&slint::Window))>;

struct Locked {
    window_id: WindowId,
    access: Access,
    /// Relative motion not handed out yet (device pixels; fractions are kept for the next call).
    pending: (f64, f64),
    nudge_queued: bool,
}

#[derive(Default)]
struct State {
    locked: Option<Locked>,
    /// The pointer's last position over a window (logical pixels): where the press of a drag happened.
    cursor: Option<(WindowId, slint::LogicalPosition)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Whether `RustView` runs as a native Wayland client (the X server's warp does not reach its windows there).
pub fn native() -> bool {
    crate::system::window_system::current().window_system() == Some(crate::system::window_system::WindowSystem::Wayland)
}

/// Locks the pointer to `window` for a minimap drag. `false` when the compositor refuses (then the drag stays absolute).
pub fn begin<C: slint::ComponentHandle + 'static>(window: &slint::Weak<C>) -> bool {
    if is_active() {
        return true;
    }
    let Some(component) = window.upgrade() else {
        return false;
    };
    let grabbed = component
        .window()
        .with_winit_window(|w| match w.set_cursor_grab(CursorGrabMode::Locked) {
            Ok(()) => {
                w.set_cursor_visible(false);
                Some(w.id())
            }
            Err(e) => {
                tracing::debug!(error = %e, "[Zoom: Minimap] The compositor did not lock the pointer");
                None
            }
        });
    let Some(Some(window_id)) = grabbed else { return false };
    let weak = window.clone();
    let access: Access = Rc::new(move |f| {
        if let Some(c) = weak.upgrade() {
            f(c.window());
        }
    });
    STATE.with(|s| {
        s.borrow_mut().locked = Some(Locked {
            window_id,
            access,
            pending: (0.0, 0.0),
            nudge_queued: false,
        });
    });
    tracing::debug!("[Zoom: Minimap] Pointer locked for the drag (Wayland)");
    true
}

pub fn is_active() -> bool {
    STATE.with(|s| s.borrow().locked.is_some())
}

/// The whole pixels moved since the last call; the fractions wait for the next one. `None` when it did not move a pixel.
pub fn take_delta() -> Option<(i32, i32)> {
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        let lock = state.locked.as_mut()?;
        let whole = (lock.pending.0.trunc(), lock.pending.1.trunc());
        if whole == (0.0, 0.0) {
            return None;
        }
        lock.pending.0 -= whole.0;
        lock.pending.1 -= whole.1;
        Some((to_i32(whole.0), to_i32(whole.1)))
    })
}

fn to_i32(v: f64) -> i32 {
    v.to_int::<i32>()
}

/// Ends the lock: the pointer is free and visible again where it was pressed.
pub fn end() {
    let lock = STATE.with(|s| s.borrow_mut().locked.take());
    if let Some(lock) = lock {
        (lock.access)(&|w| {
            w.with_winit_window(release);
        });
        tracing::debug!("[Zoom: Minimap] Pointer released (Wayland)");
    }
}

fn release(w: &winit::window::Window) {
    if let Err(e) = w.set_cursor_grab(CursorGrabMode::None) {
        tracing::debug!(error = %e, "[Zoom: Minimap] The pointer lock could not be released");
    }
    w.set_cursor_visible(true);
}

/// Hands the motion on: a pointer move at the press position makes Slint call the minimap handler, which takes the delta.
fn nudge() {
    let target = STATE.with(|s| {
        let mut state = s.borrow_mut();
        let cursor = state.cursor;
        let lock = state.locked.as_mut()?;
        lock.nudge_queued = false;
        let position = cursor.filter(|(id, _)| *id == lock.window_id)?.1;
        Some((position, Rc::clone(&lock.access)))
    });
    // The state is not borrowed while the event runs: the minimap handler takes the delta from it.
    let Some((position, access)) = target else { return };
    access(&|w| w.dispatch_event(slint::platform::WindowEvent::PointerMoved { position }));
}

/// Feeds the lock from winit's events on native Wayland (`select_backend` installs it): the relative motion while a lock is held,
/// the pointer's position, and the release or a focus loss that ends a lock whose release Slint never reported.
pub struct EventHook;

impl slint::winit_030::CustomApplicationHandler for EventHook {
    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        window_id: WindowId,
        winit_window: Option<&winit::window::Window>,
        _slint_window: Option<&slint::Window>,
        event: &WindowEvent,
    ) -> EventResult {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(w) = winit_window {
                    let logical = position.to_logical::<f64>(w.scale_factor());
                    let at = slint::LogicalPosition::new(logical.x.az::<f32>(), logical.y.az::<f32>());
                    STATE.with(|s| s.borrow_mut().cursor = Some((window_id, at)));
                }
            }
            WindowEvent::Focused(false)
            | WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                let held = STATE.with(|s| s.borrow().locked.as_ref().is_some_and(|l| l.window_id == window_id));
                if held && let Some(w) = winit_window {
                    // Slint's release still runs the minimap handler (phase 2), whose `end` then finds nothing to do.
                    release(w);
                    STATE.with(|s| s.borrow_mut().locked = None);
                    tracing::debug!("[Zoom: Minimap] Pointer released (Wayland)");
                }
            }
            _ => {}
        }
        EventResult::Propagate
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) -> EventResult {
        let DeviceEvent::MouseMotion { delta } = event else {
            return EventResult::Propagate;
        };
        let queue = STATE.with(|s| {
            let mut state = s.borrow_mut();
            let Some(lock) = state.locked.as_mut() else {
                return false;
            };
            tracing::trace!(
                dx = delta.0,
                dy = delta.1,
                "[Zoom: Minimap] Relative motion while locked"
            );
            lock.pending.0 += delta.0;
            lock.pending.1 += delta.1;
            !std::mem::replace(&mut lock.nudge_queued, true)
        });
        if queue {
            // After this event: Slint's own state is not in the middle of handling a winit event then.
            if let Err(e) = slint::invoke_from_event_loop(nudge) {
                tracing::debug!(error = %e, "[Zoom: Minimap] The locked motion could not be handed on");
            }
        }
        EventResult::Propagate
    }
}
