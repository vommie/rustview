//! Reading and sorting the list of a viewer tab on a worker: one read of the opened file's folder (the user opened a file
//! there, so the folder is read once, inside the library as outside), joined with the library's records when the folder
//! belongs to the library, or the files opened together; sizes, times and photo dates only when the order needs them.
//! The folder decides what is listed: a file the library does not know yet is listed, a record whose file is gone is not.
//! The result goes back to the UI thread (`super::list_ready`); a newer read or pick makes it stale.

use crate::ui::system_open::{self, SystemOpenContext};
use crate::viewer::types::TabId;
use rustview_core::library::Library;
use rustview_core::library::loose;
use rustview_core::library::models::MediaId;
use rustview_core::media::FormatMask;
use rustview_core::query::paging_list::{ListContent, ListEntry, ListSort, PagingList, read, taken};
use rustview_core::settings::LogObscurer;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// Where a viewer tab's list comes from.
pub enum Source {
    /// The folder of the opened file (`path`, as it was opened).
    Folder(PathBuf),
    /// The files opened together, each with the medium it became.
    Selection(Vec<ListEntry>),
}

/// Whether sorting `list` by `sort` needs facts that were not read yet.
pub fn needs_reading(list: &PagingList, sort: ListSort) -> bool {
    let entries = list.entries();
    (sort.needs_stats() && entries.iter().any(|e| e.size.is_none() || e.modified.is_none()))
        || (sort == ListSort::Taken && entries.iter().any(|e| !e.taken_read))
}

/// Reads the list of `source` on a worker.
pub fn start(
    context: &SystemOpenContext,
    tab_id: TabId,
    seq: u64,
    shown: MediaId,
    source: Source,
    choice: (ListSort, bool, ListContent),
) {
    let library = context.library.clone();
    let viewer = context.settings.get().formats.viewer_mask();
    spawn(tab_id, seq, choice, move || match source {
        Source::Folder(path) => folder_entries(&library, &path, shown, viewer),
        Source::Selection(entries) => entries,
    });
}

/// Sorts `entries` anew on a worker (after reading what the order needs).
pub fn resort(tab_id: TabId, seq: u64, entries: Vec<ListEntry>, choice: (ListSort, bool, ListContent)) {
    spawn(tab_id, seq, choice, move || entries);
}

fn spawn(
    tab_id: TabId,
    seq: u64,
    (sort, descending, content): (ListSort, bool, ListContent),
    entries: impl FnOnce() -> Vec<ListEntry> + Send + 'static,
) {
    let spawned = std::thread::Builder::new().name("viewer-paging".into()).spawn(move || {
        let started = Instant::now();
        let mut entries = entries();
        let read_ms = started.elapsed().as_millis();
        if sort.needs_stats() {
            read::fill_stats(&mut entries);
        }
        if sort == ListSort::Taken {
            taken::fill(&mut entries);
        }
        let facts_ms = started.elapsed().as_millis() - read_ms;
        let list = PagingList::new(entries, sort, descending, content);
        tracing::info!(
            tab_id,
            files = list.entries().len(),
            read_ms,
            facts_ms,
            total_ms = started.elapsed().as_millis(),
            ?sort,
            "[ViewerPaging] List read and sorted"
        );
        let sent = slint::invoke_from_event_loop(move || {
            system_open::with_context(|context| super::list_ready(context, tab_id, seq, list));
        });
        if let Err(e) = sent {
            tracing::warn!(error = %e, "[ViewerPaging] The list could not reach the UI thread");
        }
    });
    if let Err(e) = spawned {
        tracing::error!(error = %e, "[ViewerPaging] The list of the viewer tab could not be read");
    }
}

/// The media of the folder of `path`, which the tab shows as `shown`: the files of the folder whose format `RustView` opens
/// from outside (`viewer`), with the library's records of the files it knows. The shown file is always in the list.
fn folder_entries(library: &Arc<Library>, path: &Path, shown: MediaId, viewer: FormatMask) -> Vec<ListEntry> {
    let (folder, shown_entry) = if loose::is_loose(shown) {
        let entry = loose::record(shown).map(|record| read::opened(path.to_path_buf(), shown, &record));
        (path.parent().map(Path::to_path_buf), entry)
    } else {
        let record = library.media().get(shown).ok().flatten();
        let resolved = library.resolve_media_path(shown).ok();
        if let (Some(record), Some(resolved)) = (record, resolved) {
            let folder = resolved.parent().map(Path::to_path_buf);
            let entry = folder.as_deref().map(|f| read::from_record(f, &record));
            (folder, entry)
        } else {
            tracing::warn!(
                media_id = shown,
                "[ViewerPaging] The opened medium has no folder in the library"
            );
            (path.parent().map(Path::to_path_buf), None)
        }
    };
    let Some(folder) = folder else {
        return shown_entry.into_iter().collect();
    };
    let mut files = read::from_dir(&folder).unwrap_or_else(|e| {
        tracing::warn!(folder = %LogObscurer::path(&folder), error = %e, "[ViewerPaging] The folder could not be read");
        Vec::new()
    });
    let on_disk = files.len();
    files.retain(|e| viewer.is_enabled(e.format));
    let records = match library.folders().get_folder_by_path(&folder) {
        Ok(Some(record)) if !record.is_deleted => library.media().get_by_folder(record.id).unwrap_or_else(|e| {
            tracing::warn!(folder_id = record.id, error = %e, "[ViewerPaging] The media of the folder could not be read");
            Vec::new()
        }),
        _ => Vec::new(),
    };
    let known = records.len();
    let mut entries = read::with_records(&folder, files, &records);
    if let Some(entry) = shown_entry {
        let shown_path = entry.path.clone();
        entries.retain(|e| e.path != shown_path && e.path != path && e.media_id != Some(shown));
        entries.push(entry);
    }
    tracing::info!(
        media_files = on_disk,
        listed = entries.len(),
        library_records = known,
        "[ViewerPaging] The folder of the opened file was read"
    );
    entries
}
