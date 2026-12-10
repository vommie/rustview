//! The library folder changed while files from outside are shown (`docs/system_viewer.md`, section 11): each loose medium
//! that a tab shows is classified again for the new root (on a worker: an explicit change of the settings). One that is below
//! the new root now becomes a medium of the library (indexed at once when it is new, as an opened file is) and its tabs show
//! the library medium in place, with the picture or player they have.

use super::{CONTEXT, SystemOpenContext};
use crate::ui::folder_tree::BridgeFolders;
use crate::ui::tabs::BridgeViewerTabs;
use rustview_core::image_edit::conflict::FileIdentity;
use rustview_core::library::loose;
use rustview_core::library::models::MediaId;
use rustview_core::library::opened_path::{self, OpenedPath};
use rustview_core::media::FormatPolicy;
use rustview_core::settings::LogObscurer;
use std::path::PathBuf;

/// A loose medium that is a medium of the library now.
struct Joined {
    loose_id: MediaId,
    media_id: MediaId,
    path: PathBuf,
    identity: Option<FileIdentity>,
    indexed: bool,
}

/// Classifies the loose media shown in tabs again for the root that is set now (UI thread; the work runs on a worker).
pub fn root_changed(c: &SystemOpenContext) {
    let mut shown: Vec<(MediaId, PathBuf)> = Vec::new();
    for tab in c.tab_manager.list_tabs() {
        for id in tab.multiview.instance.lock().member_ids() {
            if let Some(path) = loose::path(id).filter(|_| !shown.iter().any(|(s, _)| *s == id)) {
                shown.push((id, path));
            }
        }
    }
    if shown.is_empty() {
        return;
    }
    let (root, viewer) = {
        let settings = c.settings.get();
        (settings.general.root_folder, settings.formats.viewer_mask())
    };
    let library = c.library.clone();
    tracing::info!(
        media = shown.len(),
        "[SystemViewer] The library folder changed: files from outside are classified again"
    );
    let spawned = std::thread::Builder::new()
        .name("system-reclassify".into())
        .spawn(move || {
            let mask = FormatPolicy::mask();
            let joined: Vec<Joined> = shown
                .into_iter()
                .filter_map(|(loose_id, path)| {
                    match opened_path::classify(&library, root.as_deref(), mask, viewer, &path) {
                        OpenedPath::Medium { media_id, indexed } => Some(Joined {
                            loose_id,
                            media_id,
                            identity: FileIdentity::read(&path).ok(),
                            path,
                            indexed,
                        }),
                        _ => None,
                    }
                })
                .collect();
            if joined.is_empty() {
                return;
            }
            let sent = slint::invoke_from_event_loop(move || {
                CONTEXT.with(|slot| {
                    if let Some(c) = slot.borrow().clone() {
                        apply(&c, &joined);
                    }
                });
            });
            if let Err(e) = sent {
                tracing::warn!(error = %e, "[SystemViewer] The classified files could not reach the UI thread");
            }
        });
    if let Err(e) = spawned {
        tracing::error!(error = %e, "[SystemViewer] The files from outside could not be classified again");
    }
}

fn apply(c: &SystemOpenContext, joined: &[Joined]) {
    for j in joined {
        c.tab_manager
            .notify_media_adopted(j.loose_id, j.media_id, &j.path, j.identity.as_ref());
        crate::ui::viewer_paging::adopted(j.loose_id, j.media_id, None);
        loose::deleted(j.loose_id);
        tracing::info!(
            previous_media_id = j.loose_id,
            media_id = j.media_id,
            indexed = j.indexed,
            media = %LogObscurer::path(&j.path),
            "[SystemViewer] A file from outside is in the library now"
        );
    }
    if joined.iter().any(|j| j.indexed) {
        c.state.write().invalidate_folder_hierarchy();
        BridgeFolders::reload_tree(&c.window, &c.library, &c.settings, &c.state);
    }
    BridgeViewerTabs::sync_ui(&c.window, &c.tab_manager, &c.library, &c.settings, &c.state);
}
