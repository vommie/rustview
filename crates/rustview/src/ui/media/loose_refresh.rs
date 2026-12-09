//! Refreshing loose media (files shown without the library, `rustview_core::library::loose`): the refresh key, the refresh
//! button of the tab and a save in place read the file's facts again on a worker; the tiles then decode it again. Nothing is
//! written to the library.

use super::BridgeMedia;
use crate::ui::MainWindow;
use crate::ui::media::inspector::BridgeInspector;
use crate::ui::state::UiState;
use crate::ui::status_bar::StatusBarBridge;
use crate::viewer::ViewerTabManager;
use parking_lot::RwLock;
use rustview_core::library::loose::{self, LooseMedium};
use rustview_core::library::models::MediaId;
use slint::ComponentHandle;
use std::sync::Arc;

impl BridgeMedia {
    /// Reads the files of the loose media `ids` again and lets their tiles show them anew; `quiet` (after a save) leaves the
    /// status line alone.
    pub(super) fn refresh_loose(
        window: &MainWindow,
        tab_manager: &Arc<ViewerTabManager>,
        state: &Arc<RwLock<UiState>>,
        ids: Vec<MediaId>,
        quiet: bool,
    ) {
        let weak = window.as_weak();
        let tab_manager = tab_manager.clone();
        let state = state.clone();
        let spawned = std::thread::Builder::new().name("loose-refresh".into()).spawn(move || {
            let read: Vec<(MediaId, Result<LooseMedium, String>)> = ids
                .into_iter()
                .filter_map(|id| loose::get(id).map(|medium| (id, medium)))
                .map(|(id, medium)| {
                    let again = LooseMedium::inspect(&medium.path, &medium.canonical, medium.reason);
                    (id, again.map_err(|e| e.to_string()))
                })
                .collect();
            let shown = slint::invoke_from_event_loop(move || {
                let mut failed = 0_usize;
                for (id, result) in &read {
                    match result {
                        Ok(medium) => {
                            loose::refreshed(*id, medium.record.clone());
                            if let Some(record) = loose::record(*id) {
                                tab_manager.notify_media_refreshed(*id, &record);
                            }
                            tab_manager.reload_media(*id);
                        }
                        Err(e) => {
                            failed += 1;
                            tracing::warn!(media_id = id, error = %e, "[BridgeMedia: Loose] The file could not be read again");
                        }
                    }
                }
                tracing::info!(media = read.len(), failed, "[BridgeMedia: Loose] Files outside the library were read again");
                if let Some(window) = weak.upgrade() {
                    BridgeInspector::update(&window, &state);
                    if failed > 0 {
                        StatusBarBridge::warn(&window, "The file could not be read again");
                    } else if !quiet {
                        StatusBarBridge::success(&window, "The file was read again");
                    }
                }
            });
            if let Err(e) = shown {
                tracing::warn!(error = %e, "[BridgeMedia: Loose] The result could not reach the UI thread");
            }
        });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "[BridgeMedia: Loose] The files could not be read again");
        }
    }
}
