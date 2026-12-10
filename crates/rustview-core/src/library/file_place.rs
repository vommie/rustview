//! Where a file lies, as far as changing it matters (`docs/system_viewer.md`, section 11): a folder the user may not write
//! (a DVD, a mounted ISO, `/usr/share`), the Trash, or a temporary folder (mail attachments, downloads of a browser, the copies
//! KIO makes of remote files). Read when a file is opened from outside and right before a save, rename or delete (explicit
//! user actions); the UI shows the stored answer without touching the drive.

use rustix::fs::{Access, access};
use std::path::{Component, Path, PathBuf};

/// The facts of a file's place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FilePlace {
    /// Its folder cannot be written: nothing can be saved, renamed or deleted there.
    pub read_only: bool,
    /// It is in a Trash (`$XDG_DATA_HOME/Trash/files` or the Trash of another drive).
    pub in_trash: bool,
    /// It is in a folder that the system or another program empties (`/tmp`, the runtime or cache folder).
    pub temporary: bool,
}

/// The folders that decide it.
#[derive(Debug, Clone, Default)]
pub struct PlaceDirs {
    pub trash: Vec<PathBuf>,
    pub temporary: Vec<PathBuf>,
}

impl PlaceDirs {
    /// The folders of this user (XDG base directories with their fallbacks).
    pub fn of_user() -> Self {
        let base = directories::BaseDirs::new();
        let mut temporary = vec![PathBuf::from("/tmp"), PathBuf::from("/var/tmp"), std::env::temp_dir()];
        let mut trash = Vec::new();
        if let Some(base) = &base {
            trash.push(base.data_dir().join("Trash/files"));
            temporary.push(base.cache_dir().to_path_buf());
            if let Some(runtime) = base.runtime_dir() {
                temporary.push(runtime.to_path_buf());
            }
        }
        temporary.sort();
        temporary.dedup();
        Self { trash, temporary }
    }
}

impl FilePlace {
    /// The place of the file `path` (its links resolved): asks the operating system whether its folder can be written.
    pub fn of(path: &Path) -> Self {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let writable = canonical
            .parent()
            .is_some_and(|folder| access(folder, Access::WRITE_OK | Access::EXEC_OK).is_ok());
        Self::decide(&canonical, &PlaceDirs::of_user(), writable)
    }

    /// The place of `canonical` for the given folders (pure).
    pub fn decide(canonical: &Path, dirs: &PlaceDirs, folder_writable: bool) -> Self {
        Self {
            read_only: !folder_writable,
            in_trash: dirs.trash.iter().any(|t| canonical.starts_with(t)) || in_drive_trash(canonical),
            temporary: dirs.temporary.iter().any(|t| canonical.starts_with(t)),
        }
    }

    /// Why the file cannot be renamed, `None` when it can.
    pub fn rename_refusal(self) -> Option<&'static str> {
        if self.in_trash {
            Some("The file is in the Trash; restore it first to rename it")
        } else if self.read_only {
            Some("The folder of this file is read-only")
        } else {
            None
        }
    }

    /// Why the file cannot be deleted, `None` when it can.
    pub fn delete_refusal(self) -> Option<&'static str> {
        if self.in_trash {
            Some("The file is in the Trash already")
        } else if self.read_only {
            Some("The folder of this file is read-only")
        } else {
            None
        }
    }

    /// Why the picture cannot be saved over the original (a copy can be), `None` when it can.
    pub fn save_refusal(self) -> Option<&'static str> {
        self.read_only
            .then_some("The folder of this picture is read-only: save a copy somewhere else.")
    }

    /// The hint after saving into a temporary folder, `None` elsewhere.
    pub fn temporary_hint(self) -> Option<&'static str> {
        self.temporary
            .then_some("it is in a temporary folder that the system may empty; Save As keeps a copy elsewhere")
    }
}

/// The Trash of another drive: `<top>/.Trash-<uid>/files/...` or `<top>/.Trash/<uid>/files/...` (freedesktop.org Trash spec).
fn in_drive_trash(path: &Path) -> bool {
    let names: Vec<&str> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => n.to_str(),
            _ => None,
        })
        .collect();
    names.windows(2).any(|w| w[0].starts_with(".Trash-") && w[1] == "files")
        || names
            .windows(3)
            .any(|w| w[0] == ".Trash" && w[1].bytes().all(|b| b.is_ascii_digit()) && w[2] == "files")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs() -> PlaceDirs {
        PlaceDirs {
            trash: vec![PathBuf::from("/home/me/.local/share/Trash/files")],
            temporary: vec![PathBuf::from("/tmp"), PathBuf::from("/run/user/1000")],
        }
    }

    #[test]
    fn trash_temporary_and_read_only_places_are_told_apart() {
        let plain = FilePlace::decide(Path::new("/home/me/Pictures/a.jpg"), &dirs(), true);
        assert_eq!(plain, FilePlace::default());
        assert_eq!(plain.rename_refusal(), None);
        assert_eq!(plain.delete_refusal(), None);
        assert_eq!(plain.save_refusal(), None);
        assert_eq!(plain.temporary_hint(), None);

        let trash = FilePlace::decide(Path::new("/home/me/.local/share/Trash/files/a.jpg"), &dirs(), true);
        assert!(trash.in_trash);
        assert_eq!(trash.delete_refusal(), Some("The file is in the Trash already"));
        assert!(trash.rename_refusal().is_some());
        assert_eq!(trash.save_refusal(), None, "a picture in the Trash can still be saved");

        for path in [
            "/media/usb/.Trash-1000/files/a.jpg",
            "/media/usb/.Trash/1000/files/a.jpg",
        ] {
            assert!(FilePlace::decide(Path::new(path), &dirs(), true).in_trash, "{path}");
        }
        assert!(!FilePlace::decide(Path::new("/media/usb/.Trash-notes/a.jpg"), &dirs(), true).in_trash);

        let temp = FilePlace::decide(Path::new("/tmp/mail-123/a.jpg"), &dirs(), true);
        assert!(temp.temporary && !temp.read_only);
        assert!(temp.temporary_hint().is_some());
        assert!(!FilePlace::decide(Path::new("/tmpfiles/a.jpg"), &dirs(), true).temporary);

        let dvd = FilePlace::decide(Path::new("/run/media/me/DVD/a.jpg"), &dirs(), false);
        assert!(dvd.read_only);
        assert_eq!(dvd.rename_refusal(), Some("The folder of this file is read-only"));
        assert_eq!(dvd.delete_refusal(), Some("The folder of this file is read-only"));
        assert!(dvd.save_refusal().is_some());
    }

    #[test]
    fn a_real_folder_is_writable_and_the_drive_is_asked() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("a.jpg");
        std::fs::write(&file, b"x").expect("write");
        assert!(!FilePlace::of(&file).read_only);
    }
}
