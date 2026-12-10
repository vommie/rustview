//! The place of a picture as far as saving it matters (`rustview_core::library::file_place`): a read-only folder sends Save
//! to Save As with the reason, a save into a temporary folder says that the folder may be emptied. Asked only on a save (an
//! explicit user action).

use crate::ui::MainWindow;
use crate::ui::status_bar::StatusBarBridge;
use rustview_core::library::file_place::FilePlace;
use std::path::Path;

/// Why the picture at `path` cannot be saved over (its folder is read-only), `None` when it can.
pub(super) fn in_place_refusal(path: &Path) -> Option<String> {
    FilePlace::of(path).save_refusal().map(str::to_owned)
}

/// Reports a finished save of `written`: a success, or a warning when it went into a temporary folder.
pub(super) fn report(window: &MainWindow, message: String, written: &Path) {
    match FilePlace::of(written).temporary_hint() {
        Some(hint) => {
            tracing::info!("[ImageEdit: Save] The picture was saved into a temporary folder");
            StatusBarBridge::warn(window, format!("{message} Note: {hint}."));
        }
        None => StatusBarBridge::success(window, message),
    }
}
