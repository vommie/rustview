//! Where the entries of a paging list come from: the library's records of a folder (no drive access), one read of a folder
//! outside the library (names only; tied to the user's explicit open) or the files the user opened together. Size and
//! modification time are read only when a sort order needs them (`fill_stats`, on a worker).

use super::ListEntry;
use crate::library::models::{MediaId, MediaRecord};
use crate::media::{MediaFormat, MediaType};
use crate::util::cast::SaturatingAs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The entry of a medium of the library in `folder` (everything comes from its record).
pub fn from_record(folder: &Path, record: &MediaRecord) -> ListEntry {
    ListEntry {
        path: folder.join(&record.filename),
        name: record.filename.clone(),
        format: record.format,
        media_type: record.media_type,
        media_id: Some(record.id),
        size: Some(record.file_size),
        modified: Some(record.modification_time),
        taken: None,
        taken_read: false,
    }
}

/// The entry of a file by its name alone (`None` for a name `RustView` does not show: an unknown extension, or one that
/// needs a look at the header to tell a medium from another file, like `.ts`).
pub fn from_name(path: PathBuf) -> Option<ListEntry> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let format = MediaFormat::from_path(&path);
    if !format.is_supported() || format.spec().needs_header_check {
        return None;
    }
    Some(ListEntry {
        path,
        name,
        format,
        media_type: format.media_type().unwrap_or(MediaType::Image),
        media_id: None,
        size: None,
        modified: None,
        taken: None,
        taken_read: false,
    })
}

/// The entry of a file the user opened (it is always listed, whatever its name), with the medium it already became.
pub fn opened(path: PathBuf, media_id: MediaId, record: &MediaRecord) -> ListEntry {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    ListEntry {
        path,
        name,
        format: record.format,
        media_type: record.media_type,
        media_id: Some(media_id),
        size: Some(record.file_size),
        modified: Some(record.modification_time),
        taken: None,
        taken_read: false,
    }
}

/// The media files of `dir` by their names: one `read_dir`, no `stat` (links to files are listed, folders are not entered).
pub fn from_dir(dir: &Path) -> std::io::Result<Vec<ListEntry>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        // `file_type` comes with the directory entry on Linux (no extra `stat`); a link is resolved only when it is one.
        let is_file = match entry.file_type() {
            Ok(kind) if kind.is_symlink() => entry.path().is_file(),
            Ok(kind) => kind.is_file(),
            Err(_) => false,
        };
        if is_file && let Some(listed) = from_name(entry.path()) {
            entries.push(listed);
        }
    }
    Ok(entries)
}

/// Reads size and modification time of the entries that have none yet (worker thread); a file that is gone keeps `None`.
pub fn fill_stats(entries: &mut [ListEntry]) {
    for entry in entries.iter_mut().filter(|e| e.size.is_none() || e.modified.is_none()) {
        let Ok(metadata) = std::fs::metadata(&entry.path) else {
            continue;
        };
        entry.size = Some(metadata.len());
        entry.modified = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_secs().saturating_as::<i64>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_lists_its_media_by_name_only() {
        let dir = tempfile::tempdir().expect("dir");
        for name in ["b.jpg", "a.MP4", "notes.txt", "clip.ts", "c.png"] {
            std::fs::write(dir.path().join(name), b"x").expect("write");
        }
        std::fs::create_dir(dir.path().join("sub.jpg")).expect("folder");
        std::os::unix::fs::symlink(dir.path().join("b.jpg"), dir.path().join("link.jpg")).expect("link");
        let mut entries = from_dir(dir.path()).expect("read");
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a.MP4", "b.jpg", "c.png", "link.jpg"]);
        assert_eq!(entries[0].media_type, MediaType::Video);
        assert!(entries.iter().all(|e| e.size.is_none() && e.media_id.is_none()));
        fill_stats(&mut entries);
        assert!(entries.iter().all(|e| e.size == Some(1) && e.modified.is_some()));
    }
}
