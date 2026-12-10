//! The toast of the main window (`ui/system_toast.slint`, `docs/system_viewer.md` section 3): when a file handed in by the
//! system opened in a tab behind a dialog or the settings window, the main window says so at its bottom right with a Show
//! button that brings the tab forward. It goes after `VIEWER_SYSTEM_TOAST_MS`, with its close button or Show. Only the main
//! window has one (Slint globals and elements are per window; dialogs, the settings window and the fullscreen get none).

use crate::ui::MainWindow;
use crate::viewer::types::TabId;
use rustview_core::settings::schema::VIEWER_SYSTEM_TOAST_MS;
use rustview_core::util::cast::WrappingAs;
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::time::Duration;

thread_local! {
    /// The tab the shown toast is about.
    static TAB: Cell<Option<TabId>> = const { Cell::new(None) };
    static HIDE: RefCell<Timer> = RefCell::new(Timer::default());
}

/// Wires the toast's buttons (UI thread, once).
pub fn bind(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_system_toast_show(move || {
        let Some(window) = weak.upgrade() else { return };
        let tab = TAB.with(Cell::get);
        hide(&window);
        if let Some(tab) = tab {
            tracing::info!(tab_id = tab, "[SystemViewer: Toast] Show: the tab comes forward");
            window.invoke_tab_selected(tab.wrapping_as::<i32>());
        }
    });
    let weak = window.as_weak();
    window.on_system_toast_close(move || {
        if let Some(window) = weak.upgrade() {
            hide(&window);
        }
    });
}

/// Shows `text` about the tab `tab` (a new message replaces the one on screen and starts its time again).
pub fn show(window: &MainWindow, text: &str, tab: TabId) {
    TAB.with(|t| t.set(Some(tab)));
    window.set_system_toast_text(text.into());
    window.set_system_toast_shown(true);
    let weak = window.as_weak();
    HIDE.with(|timer| {
        timer.borrow().start(
            TimerMode::SingleShot,
            Duration::from_millis(VIEWER_SYSTEM_TOAST_MS),
            move || {
                if let Some(window) = weak.upgrade() {
                    hide(&window);
                }
            },
        );
    });
    tracing::info!(tab_id = tab, "[SystemViewer: Toast] Shown");
}

fn hide(window: &MainWindow) {
    HIDE.with(|timer| timer.borrow().stop());
    TAB.with(|t| t.set(None));
    window.set_system_toast_shown(false);
}
