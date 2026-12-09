//! A file from outside the library joins it ("Move to Library...", "Copy to Library...", `docs/system_viewer.md` section 6): it
//! is moved or copied into a folder of the library and added as one new record, read from the file itself
//! (`index_single_file`), without a scan of the folder.

use super::FileOperations;
use super::transfer::robust_move_file;
use crate::library::error::LibraryError;
use crate::library::models::{FileConflictItemDetails, FileConflictReport, FileTransferKind, FolderId, MediaRecord};
use crate::media::MediaHasher;
use crate::settings::LogObscurer;
use std::path::{Path, PathBuf};

impl FileOperations<'_> {
    /// Where `filename` lands in folder `folder_id`.
    pub fn adopt_target(&self, folder_id: FolderId, filename: &str) -> Result<PathBuf, LibraryError> {
        let rtxn = self.db.env.read_txn()?;
        let folder = self
            .db
            .folders
            .get(&rtxn, &folder_id)?
            .ok_or(LibraryError::FolderNotFound(folder_id))?;
        Ok(Path::new(&folder.path).join(filename))
    }

    /// The conflict of putting the file `source` (described by `record`, a medium shown without the library) into folder
    /// `folder_id` under its own name: `None` when no file and no record of that name is there.
    pub fn check_adopt_conflict(
        &self,
        source: &Path,
        record: &MediaRecord,
        folder_id: FolderId,
    ) -> Result<Option<FileConflictReport>, LibraryError> {
        let target = self.adopt_target(folder_id, &record.filename)?;
        let known = {
            let rtxn = self.db.env.read_txn()?;
            let mut known = None;
            for id in self.db.media_by_folder.get(&rtxn, &folder_id)?.unwrap_or_default() {
                if let Some(other) = self.db.media.get(&rtxn, &id)?
                    && !other.is_deleted
                    && other.filename.eq_ignore_ascii_case(&record.filename)
                {
                    known = Some(id);
                    break;
                }
            }
            known
        };
        if !target.exists() && known.is_none() {
            return Ok(None);
        }
        let source_details = FileConflictItemDetails {
            media_id: None,
            folder_id: 0,
            folder_path: source
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            filename: record.filename.clone(),
            full_path: source.to_path_buf(),
            file_size: record.file_size,
            modification_time: record.modification_time,
            creation_time: record.creation_time,
            duration_ms: record.duration_ms,
            // The record of a file outside the library has no hash; the dialog compares the contents.
            file_hash: MediaHasher::hash_file(source).unwrap_or(record.file_hash),
            width: record.width,
            height: record.height,
            format: record.format,
            rating: 0,
        };
        let destination = self.probe_file_details(&target, folder_id, known)?;
        Ok(Some(FileConflictReport {
            source: source_details,
            destination,
        }))
    }

    /// Moves or copies `source` into folder `folder_id` as `filename` and adds it to the library. An existing file of that
    /// name is replaced only with `overwrite` (its record is then refreshed from the new file and keeps its rating and tags).
    pub fn adopt_file(
        &self,
        source: &Path,
        folder_id: FolderId,
        filename: &str,
        kind: FileTransferKind,
        overwrite: bool,
    ) -> Result<MediaRecord, LibraryError> {
        super::FilenameValidator::validate(filename)?;
        let target = self.adopt_target(folder_id, filename)?;
        if super::is_same_file_path(source, &target) {
            return Err(LibraryError::FileOperationAlreadyExists(filename.to_owned()));
        }
        if target.exists() && !overwrite {
            return Err(LibraryError::FileOperationAlreadyExists(filename.to_owned()));
        }
        match kind {
            FileTransferKind::Move => {
                if overwrite && target.exists() {
                    std::fs::remove_file(&target)?;
                }
                robust_move_file(source, &target)?;
                super::move_observer::notify(source, &target);
            }
            FileTransferKind::Copy => {
                std::fs::copy(source, &target)?;
            }
        }
        let record = self.index_single_file(folder_id, filename)?;
        tracing::info!(
            media_id = record.id,
            folder_id,
            ?kind,
            overwrite,
            source = %LogObscurer::path(source),
            target = %LogObscurer::path(&target),
            "[FileOperations: Adopt] A file from outside joined the library"
        );
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use crate::library::Library;
    use crate::library::loose::LooseMedium;
    use crate::library::models::{FileTransferKind, MediaRecord};
    use crate::library::opened_path::NotInLibrary;
    use std::path::Path;

    fn picture(path: &Path, red: u8) {
        image::RgbImage::from_pixel(4, 3, image::Rgb([red, 30, 30]))
            .save(path)
            .expect("write picture");
    }

    fn outside_record(path: &Path) -> MediaRecord {
        LooseMedium::inspect(path, path, NotInLibrary::OutsideRoot)
            .expect("inspect")
            .record
    }

    #[test]
    fn a_moved_file_joins_the_library_and_leaves_its_place() {
        let (store, library_dir, outside) = (
            tempfile::tempdir().expect("store"),
            tempfile::tempdir().expect("library"),
            tempfile::tempdir().expect("outside"),
        );
        let library = Library::open(store.path()).expect("library");
        let folder = library.folders().add_folder(library_dir.path()).expect("folder");
        let source = outside.path().join("photo.png");
        picture(&source, 200);
        let ops = library.file_operations();

        assert!(
            ops.check_adopt_conflict(&source, &outside_record(&source), folder.id)
                .expect("check")
                .is_none()
        );
        let record = ops
            .adopt_file(&source, folder.id, "photo.png", FileTransferKind::Move, false)
            .expect("move");
        assert_eq!(record.folder_id, folder.id);
        assert_eq!((record.width, record.height), (4, 3));
        assert!(!source.exists());
        assert!(library_dir.path().join("photo.png").exists());
        assert_eq!(
            library.media().get_by_hash(&record.file_hash).expect("hash").len(),
            1,
            "the hash index knows the new record"
        );
    }

    #[test]
    fn a_copy_keeps_the_original_and_a_name_conflict_is_reported() {
        let (store, library_dir, outside) = (
            tempfile::tempdir().expect("store"),
            tempfile::tempdir().expect("library"),
            tempfile::tempdir().expect("outside"),
        );
        let library = Library::open(store.path()).expect("library");
        let folder = library.folders().add_folder(library_dir.path()).expect("folder");
        let source = outside.path().join("photo.png");
        picture(&source, 200);
        picture(&library_dir.path().join("photo.png"), 10);
        let ops = library.file_operations();
        let known = ops.index_single_file(folder.id, "photo.png").expect("known");

        let conflict = ops
            .check_adopt_conflict(&source, &outside_record(&source), folder.id)
            .expect("check")
            .expect("a conflict");
        assert_eq!(conflict.destination.media_id, Some(known.id));
        assert!(
            ops.adopt_file(&source, folder.id, "photo.png", FileTransferKind::Copy, false)
                .is_err(),
            "nothing is replaced without the user's word"
        );
        let renamed = ops
            .adopt_file(&source, folder.id, "photo-1.png", FileTransferKind::Copy, false)
            .expect("copy");
        assert!(source.exists());
        assert_ne!(renamed.id, known.id);
        let replaced = ops
            .adopt_file(&source, folder.id, "photo.png", FileTransferKind::Copy, true)
            .expect("overwrite");
        assert_eq!(replaced.id, known.id, "the known record stays and is refreshed");
        assert_eq!(replaced.file_hash, renamed.file_hash);
    }
}
