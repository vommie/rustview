//! What a file or folder handed in from outside (a double click in the file manager, "Open With", the command line) is to the
//! library (`docs/system_viewer.md`, "Classifying an opened file"). Opening is an explicit user action, so this reads the drive:
//! the path is canonicalized (symlinks resolved) and compared with the canonical root.
//!
//! - a medium below the root with a record opens as that record (case A);
//! - a file below the root that the library does not know yet, of a format switched on for the library, is indexed at once (one
//!   record from the file itself, its folder registered if it is new; case B) and then opens like case A;
//! - a folder below the root opens in Browse (registered first when the library does not know it yet);
//! - everything else is reported with its reason (files outside the root, switched-off and unknown formats, folders outside
//!   the root, paths that cannot be read).

use super::Library;
use super::error::LibraryError;
use super::folders::normalize_path;
use super::models::{FolderId, MediaId};
use crate::media::{FormatMask, MediaFormat};
use crate::settings::LogObscurer;
use std::path::{Path, PathBuf};

/// What an opened path is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenedPath {
    /// A medium of the library; `indexed` when it got its record just now.
    Medium { media_id: MediaId, indexed: bool },
    /// A folder of the library (`registered` when it got its record just now).
    Folder {
        folder_id: FolderId,
        path: PathBuf,
        registered: bool,
    },
    /// A file the library does not take, with the reason.
    NotInLibrary(NotInLibrary),
    /// A folder outside the root (or no root is set).
    FolderOutsideRoot,
    /// The path cannot be read (gone, no permission); the reason is the system's.
    Unreadable(String),
}

/// Why an opened file is not a medium of the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotInLibrary {
    /// No root folder is set.
    NoRoot,
    /// The file is not below the root folder.
    OutsideRoot,
    /// Its format is switched off for the library (Settings > File Formats).
    FormatSwitchedOff,
    /// `RustView` does not know the format.
    NotSupported,
    /// The format's "Viewer" switch is off (Settings > File Formats): `RustView` does not open such files from outside.
    ViewerSwitchedOff,
}

/// Classifies `path` (absolute) against the library and the canonical `root`; indexes a new file below the root.
/// `viewer` = the formats `RustView` opens from outside.
pub fn classify(
    library: &Library,
    root: Option<&Path>,
    mask: FormatMask,
    viewer: FormatMask,
    path: &Path,
) -> OpenedPath {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(e) => return OpenedPath::Unreadable(e.to_string()),
    };
    let canonical = match std::fs::canonicalize(path) {
        Ok(canonical) => canonical,
        Err(e) => return OpenedPath::Unreadable(e.to_string()),
    };
    let root = root.map(normalize_path);
    let below_root = root.as_deref().is_some_and(|r| canonical.starts_with(r));
    let result = if metadata.is_dir() {
        if below_root {
            folder(library, &canonical, root.as_deref())
        } else {
            Ok(OpenedPath::FolderOutsideRoot)
        }
    } else {
        file(library, &canonical, root.as_deref(), below_root, (mask, viewer))
    };
    result.unwrap_or_else(|e| OpenedPath::Unreadable(e.to_string()))
}

fn folder(library: &Library, canonical: &Path, root: Option<&Path>) -> Result<OpenedPath, LibraryError> {
    if let Some(record) = library.folders().get_folder_by_path(canonical)?
        && !record.is_deleted
    {
        return Ok(OpenedPath::Folder {
            folder_id: record.id,
            path: canonical.to_path_buf(),
            registered: false,
        });
    }
    let (record, added) = library.folder_creator().register_existing(canonical, root)?;
    Ok(OpenedPath::Folder {
        folder_id: record.id,
        path: canonical.to_path_buf(),
        registered: added > 0,
    })
}

fn file(
    library: &Library,
    canonical: &Path,
    root: Option<&Path>,
    below_root: bool,
    (mask, viewer): (FormatMask, FormatMask),
) -> Result<OpenedPath, LibraryError> {
    let format = MediaFormat::from_path(canonical);
    if format == MediaFormat::Unknown {
        return Ok(OpenedPath::NotInLibrary(NotInLibrary::NotSupported));
    }
    if !viewer.is_enabled(format) {
        return Ok(OpenedPath::NotInLibrary(NotInLibrary::ViewerSwitchedOff));
    }
    if root.is_none() {
        return Ok(OpenedPath::NotInLibrary(NotInLibrary::NoRoot));
    }
    if !below_root {
        return Ok(OpenedPath::NotInLibrary(NotInLibrary::OutsideRoot));
    }
    if !mask.shows(format) {
        return Ok(OpenedPath::NotInLibrary(NotInLibrary::FormatSwitchedOff));
    }
    let (Some(parent), Some(name)) = (canonical.parent(), canonical.file_name()) else {
        return Ok(OpenedPath::NotInLibrary(NotInLibrary::OutsideRoot));
    };
    let name = name.to_string_lossy().into_owned();
    let (folder, _) = library.folder_creator().register_existing(parent, root)?;
    if let Some(media_id) = medium_named(library, folder.id, &name)? {
        return Ok(OpenedPath::Medium {
            media_id,
            indexed: false,
        });
    }
    let record = library.file_operations().index_single_file(folder.id, &name)?;
    tracing::info!(
        media = %LogObscurer::media(Some(record.id), &record.filename),
        "[SystemViewer] A file below the root joined the library when it was opened"
    );
    Ok(OpenedPath::Medium {
        media_id: record.id,
        indexed: true,
    })
}

/// The live record named `name` in folder `folder_id` (O(media of that folder)); a deleted one counts as unknown (indexing it
/// again refreshes it).
fn medium_named(library: &Library, folder_id: FolderId, name: &str) -> Result<Option<MediaId>, LibraryError> {
    let db = library.raw_db();
    let rtxn = db.env.read_txn()?;
    for id in db.media_by_folder.get(&rtxn, &folder_id)?.unwrap_or_default() {
        if let Some(record) = db.media.get(&rtxn, &id)?
            && record.filename == name
        {
            return Ok((!record.is_deleted).then_some(id));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::FormatPolicy;

    fn picture(path: &Path) {
        let image = image::RgbImage::from_pixel(4, 3, image::Rgb([200, 10, 10]));
        image.save(path).expect("write picture");
    }

    #[test]
    fn files_and_folders_are_classified_against_the_root() {
        let store = tempfile::tempdir().expect("store");
        let disk = tempfile::tempdir().expect("disk");
        let library = Library::open(store.path()).expect("library");
        let root = disk.path().join("root");
        let sub = root.join("sub");
        let outside = disk.path().join("outside");
        std::fs::create_dir_all(&sub).expect("mkdir");
        std::fs::create_dir_all(&outside).expect("mkdir");
        library.folders().add_folder(&root).expect("root record");
        let new_file = sub.join("new.png");
        picture(&new_file);
        picture(&outside.join("far.png"));
        std::fs::write(sub.join("notes.xyz"), b"x").expect("write");
        let mask = FormatPolicy::mask();
        let root = Some(root.as_path());

        // Case B, then case A for the same file.
        let OpenedPath::Medium {
            media_id,
            indexed: true,
        } = classify(&library, root, mask, FormatMask::default(), &new_file)
        else {
            panic!("a new file below the root is indexed");
        };
        assert_eq!(
            classify(&library, root, mask, FormatMask::default(), &new_file),
            OpenedPath::Medium {
                media_id,
                indexed: false
            }
        );
        assert!(matches!(
            classify(&library, root, mask, FormatMask::default(), &sub),
            OpenedPath::Folder { registered: false, .. }
        ));
        assert_eq!(
            classify(&library, root, mask, FormatMask::default(), &outside.join("far.png")),
            OpenedPath::NotInLibrary(NotInLibrary::OutsideRoot)
        );
        assert_eq!(
            classify(&library, None, mask, FormatMask::default(), &outside.join("far.png")),
            OpenedPath::NotInLibrary(NotInLibrary::NoRoot)
        );
        assert_eq!(
            classify(&library, root, mask, FormatMask::default(), &sub.join("notes.xyz")),
            OpenedPath::NotInLibrary(NotInLibrary::NotSupported)
        );
        assert_eq!(
            classify(&library, root, mask, FormatMask::default(), &outside),
            OpenedPath::FolderOutsideRoot
        );
        // Case G: the format's Viewer switch is off, inside the root as outside.
        let no_png = FormatMask::default().with(MediaFormat::from_path(&new_file), false);
        for path in [new_file.clone(), outside.join("far.png")] {
            assert_eq!(
                classify(&library, root, mask, no_png, &path),
                OpenedPath::NotInLibrary(NotInLibrary::ViewerSwitchedOff)
            );
        }
        assert!(matches!(
            classify(&library, root, mask, FormatMask::default(), &sub.join("gone.png")),
            OpenedPath::Unreadable(_)
        ));
    }

    #[test]
    fn a_link_into_the_root_counts_as_inside() {
        let store = tempfile::tempdir().expect("store");
        let disk = tempfile::tempdir().expect("disk");
        let library = Library::open(store.path()).expect("library");
        let root = disk.path().join("root");
        std::fs::create_dir_all(&root).expect("mkdir");
        library.folders().add_folder(&root).expect("root record");
        let file = root.join("a.png");
        picture(&file);
        let link = disk.path().join("link.png");
        std::os::unix::fs::symlink(&file, &link).expect("symlink");
        assert!(matches!(
            classify(
                &library,
                Some(&root),
                FormatPolicy::mask(),
                FormatMask::default(),
                &link
            ),
            OpenedPath::Medium { indexed: true, .. }
        ));
    }
}
