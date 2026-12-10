//! Where the entries of a paging list come from: one read of the opened file's folder (names only; tied to the user's
//! explicit open), joined with the library's records of that folder when it belongs to the library (`with_records`), or the
//! files the user opened together. Size and modification time are read only when a sort order needs them (`fill_stats`, on
//! a worker).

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
/// A link to a file of the same folder is left out: that file is listed itself, and two entries of one file would show it
/// twice and confuse the position.
pub fn from_dir(dir: &Path) -> std::io::Result<Vec<ListEntry>> {
    let mut entries = Vec::new();
    let mut real_dir: Option<Option<PathBuf>> = None;
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        // `file_type` comes with the directory entry on Linux (no extra `stat`); a link is resolved only when it is one.
        let is_file = match entry.file_type() {
            Ok(kind) if kind.is_symlink() => {
                let target = std::fs::canonicalize(entry.path()).ok();
                let here = real_dir.get_or_insert_with(|| std::fs::canonicalize(dir).ok());
                target.is_some_and(|t| t.is_file() && (here.is_none() || t.parent() != here.as_deref()))
            }
            Ok(kind) => kind.is_file(),
            Err(_) => false,
        };
        if is_file && let Some(listed) = from_name(entry.path()) {
            entries.push(listed);
        }
    }
    Ok(entries)
}

/// Joins the files read from `folder` (`from_dir`) with the library's records of that folder: a file the library knows takes
/// its record (its medium and facts), a file it does not know stays a name (it joins the library or opens as a loose medium
/// when it is paged to), and a record whose file is not in the folder any more is left out. Records of files `from_dir`
/// does not list (a name that needs a look at the header, like `.ts`) are kept: the library looked at them.
pub fn with_records(folder: &Path, files: Vec<ListEntry>, records: &[MediaRecord]) -> Vec<ListEntry> {
    let by_name: std::collections::HashMap<&str, &MediaRecord> =
        records.iter().map(|r| (r.filename.as_str(), r)).collect();
    let mut listed = std::collections::HashSet::new();
    let mut entries: Vec<ListEntry> = files
        .into_iter()
        .map(|file| match by_name.get(file.name.as_str()) {
            Some(record) => {
                listed.insert(file.name.clone());
                from_record(folder, record)
            }
            None => file,
        })
        .collect();
    entries.extend(
        records
            .iter()
            .filter(|r| !listed.contains(&r.filename) && r.format.spec().needs_header_check)
            .map(|r| from_record(folder, r)),
    );
    entries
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
        let other = tempfile::tempdir().expect("other dir");
        std::fs::write(other.path().join("far.jpg"), b"x").expect("write");
        std::os::unix::fs::symlink(other.path().join("far.jpg"), dir.path().join("far-link.jpg")).expect("link");
        std::os::unix::fs::symlink(dir.path().join("gone.jpg"), dir.path().join("dangling.jpg")).expect("link");
        let mut entries = from_dir(dir.path()).expect("read");
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        // A link to a file of the same folder would list b.jpg twice; a link elsewhere is a file of its own; a dangling one is none.
        assert_eq!(names, ["a.MP4", "b.jpg", "c.png", "far-link.jpg"]);
        assert_eq!(entries[0].media_type, MediaType::Video);
        assert!(entries.iter().all(|e| e.size.is_none() && e.media_id.is_none()));
        fill_stats(&mut entries);
        assert!(entries.iter().all(|e| e.size == Some(1) && e.modified.is_some()));
    }

    #[test]
    fn the_folder_on_disk_decides_and_records_give_their_facts() {
        let folder = Path::new("/pics");
        let record = |id: MediaId, name: &str| {
            let format = MediaFormat::from_path(Path::new(name));
            MediaRecord {
                id,
                folder_id: 1,
                filename: name.to_owned(),
                file_hash: crate::media::MediaHasher::hash_bytes(b""),
                file_size: 7,
                modification_time: 0,
                media_type: format.media_type().unwrap_or(MediaType::Image),
                format,
                width: 0,
                height: 0,
                rating: 0,
                last_seen: 0,
                is_deleted: false,
                creation_time: 0,
                duration_ms: 0,
                source: None,
                is_corrupted: false,
            }
        };
        let files = ["a.jpg", "new.png", "b.jpg"]
            .iter()
            .filter_map(|n| from_name(folder.join(n)))
            .collect();
        // b.jpg and a.jpg are known, gone.jpg was deleted outside RustView, clip.ts needs the header and is kept.
        let records = [
            record(1, "a.jpg"),
            record(2, "b.jpg"),
            record(3, "gone.jpg"),
            record(4, "clip.ts"),
        ];
        let mut entries = with_records(folder, files, &records);
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let listed: Vec<(&str, Option<MediaId>)> = entries.iter().map(|e| (e.name.as_str(), e.media_id)).collect();
        assert_eq!(
            listed,
            [
                ("a.jpg", Some(1)),
                ("b.jpg", Some(2)),
                ("clip.ts", Some(4)),
                ("new.png", None)
            ]
        );
        assert_eq!(entries[0].size, Some(7));
        assert_eq!(entries[0].path, folder.join("a.jpg"));
    }
}
