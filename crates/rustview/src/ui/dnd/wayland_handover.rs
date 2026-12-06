//! Native Wayland: a media drag that leaves the main window becomes a drag of the compositor (`system::dnd::wayland_source`), so
//! the files can be dropped on another program. `RustView`'s own drag ends at that moment; X11 keeps its own way (the ghost window
//! and the XDND drop at the release).

use crate::system::dnd::wayland_source;
use crate::ui::MainWindow;
use crate::ui::browse_folders::BrowseDragScroller;
use crate::ui::folder_tree::dnd_autoscroller::DndFolderTreeAutoScroller;
use crate::ui::state::UiState;
use parking_lot::RwLock;
use slint::ComponentHandle;
use std::path::PathBuf;
use std::sync::Arc;

/// Whether the pointer (window coordinates, logical pixels) is outside the main window.
fn outside(window: &MainWindow, x: f32, y: f32) -> bool {
    let size = window.window().size().to_logical(window.window().scale_factor());
    x < 0.0 || y < 0.0 || x >= size.width || y >= size.height
}

/// Hands the drag to the compositor when it left the window. Returns whether it did (`RustView`'s drag is over then).
pub fn hand_over_if_outside(
    window: &MainWindow,
    state: &Arc<RwLock<UiState>>,
    autoscroller: &DndFolderTreeAutoScroller,
    browse_scroller: &BrowseDragScroller,
    x: f32,
    y: f32,
) -> bool {
    if !wayland_source::available() || !outside(window, x, y) {
        return false;
    }
    // The drag is an explicit user action: only files that still exist are offered (as the X11 drop does at the release).
    let paths: Vec<PathBuf> = state
        .read()
        .get_selected_paths_ordered()
        .into_iter()
        .filter(|p| p.exists())
        .collect();
    if paths.is_empty() || !wayland_source::hand_over(&paths) {
        return false;
    }
    autoscroller.stop();
    browse_scroller.stop();
    window.set_is_dragging_media(false);
    window.set_drop_target_folder_id(-1);
    window.set_drop_target_row_id(0);
    // The compositor holds the pointer now, so Slint never sees this press end: end it here, or the next pointer move over the
    // window would still count as a held button.
    let weak = window.as_weak();
    let position = slint::LogicalPosition::new(x, y);
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        if let Some(w) = weak.upgrade() {
            w.window()
                .dispatch_event(slint::platform::WindowEvent::PointerReleased {
                    position,
                    button: slint::platform::PointerEventButton::Left,
                });
            w.window().dispatch_event(slint::platform::WindowEvent::PointerExited);
        }
    });
    tracing::info!(
        files = paths.len(),
        "[MediaDrag: Wayland] The drag left the window and went to the compositor"
    );
    true
}
