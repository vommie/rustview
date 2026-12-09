//! Renaming a loose medium (a file shown without the library, `rustview_core::library::loose`) in the rename dialog: a plain
//! rename inside its folder. The library is not touched; a file of the new name is never replaced (the dialog offers a free
//! name instead).

use super::{FileDialogContext, MultiviewHandle};
use crate::ui::media::inspector::BridgeInspector;
use crate::ui::status_bar::StatusBarBridge;
use crate::ui::tabs::BridgeViewerTabs;
use crate::ui::{FileRenameDialog, MainWindow};
use rustview_core::library::file_operations::{FileOperations, rename_plain_file};
use rustview_core::library::loose;
use rustview_core::library::models::MediaId;
use rustview_core::settings::LogObscurer;
use std::path::Path;

/// While the user types: marks a name that another file of the folder has, with a free one as suggestion.
pub(super) fn live_check(dialog: &FileRenameDialog, folder: &Path, name: &str) {
    let taken = folder.join(name).exists();
    dialog.set_has_conflict(taken);
    dialog.set_error_message("".into());
    if taken {
        dialog.set_suggested_name(FileOperations::generate_unique_filename(folder, name).into());
        dialog.set_conflict_message(format!("'{name}' already exists in this folder.").into());
    } else {
        dialog.set_suggested_name("".into());
        dialog.set_conflict_message("".into());
    }
}

/// OK in the dialog: renames the file and lets every tab and tile follow. `Err` keeps the dialog open with the message.
pub(super) fn execute(
    media_id: MediaId,
    new_name: &str,
    ctx: &FileDialogContext,
    window: &MainWindow,
    fullscreen: &MultiviewHandle,
) -> Result<(), String> {
    let path = loose::path(media_id).ok_or_else(|| "The file is not open any more".to_owned())?;
    let renamed = rename_plain_file(&path, new_name).map_err(|e| match e {
        rustview_core::library::error::LibraryError::FileOperationAlreadyExists(name) => {
            format!("'{name}' already exists in this folder. Choose another name or use the suggested one.")
        }
        other => other.to_string(),
    })?;
    loose::renamed(media_id, &renamed);
    tracing::info!(
        media = %LogObscurer::path(&renamed),
        media_id,
        "[FileRenameController: Loose] A file outside the library was renamed"
    );
    let name = renamed
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    ctx.tab_manager.notify_media_renamed(media_id, &name);
    if let Some(record) = loose::record(media_id) {
        ctx.tab_manager.notify_media_refreshed(media_id, &record);
    }
    fullscreen.sync_tab(&ctx.tab_manager);
    StatusBarBridge::success(window, format!("Renamed file to '{name}'"));
    BridgeViewerTabs::sync_ui(window, &ctx.tab_manager, &ctx.library, &ctx.settings, &ctx.state);
    BridgeInspector::update(window, &ctx.state);
    Ok(())
}
