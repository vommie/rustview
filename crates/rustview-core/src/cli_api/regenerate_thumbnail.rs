//! `regenerate-thumbnail`: read one file again and make its thumbnail anew, with `RustView` open or closed. `RustCut` calls
//! it after a render was verified (a new file, or a re-rendered one over the old file), so the library shows the new
//! picture without a manual refresh. The work is the external-media completer's (the same code that completes the stubs
//! of external tools when their folder is opened): the file's size, times, dimensions, duration, media type and MD5 are
//! read again, the thumbnail and the video preview frames are generated with the user's thumbnail settings, and all of it
//! is committed in one LMDB transaction. Tags, rating and source stay. The pack files are shared with a running app
//! safely (`PackStore`'s append lock), and the app is told by a D-Bus signal ([`change_signal`]) to show the new state.
//!
//! The record is named by its id (what `set-media` answered), by its path, or both: with both, the id is used when it
//! names the record at that path; otherwise the path decides (the id may be stale: the entry was deleted and made anew),
//! and an id whose record is elsewhere is used only when its file is the very file at the path.

use super::error::ApiError;
use super::handlers::{ApiHandler, split_folder_and_filename};
use super::models::ApiRegenerateThumbnailResponse;
use super::move_media::find_record;
use crate::library::Library;
use crate::library::change_signal;
use crate::library::external_media_completer::ExternalMediaCompleter;
use crate::library::models::{MediaId, MediaRecord};
use crate::media::{MediaHasher, MediaType};
use crate::settings::store::SettingsStore;
use crate::thumbnails::{PackStore, ThumbnailConfig};
use crate::util::cast::SaturatingAs;
use std::path::{Path, PathBuf};

/// Where the API finds the app's files besides the library: the thumbnail packs and the settings.
#[derive(Debug, Clone)]
pub struct ApiDirs {
    /// `$XDG_DATA_HOME/rustview`: `library.lmdb` and `thumbnails/`.
    pub data_dir: PathBuf,
    /// `$XDG_CONFIG_HOME/rustview`: `settings.json` (read only).
    pub config_dir: PathBuf,
}

/// How a record was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatchedBy {
    Id,
    Path,
}

impl MatchedBy {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Path => "path",
        }
    }
}

/// The record to regenerate and the absolute path of its file.
#[derive(Debug, Clone)]
struct Resolved {
    record: MediaRecord,
    file: PathBuf,
    matched_by: MatchedBy,
}

/// The absolute path of a record's file.
fn record_file(lib: &Library, record: &MediaRecord) -> Result<Option<PathBuf>, ApiError> {
    let rtxn = lib.raw_db().env.read_txn()?;
    Ok(lib
        .raw_db()
        .folders
        .get(&rtxn, &record.folder_id)?
        .map(|folder| Path::new(&folder.path).join(&record.filename)))
}

/// Whether two paths name one existing file (both resolve to the same canonical path).
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Finds the record named by `id` and/or `path` (module doc); `None` when there is none.
fn resolve(lib: &Library, id: Option<MediaId>, path: Option<&Path>) -> Result<Option<Resolved>, ApiError> {
    let by_id = match id {
        Some(id) => {
            let rtxn = lib.raw_db().env.read_txn()?;
            lib.raw_db().media.get(&rtxn, &id)?
        }
        None => None,
    };
    let Some(path) = path else {
        let Some(record) = by_id else { return Ok(None) };
        let Some(file) = record_file(lib, &record)? else {
            return Ok(None);
        };
        return Ok(Some(Resolved {
            record,
            file,
            matched_by: MatchedBy::Id,
        }));
    };

    let (folder_path, filename) = split_folder_and_filename(path)?;
    if let Some((folder_id, record)) = find_record(lib, &folder_path, &filename)? {
        let matched_by = if id == Some(record.id) {
            MatchedBy::Id
        } else {
            if let Some(id) = id {
                tracing::info!(
                    stale_id = id,
                    media_id = record.id,
                    "[API: RegenerateThumbnail] The id does not name the record at the path; the path decides"
                );
            }
            MatchedBy::Path
        };
        let file = folder_path.join(&record.filename);
        debug_assert_eq!(folder_id, record.folder_id);
        return Ok(Some(Resolved {
            record,
            file,
            matched_by,
        }));
    }
    // No record at the path as written: the id's record still counts when its file is this very file (another spelling of
    // the path, a symlinked folder).
    if let Some(record) = by_id
        && let Some(file) = record_file(lib, &record)?
        && same_file(&file, path)
    {
        return Ok(Some(Resolved {
            record,
            file,
            matched_by: MatchedBy::Id,
        }));
    }
    Ok(None)
}

/// The user's thumbnail settings (read only; defaults when there is no readable settings file).
fn thumbnail_config(config_dir: &Path) -> ThumbnailConfig {
    SettingsStore::new(config_dir)
        .peek()
        .map_or_else(ThumbnailConfig::default, |settings| {
            ThumbnailConfig::from_app_settings(&settings)
        })
}

impl ApiHandler {
    /// Reads the file of the record again and makes its thumbnail anew (module doc). Exit code 0 when it was regenerated, 2
    /// when nothing was done (no record, a deleted record, a file that is missing or still being written); an error (exit
    /// code 1) when the file cannot be read or decoded.
    pub fn regenerate_thumbnail(
        lib: &Library,
        dirs: &ApiDirs,
        id: Option<MediaId>,
        path: Option<&Path>,
        json: bool,
    ) -> Result<i32, ApiError> {
        let mut response = ApiRegenerateThumbnailResponse {
            success: true,
            ..ApiRegenerateThumbnailResponse::default()
        };
        let code = Self::regenerate_into(lib, dirs, id, path, &mut response)?;
        if json {
            println!("{}", serde_json::to_string_pretty(&response)?);
        } else {
            println!("{}", response.message);
        }
        Ok(code)
    }

    fn regenerate_into(
        lib: &Library,
        dirs: &ApiDirs,
        id: Option<MediaId>,
        path: Option<&Path>,
        response: &mut ApiRegenerateThumbnailResponse,
    ) -> Result<i32, ApiError> {
        let Some(resolved) = resolve(lib, id, path)? else {
            response.message = match (id, path) {
                (_, Some(path)) => format!("File '{}' is not registered in the database.", path.display()),
                (Some(id), None) => format!("Media #{id} is not in the database."),
                (None, None) => "No media was named.".to_string(),
            };
            return Ok(2);
        };
        let Resolved {
            record,
            file,
            matched_by,
        } = resolved;
        response.found = true;
        response.media_id = Some(record.id);
        response.matched_by = Some(matched_by.as_str().to_string());
        response.full_path = Some(file.to_string_lossy().into_owned());

        if record.is_deleted {
            response.message = format!(
                "Media #{} is marked as deleted; its thumbnail is not made anew.",
                record.id
            );
            return Ok(2);
        }

        let (ready, reason) =
            ExternalMediaCompleter::evaluate_file_readiness(&file, record.media_type == MediaType::Video);
        response.ready = ready;
        if !ready {
            response.message = format!("The file is not ready: {reason}.");
            tracing::info!(
                media_id = record.id,
                reason,
                "[API: RegenerateThumbnail] The file is not ready"
            );
            return Ok(2);
        }

        let config = thumbnail_config(&dirs.config_dir);
        let store =
            PackStore::open(&dirs.data_dir.join("thumbnails")).map_err(|e| ApiError::Thumbnail(e.to_string()))?;
        let media_id = record.id;
        let (report, items) = lib.external_media_completer().complete_candidates(
            vec![(media_id, file.clone(), record)],
            &config,
            &store,
            None::<fn(usize, usize)>,
        );
        let Some(item) = items.into_iter().find(|item| item.media_id == media_id) else {
            let reason = report
                .failures
                .into_iter()
                .map(|(_, reason)| reason)
                .next()
                .unwrap_or_else(|| "the file could not be read".to_string());
            return Err(ApiError::Thumbnail(reason));
        };

        let updated = &item.updated_record;
        response.regenerated = item.primary_loc.is_some();
        response.media_type = Some(format!("{:?}", updated.media_type));
        response.width = Some(updated.width);
        response.height = Some(updated.height);
        response.duration_ms = Some(updated.duration_ms);
        response.file_hash = Some(MediaHasher::to_hex(&updated.file_hash));
        response.preview_frames = item
            .preview_rec
            .as_ref()
            .map_or(0, |preview| preview.frame_locations.len().saturating_as::<u32>());
        response.notified = change_signal::emit(&change_signal::library_key(&dirs.data_dir), media_id);
        response.message = if response.regenerated {
            format!("The thumbnail of media #{media_id} was made anew.")
        } else {
            format!("Media #{media_id} was read again, but no thumbnail could be stored.")
        };
        tracing::info!(
            media_id,
            matched_by = matched_by.as_str(),
            regenerated = response.regenerated,
            preview_frames = response.preview_frames,
            notified = response.notified,
            "[API: RegenerateThumbnail] Done"
        );
        Ok(if response.regenerated { 0 } else { 2 })
    }
}

#[cfg(test)]
#[path = "regenerate_thumbnail_tests.rs"]
mod tests;
