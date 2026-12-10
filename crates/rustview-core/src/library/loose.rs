//! Loose media: files opened from outside that the library does not take (outside the root, no root set, a format switched
//! off for the library, a format `RustView` does not know; `docs/system_viewer.md`, section 5). They are shown in viewer
//! tabs like library media, under an id of their own range that no record of the library can have, with a record made from
//! the file itself. Nothing of them is ever written to LMDB or the thumbnail packs: the store lives in memory only and is
//! gone when the application ends. Writes by id (rating, tags, rename in the library) find no record for these ids and
//! change nothing; the application gives every such action an explicit branch or refusal.

use super::file_place::FilePlace;
use super::models::{MediaId, MediaRecord};
use super::opened_path::NotInLibrary;
use crate::media::metadata::{MetadataExtractor, RawMetadata};
use crate::media::{MediaFormat, MediaHasher, MediaType};
use crate::util::cast::SaturatingAs;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The first id of a loose medium. Library ids count up from 1 (`LibraryDatabase::next_id` refuses to enter this range); a
/// loose id stays below 2^31 so it travels through the 32-bit `int` of Slint unchanged and never turns negative (negative
/// ids are the folder rows of Browse).
pub const FIRST_LOOSE_ID: MediaId = 0x7000_0000;
/// The last id of a loose medium.
pub const LAST_LOOSE_ID: MediaId = 0x7fff_ffff;

/// Whether `id` names a loose medium (never a record of the library).
pub fn is_loose(id: MediaId) -> bool {
    (FIRST_LOOSE_ID..=LAST_LOOSE_ID).contains(&id)
}

/// A file shown without the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LooseMedium {
    /// The path as it was opened (absolute; a link keeps its own name, which is what the tab shows).
    pub path: PathBuf,
    /// The path with every link resolved: the same file opened twice is one medium.
    pub canonical: PathBuf,
    /// Why the library does not take it.
    pub reason: NotInLibrary,
    /// The facts of the file in the shape of a library record (`id` is the loose id, `folder_id` 0, no rating, no hash).
    pub record: MediaRecord,
    /// Its place as read at the open (read-only folder, Trash, temporary folder): what the controls show without asking
    /// the drive again.
    pub place: FilePlace,
}

impl LooseMedium {
    /// Reads the facts of `path` (an explicit open: the file's metadata and header; videos through the `FFmpeg` probe, no frame
    /// is decoded, no hash is computed).
    pub fn inspect(path: &Path, canonical: &Path, reason: NotInLibrary) -> std::io::Result<Self> {
        let metadata = std::fs::metadata(path)?;
        let format = MediaFormat::from_path(canonical);
        let seconds = |time: std::io::Result<SystemTime>| {
            time.ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_secs().saturating_as::<i64>())
        };
        let modification_time = seconds(metadata.modified()).unwrap_or(0);
        let fallback = RawMetadata {
            file_size: metadata.len(),
            modification_time,
            creation_time: seconds(metadata.created()).unwrap_or(modification_time),
            duration_ms: 0,
            width: 0,
            height: 0,
            media_type: format.media_type().unwrap_or(MediaType::Image),
            format,
        };
        let (facts, readable) = if reason == NotInLibrary::NotSupported || metadata.len() == 0 {
            (fallback, false)
        } else {
            match MetadataExtractor::extract(canonical) {
                Ok(facts) => (facts, true),
                Err(e) => {
                    tracing::info!(error = %e, "[SystemViewer] The facts of a loose file could not be read");
                    (fallback, false)
                }
            }
        };
        let filename = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let record = MediaRecord {
            id: 0,
            folder_id: 0,
            filename,
            file_hash: MediaHasher::hash_bytes(b""),
            file_size: facts.file_size,
            modification_time: facts.modification_time,
            media_type: facts.media_type,
            format: facts.format,
            width: facts.width,
            height: facts.height,
            rating: 0,
            last_seen: 0,
            is_deleted: false,
            creation_time: facts.creation_time,
            duration_ms: facts.duration_ms,
            is_corrupted: !readable && reason != NotInLibrary::NotSupported,
            source: None,
        };
        Ok(Self {
            path: path.to_path_buf(),
            canonical: canonical.to_path_buf(),
            reason,
            record,
            place: FilePlace::of(canonical),
        })
    }

    /// The text of the error tile a tab shows instead of the picture (a format `RustView` cannot show, or one it does not
    /// open from outside), `None` when the file is shown.
    pub fn failure(&self) -> Option<String> {
        match self.reason {
            NotInLibrary::NotSupported => Some(format!("Not supported\nRustView cannot show {}", self.record.filename)),
            NotInLibrary::ViewerSwitchedOff => Some(format!(
                "Viewing this format from outside is switched off\nSwitch it on in Settings > File Formats > Viewer to see {}",
                self.record.filename
            )),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Store {
    next: MediaId,
    by_id: HashMap<MediaId, LooseMedium>,
    by_canonical: HashMap<PathBuf, MediaId>,
}

static STORE: RwLock<Option<Store>> = RwLock::new(None);

/// Adds `medium` and returns its id; the same file opened again keeps its id and gets the new facts.
pub fn add(mut medium: LooseMedium) -> MediaId {
    let mut guard = STORE.write();
    let store = guard.get_or_insert_with(Store::default);
    let id = if let Some(&id) = store.by_canonical.get(&medium.canonical) {
        id
    } else {
        let id = FIRST_LOOSE_ID + store.next;
        store.next = (store.next + 1) % (LAST_LOOSE_ID - FIRST_LOOSE_ID + 1);
        store.by_canonical.insert(medium.canonical.clone(), id);
        id
    };
    medium.record.id = id;
    store.by_id.insert(id, medium);
    id
}

/// The loose medium `id`.
pub fn get(id: MediaId) -> Option<LooseMedium> {
    STORE.read().as_ref()?.by_id.get(&id).cloned()
}

/// The place of the loose medium `id` as read at its open (no clone of the medium: the media bar asks on every pointer move).
pub fn place(id: MediaId) -> Option<FilePlace> {
    if !is_loose(id) {
        return None;
    }
    STORE.read().as_ref()?.by_id.get(&id).map(|m| m.place)
}

/// The record of the loose medium `id`.
pub fn record(id: MediaId) -> Option<MediaRecord> {
    STORE
        .read()
        .as_ref()?
        .by_id
        .get(&id)
        .map(|medium| medium.record.clone())
}

/// The path of the loose medium `id` (as it was opened, or where it was renamed to).
pub fn path(id: MediaId) -> Option<PathBuf> {
    STORE.read().as_ref()?.by_id.get(&id).map(|medium| medium.path.clone())
}

/// The file of the loose medium `id` was renamed (or moved) by `RustView` to `new_path`.
pub fn renamed(id: MediaId, new_path: &Path) {
    let mut guard = STORE.write();
    let Some(store) = guard.as_mut() else { return };
    let Some(medium) = store.by_id.get_mut(&id) else { return };
    store.by_canonical.remove(&medium.canonical);
    let canonical = std::fs::canonicalize(new_path).unwrap_or_else(|_| new_path.to_path_buf());
    medium.path = new_path.to_path_buf();
    medium.canonical.clone_from(&canonical);
    medium.record.filename = new_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    medium.record.format = MediaFormat::from_path(new_path);
    store.by_canonical.insert(canonical, id);
}

/// The facts of the loose medium `id` were read again (a refresh, a save in place); keeps its id and path.
pub fn refreshed(id: MediaId, mut record: MediaRecord) {
    let mut guard = STORE.write();
    if let Some(medium) = guard.as_mut().and_then(|store| store.by_id.get_mut(&id)) {
        record.id = id;
        record.filename.clone_from(&medium.record.filename);
        medium.record = record;
    }
}

/// The loose medium `id` was deleted (trash or for good); a later open of the same path is a new medium.
pub fn deleted(id: MediaId) {
    let mut guard = STORE.write();
    if let Some(store) = guard.as_mut()
        && let Some(medium) = store.by_id.get_mut(&id)
    {
        medium.record.is_deleted = true;
        store.by_canonical.remove(&medium.canonical);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(path: &Path) {
        image::RgbImage::from_pixel(6, 4, image::Rgb([10, 200, 10]))
            .save(path)
            .expect("write picture");
    }

    #[test]
    fn loose_ids_never_meet_library_ids_or_slint_limits() {
        assert!(!is_loose(0) && !is_loose(1) && !is_loose(FIRST_LOOSE_ID - 1));
        assert!(is_loose(FIRST_LOOSE_ID) && is_loose(LAST_LOOSE_ID) && !is_loose(LAST_LOOSE_ID + 1));
        assert!(i32::try_from(LAST_LOOSE_ID).is_ok());
    }

    #[test]
    fn a_file_is_read_once_per_path_and_follows_renames() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("far away.png");
        picture(&file);
        let canonical = std::fs::canonicalize(&file).expect("canonical");
        let medium = LooseMedium::inspect(&file, &canonical, NotInLibrary::OutsideRoot).expect("inspect");
        assert_eq!((medium.record.width, medium.record.height), (6, 4));
        assert_eq!(medium.record.media_type, MediaType::Image);
        assert!(!medium.record.is_corrupted);
        assert_eq!(medium.failure(), None);

        let id = add(medium.clone());
        assert!(is_loose(id));
        assert_eq!(add(medium), id, "the same file keeps its id");
        assert_eq!(record(id).map(|r| r.id), Some(id));
        assert_eq!(path(id), Some(file.clone()));

        let moved = dir.path().join("renamed.png");
        std::fs::rename(&file, &moved).expect("rename");
        renamed(id, &moved);
        assert_eq!(path(id), Some(moved.clone()));
        assert_eq!(record(id).map(|r| r.filename), Some("renamed.png".to_owned()));

        deleted(id);
        assert!(record(id).is_some_and(|r| r.is_deleted));
        let again = LooseMedium::inspect(&moved, &moved.canonicalize().expect("canonical"), NotInLibrary::NoRoot)
            .expect("inspect");
        assert_ne!(add(again), id, "a deleted medium is not reused");
    }

    #[test]
    fn an_unknown_format_becomes_an_error_tile() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("notes.xyz");
        std::fs::write(&file, b"not a picture").expect("write");
        let medium = LooseMedium::inspect(&file, &file, NotInLibrary::NotSupported).expect("inspect");
        assert!(medium.failure().is_some_and(|text| text.starts_with("Not supported")));
        assert!(!medium.record.is_corrupted);
        assert_eq!(medium.record.file_size, 13);
    }
}
