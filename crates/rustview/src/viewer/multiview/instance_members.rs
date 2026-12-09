//! Instance behavior around library events: a member was renamed, deleted or refreshed. The application tells the
//! instance from the records it already holds in memory; the drive is never touched.

use super::audio::{self, TileAudio};
use super::instance::MultiviewInstance;
use super::model::{AspectSource, aspect_differs, aspect_from_size};
use super::prefs;
use super::teardown::teardown_videos;
use rustview_core::library::models::{MediaId, MediaRecord};
use rustview_core::settings::LogObscurer;
use std::path::Path;

impl MultiviewInstance {
    pub fn member_renamed(&mut self, id: MediaId, new_filename: &str) {
        let mut found = false;
        for tile in self.tiles.iter_mut().filter(|t| t.media_id == id) {
            if let Some(parent) = tile.path.parent() {
                tile.path = parent.join(new_filename);
            }
            tile.filename = new_filename.to_string();
            found = true;
        }
        if !found {
            return;
        }
        tracing::debug!(
            media_id = id,
            filename = %LogObscurer::filename(new_filename),
            "[Multiview: Members] Member renamed"
        );
    }

    /// The file of member `old` joined the library as medium `new_id` at `path` ("Move to Library...", "Copy to Library..."):
    /// its tiles show that medium from now on, with the picture or the running video they have (nothing is decoded again).
    /// `identity` is the new file's identity for a later save of edits.
    pub fn member_adopted(
        &mut self,
        old: MediaId,
        new_id: MediaId,
        path: &Path,
        identity: Option<rustview_core::image_edit::conflict::FileIdentity>,
    ) -> bool {
        let filename = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut found = false;
        for tile in self.tiles.iter_mut().filter(|t| t.media_id == old) {
            tile.media_id = new_id;
            tile.path = path.to_path_buf();
            tile.filename.clone_from(&filename);
            if let Some(source) = tile.source.as_mut() {
                source.identity.clone_from(&identity);
            }
            found = true;
        }
        if found {
            tracing::info!(
                previous_media_id = old,
                media_id = new_id,
                "[Multiview: Members] A member joined the library; its tiles show the library medium"
            );
            self.bump();
        }
        found
    }

    /// A member `RustView` cannot show at all (a loose file of an unknown format): its tiles show `text` instead of starting a
    /// decoder (`needs_start` skips tiles with an error).
    pub fn member_unshowable(&mut self, id: MediaId, text: &str) {
        for tile in self.tiles.iter_mut().filter(|t| t.media_id == id) {
            tile.error = Some(text.to_owned());
            tile.is_loading = false;
        }
        self.bump();
        tracing::info!(
            media_id = id,
            "[Multiview: Members] A member cannot be shown; its tile says why"
        );
    }

    /// The file of a member is gone: its player is shut down, its tile shows an error and the sound moves on if it
    /// carried it.
    pub fn member_deleted(&mut self, id: MediaId) {
        let mut videos = Vec::new();
        let mut found = false;
        for tile in self.tiles.iter_mut().filter(|t| t.media_id == id) {
            tile.error = Some(format!("Media file not found on disk:\n{}", tile.path.display()));
            tile.is_loading = false;
            tile.pixels = None;
            tile.audio = None;
            videos.extend(tile.video.take());
            found = true;
        }
        if !found {
            return;
        }
        teardown_videos(videos);
        self.clear_hover();
        let mut slots: Vec<Option<TileAudio>> = self.tiles.iter().map(|t| t.audio).collect();
        audio::after_reconcile(&mut slots, &[], &prefs::current().audio);
        for (tile, slot) in self.tiles.iter_mut().zip(slots) {
            tile.audio = slot;
        }
        self.apply_audio();
        self.bump();
        tracing::info!(
            media_id = id,
            "[Multiview: Members] Member deleted; its tile shows an error"
        );
    }

    /// A member's record changed (refresh): keeps the name and, while no player or decoder has measured the real size
    /// yet, the aspect ratio in line with the record.
    pub fn member_refreshed(&mut self, id: MediaId, record: &MediaRecord) {
        if record.is_deleted {
            self.member_deleted(id);
            return;
        }
        let mut relayout = false;
        for tile in self.tiles.iter_mut().filter(|t| t.media_id == id) {
            tile.filename.clone_from(&record.filename);
            if tile.aspect_source == AspectSource::Library {
                let aspect = aspect_from_size(record.width, record.height, tile.aspect);
                if aspect_differs(aspect, tile.aspect) {
                    tile.aspect = aspect;
                    relayout = true;
                }
            }
        }
        if relayout {
            self.apply_layout();
        }
    }
}
