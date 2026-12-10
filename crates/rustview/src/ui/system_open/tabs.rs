//! Which tab shows the media handed in by the system (Settings > Viewer > Files Opened From the System) and whether it comes
//! to the front: a tab that shows the first file already (`focus_open_tab`), else the last viewer tab (`replace_last`), else
//! a new tab. While a dialog, the settings window or the Multiview fullscreen is open the tab opens behind it and the main
//! window says so (`Place`): a toast for a dialog, a hint in the fullscreen.

use super::SystemOpenContext;
use crate::ui::multiview::hint;
use crate::ui::tabs::BridgeViewerTabs;
use crate::ui::viewer_paging::{self, Source};
use crate::viewer::manager::Paged;
use crate::viewer::multiview::hint::HintKind;
use crate::viewer::multiview::route::HostMode;
use crate::viewer::types::TabId;
use rustview_core::library::models::MediaId;
use rustview_core::query::paging_list::{ListEntry, read};
use slint::ComponentHandle;
use std::path::PathBuf;

/// Where the main window is for the user when files arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// Nothing covers the main window: the tab comes to the front.
    Front,
    /// A dialog or the settings window is open: the tab opens behind it, a toast says so.
    BehindDialog,
    /// The Multiview fullscreen is open: the tab opens behind it, the fullscreen shows a hint.
    BehindFullscreen,
}

impl Place {
    pub(super) fn now(c: &SystemOpenContext) -> Self {
        if c.fullscreen.is_open() {
            Self::BehindFullscreen
        } else if crate::ui::dialog_parent::modal_dialog_open() || c.window.get_is_modal_locked() {
            Self::BehindDialog
        } else {
            Self::Front
        }
    }
}

/// Opens the media as one viewer tab (`ui::viewer_paging`): a single file pages through its folder, several files through
/// themselves. The first one is shown. `cold` = the files of this start: they may go straight into the fullscreen.
pub(super) fn open_viewer_tab(c: &SystemOpenContext, media: &[(MediaId, PathBuf)], cold: bool) {
    let Some((first, first_path)) = media.first() else {
        return;
    };
    let system = c.settings.get().viewer.system;
    let place = Place::now(c);
    let source = || {
        if media.len() == 1 {
            return Source::Folder(first_path.clone());
        }
        let entries: Vec<ListEntry> = media
            .iter()
            .filter_map(|(id, path)| {
                let (record, _) = c.tab_manager.record_and_path(*id).ok()?;
                Some(read::opened(path.clone(), *id, &record))
            })
            .collect();
        Source::Selection(entries)
    };

    let open: Vec<TabId> = c.tab_manager.list_tabs().iter().map(|t| t.id).collect();
    let showing = system
        .focus_open_tab
        .then(|| c.tab_manager.get_tab_by_media_id(*first).map(|t| t.id))
        .flatten();
    let (tab_id, list_needed, how) = if let Some(tab_id) = showing {
        // A single file keeps the list of the tab that shows it (a tab of the library gets one: the file was opened from
        // the desktop now, so it pages through its folder); files opened together give it theirs.
        (tab_id, media.len() > 1 || !viewer_paging::has_list(tab_id), "focused")
    } else if let Some(tab_id) = system
        .replaces_last_tab()
        .then(|| replace_last(c, &open, *first))
        .flatten()
    {
        (tab_id, true, "replaced")
    } else {
        let Some(tab_id) = new_tab(c, *first, place) else {
            return;
        };
        (tab_id, true, "new")
    };
    if list_needed {
        viewer_paging::attach(c, tab_id, *first, source());
    }
    tracing::info!(
        tab_id,
        how,
        ?place,
        files = media.len(),
        "[SystemViewer] The files are in a viewer tab"
    );
    match place {
        Place::Front => {
            show_tab(c, tab_id);
            if cold && system.cold_start_fullscreen() {
                tracing::info!(
                    tab_id,
                    "[SystemViewer] Cold start: the tab opens in the Multiview fullscreen"
                );
                c.fullscreen
                    .open_active_tab(&c.tab_manager, &c.settings, &c.window.as_weak());
            }
        }
        Place::BehindDialog => {
            BridgeViewerTabs::sync_ui(&c.window, &c.tab_manager, &c.library, &c.settings, &c.state);
            if system.toast {
                crate::ui::system_toast::show(&c.window, &toast_text(c, *first, media.len()), tab_id);
            }
        }
        Place::BehindFullscreen => {
            BridgeViewerTabs::sync_ui(&c.window, &c.tab_manager, &c.library, &c.settings, &c.state);
            hint::show(HostMode::Fullscreen, HintKind::OpenedBehind);
        }
    }
}

/// A new tab with `first`; in front only when nothing covers the main window.
fn new_tab(c: &SystemOpenContext, first: MediaId, place: Place) -> Option<TabId> {
    if place != Place::Front {
        return BridgeViewerTabs::open_media_tab_background_as(
            first,
            true,
            &c.window,
            &c.tab_manager,
            &c.library,
            &c.settings,
            &c.state,
        );
    }
    let before = c.tab_manager.active_tab_id();
    BridgeViewerTabs::open_media_tab_as(
        first,
        true,
        &c.window,
        &c.tab_manager,
        &c.library,
        &c.settings,
        &c.state,
        &c.fullscreen,
    );
    c.tab_manager
        .active_tab_id()
        .filter(|&id| Some(id) != before || before.is_none())
}

/// The last viewer tab shows `first` instead of its file, when it can without asking: it shows one file that is not sticky
/// and has no unsaved edits (otherwise a new tab is made and nothing of the user's work is at stake).
fn replace_last(c: &SystemOpenContext, open: &[TabId], first: MediaId) -> Option<TabId> {
    let tab_id = viewer_paging::last_viewer_tab(open)?;
    let instance = c.tab_manager.tab_instance(tab_id)?;
    if instance.lock().has_unsaved_edits() {
        tracing::info!(
            tab_id,
            "[SystemViewer] The last viewer tab has unsaved edits; a new tab opens"
        );
        return None;
    }
    match c.tab_manager.page_tab(tab_id, first) {
        Ok(Paged::Shown) => Some(tab_id),
        Ok(other) => {
            tracing::info!(
                tab_id,
                ?other,
                "[SystemViewer] The last viewer tab cannot show another file; a new tab opens"
            );
            None
        }
        Err(e) => {
            tracing::warn!(tab_id, error = %e, "[SystemViewer] The last viewer tab could not show the file");
            None
        }
    }
}

/// Brings the tab forward in the main window (as a click on it does).
fn show_tab(c: &SystemOpenContext, tab_id: TabId) {
    c.tab_manager.set_active_tab_internal(tab_id, true);
    c.window.set_is_tab_grid_active(false);
    c.window.set_is_browse_active(false);
    c.window.set_active_view_mode(1);
    BridgeViewerTabs::sync_ui(&c.window, &c.tab_manager, &c.library, &c.settings, &c.state);
    BridgeViewerTabs::sync_video_embedding(&c.window, &c.tab_manager, &c.fullscreen, &c.settings);
}

fn toast_text(c: &SystemOpenContext, first: MediaId, count: usize) -> String {
    let name = c
        .tab_manager
        .record_and_path(first)
        .map(|(record, _)| record.filename)
        .unwrap_or_default();
    match count {
        1 => format!("{name} opened in a tab"),
        n => format!("{n} files opened in a tab ({name} first)"),
    }
}
