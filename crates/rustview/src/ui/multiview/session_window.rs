//! The Multiview fullscreen window: made once and reused on X11; on native Wayland made anew for every open, so that it starts
//! fullscreen on the chosen output from its first frame (see [`renew_window`]). Also finds the monitor an open goes to.

use super::session::{Session, close_by_user, run, with_session};
use crate::system::{MainUi, MonitorInfo, SystemDisplayService};
use crate::ui::MainWindow;
use crate::ui::MultiviewFullscreenWindow;
use crate::viewer::multiview::command::{MultiviewCommand, ZoomKey};
use crate::viewer::multiview::route::{HostMode, UiAction};
use crate::viewer::video_surface::FULLSCREEN_WINDOW;
use rustview_core::settings::SettingsManager;
use rustview_core::util::cast::SaturatingAs;
use slint::{CloseRequestResponse, ComponentHandle};
use std::cell::{Cell, RefCell};

thread_local! {
    static WINDOW: RefCell<Option<MultiviewFullscreenWindow>> = const { RefCell::new(None) };
    /// Counts the windows made: on native Wayland every open makes its own (see [`renew_window`]).
    static WINDOW_SERIAL: Cell<u64> = const { Cell::new(0) };
}

/// Runs `f` with the fullscreen window while it exists (UI thread).
pub(super) fn with_window<R>(f: impl FnOnce(&MultiviewFullscreenWindow) -> R) -> Option<R> {
    WINDOW.with(|slot| slot.borrow().as_ref().map(f))
}

fn create_window() -> Result<MultiviewFullscreenWindow, slint::PlatformError> {
    let win = MultiviewFullscreenWindow::new()?;
    let serial = WINDOW_SERIAL.with(|s| {
        s.set(s.get() + 1);
        s.get()
    });
    win.set_dims_alone(super::fullscreen_mode::is_wayland());
    crate::ui::tooltip::install(&win);
    crate::ui::dialog_parent::register_parent(&win, crate::ui::dialog_parent::Role::Fullscreen);
    super::video_host::register(&win, FULLSCREEN_WINDOW, MultiviewFullscreenWindow::set_video_frames);
    super::video_host::install_notifier_while(&win, FULLSCREEN_WINDOW, move || WINDOW_SERIAL.with(Cell::get) == serial);
    super::session_video_bar::bind(&win);
    super::action_bar::bind(
        HostMode::Fullscreen,
        &win,
        |model| win.set_action_bars(model),
        |event| run(|s| s.on_bar_event(event)),
    );
    super::pointer_events::install(win.window(), |pointer| with_session(|s| s.on_pointer(pointer)));
    win.on_request_close(|| {
        close_by_user();
    });
    win.on_modal_dismiss_requested(|| {
        if !crate::ui::dialog_parent::raise_open() {
            tracing::warn!("[Multiview: ModalLock] A dialog is open, but it cannot be brought to the front");
        }
    });
    win.on_request_rename(|| run(|s| s.command(MultiviewCommand::Rename)));
    win.on_request_delete(|| run(|s| s.command(MultiviewCommand::Delete)));
    win.on_tile_clicked(|index, is_ctrl| run(|s| s.on_tile_click(index, is_ctrl)));
    win.on_background_clicked(|is_ctrl| run(|s| s.on_click(is_ctrl)));
    win.on_middle_clicked(|| {
        close_by_user();
    });
    win.on_navigate(|forward| run(|_| UiAction::Navigate { forward }));
    win.on_wheel(|delta| {
        run(|_| match delta {
            d if d < 0.0 => UiAction::Navigate { forward: true },
            d if d > 0.0 => UiAction::Navigate { forward: false },
            _ => UiAction::None,
        });
    });
    win.on_tile_zoom_wheel(|index, delta, x, y| {
        with_session(|s| s.zoom_wheel(index.max(0).saturating_as::<usize>(), delta, x, y));
    });
    win.on_tile_video_wheel(|index, delta, ctrl| {
        with_session(|s| s.video_wheel(index.max(0).saturating_as::<usize>(), delta, ctrl));
    });
    win.on_tile_right_clicked(|index| with_session(|s| s.video_right_click(index.max(0).saturating_as::<usize>())));
    win.on_tile_pan(|index, dx, dy| with_session(|s| s.zoom_pan(index.max(0).saturating_as::<usize>(), dx, dy)));
    win.on_minimap_pointer(|index, x, y, phase| {
        with_session(|s| s.zoom_minimap(index.max(0).saturating_as::<usize>(), x, y, phase));
    });
    win.on_minimap_slider(|index, code| {
        with_session(|s| s.zoom_minimap_slider(index.max(0).saturating_as::<usize>(), code));
    });
    win.on_zoom_key(|key| {
        if let Some(zoom) = ZoomKey::from_code(key) {
            run(|s| s.command(MultiviewCommand::Zoom(zoom)));
        }
    });
    win.on_crop_pointer(|index, phase, x, y, shift| {
        with_session(|s| s.crop_pointer(index.max(0).saturating_as::<usize>(), phase, x, y, shift));
    });
    win.on_crop_ratio(|index, landscape| {
        with_session(|s| s.crop_ratio(index.max(0).saturating_as::<usize>(), landscape));
    });
    win.on_edit_key(|code| {
        let mut used = false;
        run(|s| {
            let (handled, action) = s.edit_key(code);
            used = handled;
            action
        });
        used
    });
    super::session_keys::install(&win);
    win.on_gutter_drag_started(|index| with_session(|s| s.drag_started(index.max(0).saturating_as::<usize>())));
    win.on_gutter_dragged(|_, distance| with_session(|s| s.dragged(distance)));
    win.on_gutter_drag_finished(|_| with_session(Session::drag_finished));
    win.on_gutter_reset(|| with_session(Session::reset_split));
    win.on_gutter_swap(|index| with_session(|s| s.swap(index.max(0).saturating_as::<usize>())));
    win.on_size_changed(|| with_session(Session::on_size_changed));
    win.window().on_close_requested(|| {
        if close_by_user() {
            CloseRequestResponse::HideWindow
        } else {
            CloseRequestResponse::KeepWindowShown
        }
    });
    Ok(win)
}

/// The tooltip settings changed: an open fullscreen window follows them (its bars show tooltips). UI thread only.
pub(super) fn refresh_tooltips(appearance: &rustview_core::settings::schema::AppearanceSettings) {
    if let Some(win) = existing_window() {
        super::session_video_bar::apply_settings(&win, appearance);
    }
}

/// The window, if it was made already (it is never made for this).
pub(super) fn existing_window() -> Option<MultiviewFullscreenWindow> {
    WINDOW.with(|cell| cell.borrow().as_ref().and_then(|win| win.as_weak().upgrade()))
}

/// The persistent window (created on first use); Slint component handles are not `Clone`, so callers upgrade the weak handle.
pub(super) fn window_weak() -> Option<slint::Weak<MultiviewFullscreenWindow>> {
    WINDOW.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            match create_window() {
                Ok(win) => *slot = Some(win),
                Err(e) => tracing::error!(error = %e, "[Multiview: Window] Failed to create the Slint window"),
            }
        }
        slot.as_ref().map(ComponentHandle::as_weak)
    })
}

/// Where the main window is, for "the main window's monitor": its geometry on X11; on native Wayland, where a window cannot tell
/// its position (Slint reports 0,0), the output `KWin` shows it on, else the output winit saw it enter.
fn main_ui(main_window: &slint::Weak<MainWindow>) -> MainUi {
    let Some(w) = main_window.upgrade() else {
        return MainUi::Unknown;
    };
    if super::fullscreen_mode::is_wayland() {
        return crate::system::kwin::main_output()
            .or_else(|| super::fullscreen_mode::current_output(w.window()))
            .map_or(MainUi::Unknown, MainUi::Output);
    }
    let pos = w.window().position();
    let size = w.window().size();
    MainUi::Geometry(pos.x, pos.y, size.width, size.height)
}

pub(super) fn resolve_monitor(settings: &SettingsManager, main_window: &slint::Weak<MainWindow>) -> MonitorInfo {
    let main_ui = main_ui(main_window);
    tracing::debug!(?main_ui, "[Multiview: Open] Main window location");
    SystemDisplayService::resolve_target_monitor(&settings.get().fullscreen, &main_ui)
}

/// Native Wayland: replaces the window with a new one that starts fullscreen on `monitor`'s output. A Wayland window cannot be
/// moved or made fullscreen elsewhere without the user seeing it (Slint makes the winit window anew at every `show()` there, with
/// its default attributes), so the request goes into the attributes the window is made with. The old window is hidden already (the
/// last session closed it); its video host entry goes first, so its render context can never be mixed up with the new one's.
pub(super) fn renew_window(monitor: &MonitorInfo, main_window: &slint::Weak<MainWindow>) {
    let output = main_window
        .upgrade()
        .and_then(|w| super::fullscreen_mode::output_of(w.window(), monitor));
    if output.is_none() {
        tracing::warn!(
            connector = %monitor.connector,
            "[Multiview: Open] No Wayland output matches the monitor; the compositor chooses"
        );
    }
    let old = WINDOW.with(|cell| cell.borrow_mut().take());
    if old.is_some() {
        crate::viewer::video_surface::hosts::unregister_window(FULLSCREEN_WINDOW);
    }
    drop(old);
    match super::fullscreen_mode::make_fullscreen_on(output, create_window) {
        Ok(win) => WINDOW.with(|cell| *cell.borrow_mut() = Some(win)),
        Err(e) => tracing::error!(error = %e, "[Multiview: Window] Failed to create the Slint window"),
    }
}
