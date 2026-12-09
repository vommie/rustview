//! Reading and sorting the list of a viewer tab on a worker: the records of a library folder (no drive access), one read
//! of a folder outside the library, or the files opened together; sizes, times and photo dates only when the order needs
//! them. The result goes back to the UI thread (`super::list_ready`); a newer read or pick makes it stale.

use crate::ui::system_open::{self, SystemOpenContext};
use crate::viewer::types::TabId;
use rustview_core::library::Library;
use rustview_core::library::loose;
use rustview_core::library::models::{FolderId, MediaId};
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
    spawn(tab_id, seq, choice, move || match source {
        Source::Folder(path) => folder_entries(&library, &path, shown),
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

/// The media of the folder of `path`, which the tab shows as `shown`: the library's records when the folder belongs to the
/// library, else one read of the folder. The shown file is always in the list.
fn folder_entries(library: &Arc<Library>, path: &Path, shown: MediaId) -> Vec<ListEntry> {
    if !loose::is_loose(shown) {
        let record = library.media().get(shown).ok().flatten();
        let resolved = library.resolve_media_path(shown).ok();
        if let (Some(record), Some(resolved)) = (record, resolved)
            && let Some(folder) = resolved.parent()
        {
            return library_folder(library, record.folder_id, folder);
        }
        tracing::warn!(
            media_id = shown,
            "[ViewerPaging] The opened medium has no folder in the library"
        );
        return Vec::new();
    }
    let Some(folder) = path.parent() else {
        return Vec::new();
    };
    // A folder of the library (the file's format is switched off for it) lists the library's media; any other folder is read.
    let mut entries = match library.folders().get_folder_by_path(folder) {
        Ok(Some(record)) => library_folder(library, record.id, folder),
        _ => read::from_dir(folder).unwrap_or_else(|e| {
            tracing::warn!(folder = %LogObscurer::path(folder), error = %e, "[ViewerPaging] The folder could not be read");
            Vec::new()
        }),
    };
    if let Some(record) = loose::record(shown) {
        entries.retain(|e| e.path != path);
        entries.push(read::opened(path.to_path_buf(), shown, &record));
    }
    entries
}

fn library_folder(library: &Library, folder_id: FolderId, folder: &Path) -> Vec<ListEntry> {
    match library.media().get_by_folder(folder_id) {
        Ok(records) => records.iter().map(|r| read::from_record(folder, r)).collect(),
        Err(e) => {
            tracing::warn!(folder_id, error = %e, "[ViewerPaging] The media of the folder could not be read");
            Vec::new()
        }
    }
}
