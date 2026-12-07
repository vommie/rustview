use super::error::ThumbnailError;
use super::types::{ThumbnailFormat, ThumbnailLocation, ThumbnailStorageStats};
use crate::library::Library;
use crate::util::cast::{Az, SaturatingAs};
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(unix)]
use std::os::unix::fs::FileExt;

#[cfg(windows)]
use std::os::windows::fs::FileExt;

pub const PACK_MAX_SIZE: u64 = 64 * 1024 * 1024; // 64 MiB per binary pack file

/// The lock file every process that appends to the packs holds while it appends (the running app and a `rustview api`
/// call that regenerates a thumbnail share one cache folder). Not a pack: `pack_stem` ignores it.
const APPEND_LOCK_FILE: &str = "pack.lock";

struct PackWriter {
    pack_id: u32,
    file: File,
    current_size: u64,
}

pub struct PackStore {
    base_dir: PathBuf,
    writer: Mutex<PackWriter>,
    /// Held (`flock`, exclusive) around every append, so two processes never write at the same offset.
    append_lock: File,
    readers: RwLock<HashMap<u32, Arc<File>>>,
}

/// The id part of a pack file name (`pack-<id>.bin`); `None` for every other file in the cache directory.
fn pack_stem(file_name: &str) -> Option<&str> {
    file_name.strip_prefix("pack-")?.strip_suffix(".bin")
}

impl PackStore {
    pub fn open(base_dir: &Path) -> Result<Self, ThumbnailError> {
        std::fs::create_dir_all(base_dir)?;

        let mut latest_id = 0;
        for entry in std::fs::read_dir(base_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(stem) = pack_stem(&name)
                && let Ok(id) = stem.parse::<u32>()
            {
                latest_id = latest_id.max(id);
            }
        }

        let pack_path = base_dir.join(format!("pack-{latest_id:06}.bin"));
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&pack_path)?;

        let current_size = file.seek(SeekFrom::End(0))?;

        let writer = PackWriter {
            pack_id: latest_id,
            file,
            current_size,
        };
        let append_lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(base_dir.join(APPEND_LOCK_FILE))?;

        Ok(Self {
            base_dir: base_dir.to_path_buf(),
            writer: Mutex::new(writer),
            append_lock,
            readers: RwLock::new(HashMap::new()),
        })
    }

    fn pack_path(&self, pack_id: u32) -> PathBuf {
        self.base_dir.join(format!("pack-{pack_id:06}.bin"))
    }

    fn get_or_open_reader(&self, pack_id: u32) -> Result<Arc<File>, ThumbnailError> {
        {
            let readers = self.readers.read();
            if let Some(file) = readers.get(&pack_id) {
                return Ok(file.clone());
            }
        }

        let path = self.pack_path(pack_id);
        let file = Arc::new(File::open(&path)?);
        self.readers.write().insert(pack_id, file.clone());
        Ok(file)
    }

    /// Appends one compressed thumbnail and returns where it is. Safe across threads (the writer mutex) and across processes:
    /// the append lock is held while the end of the pack is read and the bytes are written, and the end is read from the
    /// file each time (another process may have appended or rotated to a newer pack since), never from a cached size.
    pub fn append(&self, compressed_bytes: &[u8]) -> Result<ThumbnailLocation, ThumbnailError> {
        let len = compressed_bytes.len().saturating_as::<u32>();

        let mut writer = self.writer.lock();
        self.append_lock.lock()?;
        let result = self.append_locked(&mut writer, compressed_bytes, len);
        if let Err(e) = self.append_lock.unlock() {
            tracing::warn!(error = %e, "[PackStore] The append lock could not be released");
        }
        result
    }

    fn append_locked(
        &self,
        writer: &mut PackWriter,
        compressed_bytes: &[u8],
        len: u32,
    ) -> Result<ThumbnailLocation, ThumbnailError> {
        // Another process may have rotated to a newer pack: follow it, so packs are filled in order.
        while self.pack_path(writer.pack_id.saturating_add(1)).exists() {
            writer.pack_id = writer.pack_id.saturating_add(1);
            writer.file = self.open_pack_for_append(writer.pack_id)?;
            tracing::debug!(
                pack_id = writer.pack_id,
                "[PackStore] Following a pack another process rotated to"
            );
        }
        writer.current_size = writer.file.seek(SeekFrom::End(0))?;

        if writer.current_size + u64::from(len) > PACK_MAX_SIZE {
            writer.pack_id += 1;
            writer.file = self.open_pack_for_append(writer.pack_id)?;
            writer.current_size = writer.file.seek(SeekFrom::End(0))?;
            tracing::info!(new_pack_id = writer.pack_id, "Rotated to new Pack container.");
        }

        let offset = writer.current_size;
        writer.file.write_all(compressed_bytes)?;
        writer.current_size += u64::from(len);

        Ok(ThumbnailLocation {
            pack_id: writer.pack_id,
            offset,
            length: len,
        })
    }

    fn open_pack_for_append(&self, pack_id: u32) -> Result<File, ThumbnailError> {
        Ok(OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.pack_path(pack_id))?)
    }

    /// Reads compressed thumbnail slice via high-speed atomic pread syscalls.
    pub fn read(&self, location: ThumbnailLocation) -> Result<Vec<u8>, ThumbnailError> {
        let reader = self.get_or_open_reader(location.pack_id)?;

        let file_len = reader.metadata()?.len();
        let required_end = location.offset + u64::from(location.length);

        if required_end > file_len {
            return Err(ThumbnailError::PackOutOfBounds {
                pack_id: location.pack_id,
                offset: location.offset,
                length: location.length,
            });
        }

        let mut buffer = vec![0u8; location.length as usize];
        read_exact_at(&reader, &mut buffer, location.offset)?;

        // Sniff and validate format header (WebP or JPEG)
        if ThumbnailFormat::detect(&buffer).is_none() {
            return Err(ThumbnailError::Ffmpeg(format!(
                "Corrupted thumbnail header in pack {} at offset {}: magic bytes {:02X}{:02X}",
                location.pack_id,
                location.offset,
                buffer.first().copied().unwrap_or(0),
                buffer.get(1).copied().unwrap_or(0)
            )));
        }

        Ok(buffer)
    }

    /// Calculates the current storage footprint of all binary pack files on disk in bytes.
    pub fn total_storage_bytes(&self) -> u64 {
        let mut total = 0u64;
        if let Ok(entries) = std::fs::read_dir(&self.base_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if pack_stem(&name).is_some()
                    && let Ok(meta) = entry.metadata()
                {
                    total += meta.len();
                }
            }
        }
        total
    }

    /// Counts the total number of binary pack containers currently in the cache directory.
    pub fn pack_file_count(&self) -> usize {
        let mut count = 0;
        if let Ok(entries) = std::fs::read_dir(&self.base_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if pack_stem(&name).is_some() {
                    count += 1;
                }
            }
        }
        count
    }

    /// Computes full storage metrics across binary pack containers and LMDB database tables.
    pub fn storage_stats(&self, library: &Library) -> ThumbnailStorageStats {
        let pack_total_bytes = self.total_storage_bytes();
        let pack_files_count = self.pack_file_count();
        let pack_total_mb = pack_total_bytes.az::<f64>() / (1024.0 * 1024.0);

        let (lmdb_thumbnails_count, lmdb_previews_count, lmdb_preview_frames_count) = {
            if let Ok(rtxn) = library.raw_db().env.read_txn() {
                let thumb_count = library
                    .raw_db()
                    .thumbnails
                    .len(&rtxn)
                    .unwrap_or(0)
                    .saturating_as::<usize>();
                let prev_count = library
                    .raw_db()
                    .video_previews
                    .len(&rtxn)
                    .unwrap_or(0)
                    .saturating_as::<usize>();
                let mut preview_frames = 0usize;
                if let Ok(iter) = library.raw_db().video_previews.iter(&rtxn) {
                    for entry in iter.flatten() {
                        let (_, rec) = entry;
                        preview_frames += rec.frame_locations.len();
                    }
                }
                (thumb_count, prev_count, preview_frames)
            } else {
                (0, 0, 0)
            }
        };

        // Determine LMDB data file size on disk
        let lmdb_data_bytes = {
            let lmdb_path = library.raw_db().env.path();
            let data_file = lmdb_path.join("data.mdb");
            if let Ok(meta) = std::fs::metadata(&data_file) {
                meta.len()
            } else if let Ok(meta) = std::fs::metadata(lmdb_path) {
                meta.len()
            } else {
                0
            }
        };

        let lmdb_data_mb = lmdb_data_bytes.az::<f64>() / (1024.0 * 1024.0);
        let total_cache_bytes = pack_total_bytes + lmdb_data_bytes;
        let total_cache_mb = total_cache_bytes.az::<f64>() / (1024.0 * 1024.0);

        ThumbnailStorageStats {
            pack_files_count,
            pack_total_bytes,
            pack_total_mb,
            lmdb_thumbnails_count,
            lmdb_previews_count,
            lmdb_preview_frames_count,
            lmdb_data_bytes,
            lmdb_data_mb,
            total_cache_bytes,
            total_cache_mb,
        }
    }
}

fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> Result<(), std::io::Error> {
    #[cfg(unix)]
    {
        file.read_exact_at(buf, offset)
    }
    #[cfg(windows)]
    {
        file.seek_read(buf, offset)?;
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        use std::io::Read;
        let mut f = file;
        f.seek(SeekFrom::Start(offset))?;
        f.read_exact(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake JPEG of `len` bytes whose body is `fill` (the store checks only the magic bytes).
    fn jpeg(fill: u8, len: usize) -> Vec<u8> {
        let mut bytes = vec![fill; len];
        bytes[0] = 0xFF;
        bytes[1] = 0xD8;
        bytes
    }

    #[test]
    fn two_stores_on_one_folder_never_overwrite_each_other() {
        // Two stores on one folder stand for the running app and a `rustview api` call: each opened the pack when it
        // started, so a size remembered from then would make the second writer overwrite the first one's bytes.
        let dir = tempfile::tempdir().expect("temp dir");
        let app = PackStore::open(dir.path()).expect("open app store");
        let cli = PackStore::open(dir.path()).expect("open cli store");

        let a = app.append(&jpeg(1, 100)).expect("append a");
        let b = cli.append(&jpeg(2, 200)).expect("append b");
        let c = app.append(&jpeg(3, 300)).expect("append c");

        assert_eq!(a.offset, 0);
        assert_eq!(b.offset, 100, "the second store appends after the first one's bytes");
        assert_eq!(c.offset, 300, "the first store appends after the second one's bytes");
        assert_eq!(app.read(a).expect("read a"), jpeg(1, 100));
        assert_eq!(app.read(b).expect("read b"), jpeg(2, 200));
        assert_eq!(cli.read(c).expect("read c"), jpeg(3, 300));
    }

    #[test]
    fn a_store_follows_a_pack_another_store_rotated_to() {
        let dir = tempfile::tempdir().expect("temp dir");
        let app = PackStore::open(dir.path()).expect("open app store");
        let cli = PackStore::open(dir.path()).expect("open cli store");
        // The other process filled pack 0 and went on in pack 1.
        let big = usize::try_from(PACK_MAX_SIZE - 10).expect("pack size fits");
        cli.append(&jpeg(4, big)).expect("fill pack 0");
        let in_one = cli.append(&jpeg(5, 50)).expect("rotate to pack 1");
        assert_eq!(in_one.pack_id, 1);

        let next = app.append(&jpeg(6, 20)).expect("append after the rotation");
        assert_eq!((next.pack_id, next.offset), (1, 50));
        assert_eq!(cli.read(next).expect("read"), jpeg(6, 20));
        assert!(!dir.path().join("pack-000002.bin").exists());
    }
}
