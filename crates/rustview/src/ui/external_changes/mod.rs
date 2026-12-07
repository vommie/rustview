//! Records another process rewrote while the app runs: `rustview api regenerate-thumbnail` (called by `RustCut` after a
//! render) reads a file again, stores its new facts and thumbnail in the library and sends the `MediaChanged` D-Bus signal
//! (`rustview_core::library::change_signal`). A thread of the app listens for it; for a signal about this app's library it
//! reads the record and the stored thumbnail from the library (never the media file: the API did that) and shows both in
//! place, like a refresh of that file: the RAM thumbnail, the grid tile or table row, the inspector and open viewer tabs.
//! Without a session bus the app works as before (the new thumbnail shows with the next folder load).

use crate::ui::MainWindow;
use crate::ui::browse_window::{apply_record, update_tile};
use crate::ui::media::inspector::BridgeInspector;
use crate::ui::models::thumbnail_image;
use crate::ui::state::UiState;
use crate::ui::status_bar::StatusBarBridge;
use crate::viewer::ViewerTabManager;
use parking_lot::RwLock;
use rustview_core::library::Library;
use rustview_core::library::change_signal;
use rustview_core::library::models::{MediaId, MediaRecord};
use rustview_core::thumbnails::{ThumbnailManager, ThumbnailPixels};
use std::path::Path;
use std::sync::Arc;

/// What the listener needs to show a changed record.
pub struct ExternalChanges {
    pub window: slint::Weak<MainWindow>,
    pub library: Arc<Library>,
    pub thumbnails: Arc<ThumbnailManager>,
    pub state: Arc<RwLock<UiState>>,
    pub tab_manager: Arc<ViewerTabManager>,
}

impl ExternalChanges {
    /// Starts the listener thread for the library in `data_dir`. It lives as long as the app (it only reads the bus).
    pub fn start(self, data_dir: &Path) {
        let library_key = change_signal::library_key(data_dir);
        let spawned = std::thread::Builder::new()
            .name("external-changes".into())
            .spawn(move || self.listen(&library_key));
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "[ExternalChanges] The listener thread could not start");
        }
    }

    fn listen(&self, library_key: &str) {
        let subscribed = zbus::blocking::Connection::session().and_then(|connection| {
            let rule = change_signal::match_rule()?;
            zbus::blocking::MessageIterator::for_match_rule(rule, &connection, Some(64))
        });
        let messages = match subscribed {
            Ok(messages) => messages,
            Err(e) => {
                tracing::info!(error = %e, "[ExternalChanges] No session bus; changes of other programs show with the next load");
                return;
            }
        };
        tracing::info!("[ExternalChanges] Listening for records changed by other programs");
        for message in messages {
            let Ok(message) = message else { continue };
            if let Some(media_id) = change_signal::media_id_for(&message, library_key) {
                self.show(media_id);
            }
        }
        tracing::info!("[ExternalChanges] The session bus closed the subscription");
    }

    /// Reads the record and its stored thumbnail from the library and shows both on the UI thread.
    fn show(&self, media_id: MediaId) {
        let record = self
            .library
            .raw_db()
            .env
            .read_txn()
            .ok()
            .and_then(|rtxn| self.library.raw_db().media.get(&rtxn, &media_id).ok().flatten());
        let Some(record) = record else {
            tracing::debug!(media_id, "[ExternalChanges] The changed record is gone");
            return;
        };
        // The old picture must not answer the lookup: the store has a new one.
        self.thumbnails.cache().remove(media_id);
        self.thumbnails.animated_cache().remove(media_id);
        let pixels = self.thumbnails.try_load_existing(media_id);
        tracing::info!(
            media_id,
            thumbnail = pixels.is_some(),
            "[ExternalChanges] A record was changed by another program"
        );

        let state = self.state.clone();
        let tab_manager = self.tab_manager.clone();
        let _ = self
            .window
            .upgrade_in_event_loop(move |w| apply(&w, &state, &tab_manager, media_id, &record, pixels));
    }
}

/// Puts the new record and thumbnail into the shown list (only where the record is loaded) and the open tabs.
fn apply(
    window: &MainWindow,
    state: &Arc<RwLock<UiState>>,
    tab_manager: &ViewerTabManager,
    media_id: MediaId,
    record: &MediaRecord,
    pixels: Option<ThumbnailPixels>,
) {
    {
        let mut st = state.write();
        if let Some(pixels) = &pixels {
            st.thumbs.insert(media_id, pixels.clone());
        }
        if let Some(indexed) = st.all_folder_media.find_mut(media_id) {
            indexed.set_record(record.clone());
            st.mark_list_bytes_dirty();
        }
    }
    tab_manager.notify_media_refreshed(media_id, record);

    let is_table = window.get_is_table_view();
    {
        let st = state.read();
        let indexed = st.record_by_id(media_id);
        update_tile(window, &st, media_id, |view| {
            if let Some(pixels) = pixels.filter(|_| !is_table) {
                view.thumbnail = thumbnail_image(pixels);
            }
            if let Some(indexed) = indexed {
                apply_record(view, indexed);
            }
        });
    }
    BridgeInspector::update(window, state);
    StatusBarBridge::update_metrics(window, state);
}
