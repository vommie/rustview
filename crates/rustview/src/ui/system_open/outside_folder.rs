//! A folder outside the library handed in by the system (`docs/system_viewer.md`, section 1): Browse shows no content, only
//! a centered message with an icon that says the folder is outside the library and names the library folder (the empty-state
//! overlay of Browse, `FallbackViewEvaluator`). Selecting a folder of the library ends it.

use super::SystemOpenContext;
use crate::ui::media::BridgeMedia;
use crate::ui::state::LastActivePanel;
use crate::ui::status_bar::StatusBarBridge;
use rustview_core::settings::LogObscurer;
use std::path::Path;

pub(super) fn show(c: &SystemOpenContext, folder: &Path) {
    {
        let mut st = c.state.write();
        if let Some(flag) = st.active_folder_cancel_flag.take() {
            flag.store(true, std::sync::atomic::Ordering::Release);
        }
        st.current_folder_id = None;
        st.current_folder_path = None;
        st.outside_folder = Some(folder.to_path_buf());
        st.all_folder_media.clear();
        st.mark_list_bytes_dirty();
        st.file_selection.clear();
        st.folder_rows = crate::ui::browse_folders::BrowseFolderRows::default();
        st.is_query_active = false;
        st.last_active_panel = LastActivePanel::Media;
    }
    BridgeMedia::show_empty_list(&c.window, &c.thumbnails, &c.state);
    crate::ui::folder_tree::tree_sync::FolderTreeSync::refresh(&c.window, &c.library, &c.settings, &c.state);
    BridgeMedia::update_fallback_view(&c.window, &c.settings.get(), &c.state);
    c.window.invoke_browse_clicked();
    StatusBarBridge::update_metrics(&c.window, &c.state);
    tracing::info!(
        folder = %LogObscurer::path(folder),
        "[SystemViewer] A folder outside the library: Browse shows the message"
    );
}
