//! Paging through the folder of a file opened from outside (`docs/system_viewer.md`, section 7). A viewer tab (a tab that
//! `ui::system_open` made for a file handed in by the desktop) keeps a paging list (`rustview_core::query::paging_list`):
//! the media of its folder (the library's records for a folder of the library, one read of the folder otherwise) or the
//! files opened together. The list is read on a worker, so the opened file shows at once and paging starts when the list
//! is there, however long a network folder takes. Its tab toolbar shows the position and picks the order and the content;
//! the keys of the area "Viewer Tab" and the wheel over a picture page (`page`). Tabs of the library never page.

mod build;
mod page;

pub use build::Source;
pub use page::{Step, page};

use crate::ui::MainWindow;
use crate::ui::system_open::{self, SystemOpenContext};
use crate::ui::tabs::BridgeViewerTabs;
use crate::viewer::types::TabId;
use rustview_core::library::models::MediaId;
use rustview_core::media::MediaType;
use rustview_core::query::paging_list::{ListContent, ListSort, PagingList};
use rustview_core::util::cast::SaturatingAs;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// The paging state of one viewer tab.
struct TabPaging {
    list: PagingList,
    /// The medium the tab shows; its place is looked up, so sorting and skipping never lose it.
    shown: MediaId,
    /// The list is read or sorted on a worker: paging waits for it.
    loading: bool,
    /// Counts the list reads and page requests; a worker's result applies only when it is the newest.
    seq: u64,
    /// The files opened together (not a folder).
    selection: bool,
    /// The last step went back: the pre-cache looks that way first.
    backward: bool,
}

thread_local! {
    static TABS: RefCell<HashMap<TabId, TabPaging>> = RefCell::new(HashMap::new());
    /// A pre-cache plan waits for the next turn of the event loop (several changes in one turn plan once).
    static PRECACHE_QUEUED: Cell<bool> = const { Cell::new(false) };
    /// The order and content chosen last: a new viewer tab starts with them (for this run of the application).
    static CHOICE: Cell<(ListSort, bool, ListContent)> = const { Cell::new((ListSort::Name, false, ListContent::Both)) };
}

/// Whether the tab `tab_id` pages (a viewer tab with a list).
pub fn pages(tab_id: i32) -> bool {
    TabId::try_from(tab_id).is_ok_and(has_list)
}

/// Whether the tab `tab_id` has a paging list.
pub fn has_list(tab_id: TabId) -> bool {
    TABS.with(|tabs| tabs.borrow().contains_key(&tab_id))
}

/// Wires the toolbar and the wheel of the tab view (UI thread, once).
pub fn bind(window: &MainWindow) {
    window.on_viewer_page_wheel(|delta| {
        tracing::debug!(delta, "[ViewerPaging] Wheel over the picture");
        // Down is negative; a zero step (the first event of a smooth scroll on X11) pages nowhere.
        if delta < 0.0 {
            page(Step::Forward);
        } else if delta > 0.0 {
            page(Step::Back);
        }
    });
    window.on_viewer_sort_selected(|index| {
        let sort = ListSort::ALL
            .get(index.saturating_as::<usize>())
            .copied()
            .unwrap_or_default();
        rearrange(|choice| choice.0 = sort);
    });
    window.on_viewer_sort_direction(|| rearrange(|choice| choice.1 = !choice.1));
    window.on_viewer_content_selected(|index| {
        let content = ListContent::ALL
            .get(index.saturating_as::<usize>())
            .copied()
            .unwrap_or_default();
        rearrange(|choice| choice.2 = content);
    });
    window.on_viewer_split_selection(|| {
        system_open::with_context(split_selection);
    });
}

/// Starts the list of the viewer tab `tab_id`, which shows `shown` (read on a worker; the tab pages once it is there).
pub fn attach(context: &SystemOpenContext, tab_id: TabId, shown: MediaId, source: Source) {
    let (sort, descending, content) = CHOICE.with(Cell::get);
    let selection = matches!(source, Source::Selection(_));
    let seq = TABS.with(|tabs| {
        let mut tabs = tabs.borrow_mut();
        let seq = tabs.get(&tab_id).map_or(0, |t| t.seq + 1);
        tabs.insert(
            tab_id,
            TabPaging {
                list: PagingList::new(Vec::new(), sort, descending, content),
                shown,
                loading: true,
                seq,
                selection,
                backward: false,
            },
        );
        seq
    });
    sync_toolbar(&context.window, Some(tab_id));
    build::start(context, tab_id, seq, shown, source, (sort, descending, content));
}

/// The list the worker read, sorted (UI thread).
fn list_ready(context: &SystemOpenContext, tab_id: TabId, seq: u64, list: PagingList) {
    let stored = TABS.with(|tabs| {
        let mut tabs = tabs.borrow_mut();
        let Some(paging) = tabs.get_mut(&tab_id).filter(|p| p.seq == seq) else {
            return false;
        };
        paging.list = list;
        paging.loading = false;
        // The shown file is in the list even when the content leaves it out: the content switches to both.
        if paging.list.position_of_media(paging.shown).is_none() && paging.list.content() != ListContent::Both {
            paging.list.set_content(ListContent::Both);
        }
        tracing::info!(
            tab_id,
            files = paging.list.len(),
            position = ?paging.list.position_of_media(paging.shown),
            "[ViewerPaging] The list of the viewer tab is ready"
        );
        true
    });
    if stored && context.tab_manager.active_tab_id() == Some(tab_id) {
        sync_toolbar(&context.window, Some(tab_id));
    }
}

/// Sorts or filters the shown tab's list anew after a pick in its toolbar; the choice is kept for new viewer tabs.
fn rearrange(change: impl FnOnce(&mut (ListSort, bool, ListContent))) {
    system_open::with_context(|context| {
        let Some(tab_id) = context.tab_manager.active_tab_id() else {
            return;
        };
        let mut choice = TABS.with(|tabs| {
            tabs.borrow()
                .get(&tab_id)
                .map(|p| (p.list.sort(), p.list.descending(), p.list.content()))
        });
        let Some(choice) = choice.as_mut() else { return };
        change(choice);
        let choice = *choice;
        CHOICE.with(|c| c.set(choice));
        let pending = TABS.with(|tabs| {
            let mut tabs = tabs.borrow_mut();
            let paging = tabs.get_mut(&tab_id)?;
            paging.list.set_content(choice.2);
            if build::needs_reading(&paging.list, choice.0) {
                paging.seq += 1;
                paging.loading = true;
                return Some((paging.seq, paging.list.entries().to_vec()));
            }
            paging.list.set_sort(choice.0, choice.1);
            None
        });
        tracing::info!(tab_id, sort = ?choice.0, descending = choice.1, content = ?choice.2, "[ViewerPaging] Order changed");
        if let Some((seq, entries)) = pending {
            build::resort(tab_id, seq, entries, choice);
        }
        sync_toolbar(&context.window, Some(tab_id));
    });
}

/// Shows the paging part of the tab toolbar for the shown tab `active` (or hides it).
pub fn sync_toolbar(window: &MainWindow, active: Option<TabId>) {
    let shown = TABS.with(|tabs| {
        let tabs = tabs.borrow();
        let paging = tabs.get(&active?)?;
        let list = &paging.list;
        let position = if paging.loading && list.is_empty() {
            "...".to_owned()
        } else {
            match list.position_of_media(paging.shown) {
                Some(index) => format!("{} / {}", index + 1, list.len()),
                None => format!("- / {}", list.len()),
            }
        };
        let sort = ListSort::ALL.iter().position(|&s| s == list.sort()).unwrap_or(0);
        let content = ListContent::ALL.iter().position(|&c| c == list.content()).unwrap_or(0);
        Some((position, sort, list.descending(), content, paging.selection))
    });
    match shown {
        Some((position, sort, descending, content, selection)) => {
            window.set_viewer_paging(true);
            window.set_viewer_position(position.into());
            window.set_viewer_sort_idx(sort.saturating_as::<i32>());
            window.set_viewer_sort_descending(descending);
            window.set_viewer_content_idx(content.saturating_as::<i32>());
            window.set_viewer_selection(selection);
            queue_precache();
        }
        None => window.set_viewer_paging(false),
    }
}

/// Plans the pre-cache of the shown viewer tab on the next turn of the event loop, when no lock is held.
fn queue_precache() {
    if crate::viewer::precache::count() == 0 || PRECACHE_QUEUED.with(|q| q.replace(true)) {
        return;
    }
    let queued = slint::invoke_from_event_loop(|| {
        PRECACHE_QUEUED.with(|q| q.set(false));
        system_open::with_context(plan_precache);
    });
    if queued.is_err() {
        PRECACHE_QUEUED.with(|q| q.set(false));
    }
}

/// The pictures around the shown file of the active viewer tab, in the order the pre-cache decodes them.
fn plan_precache(context: &SystemOpenContext) {
    use crate::viewer::precache::{self, Key};
    let count = precache::count();
    let Some(tab_id) = context.tab_manager.active_tab_id() else {
        return;
    };
    if count == 0 || !has_list(tab_id) {
        return;
    }
    let Some(instance) = context.tab_manager.tab_instance(tab_id) else {
        return;
    };
    let (width, height) = instance.lock().image_decode_size();
    let keys = TABS.with(|tabs| {
        let tabs = tabs.borrow();
        let paging = tabs.get(&tab_id).filter(|p| !p.loading)?;
        let list = &paging.list;
        let shown = list.position_of_media(paging.shown)?;
        let is_picture = |p: usize| list.get(p).is_some_and(|e| e.media_type == MediaType::Image);
        let keys: Vec<Key> = precache::positions(shown, list.len(), count, paging.backward, is_picture)
            .into_iter()
            .filter_map(|p| list.get(p))
            .map(|e| Key {
                path: e.path.clone(),
                width,
                height,
            })
            .collect();
        Some(keys)
    });
    if let Some(keys) = keys {
        precache::plan(keys);
    }
}

/// The file of medium `old` joined the library as `new` (`ui::adopt`): every list that has it pages to the library medium,
/// a moved file at its new place (`moved_to`), and a tab that shows it keeps its position.
pub fn adopted(old: MediaId, new: MediaId, moved_to: Option<&std::path::Path>) {
    TABS.with(|tabs| {
        for paging in tabs.borrow_mut().values_mut() {
            paging.list.adopted(old, new, moved_to);
            if paging.shown == old {
                paging.shown = new;
            }
        }
    });
}

/// The viewer tab made last of those still open (`open` = the tabs there are now): the one "the last viewer tab" means.
pub fn last_viewer_tab(open: &[TabId]) -> Option<TabId> {
    TABS.with(|tabs| tabs.borrow().keys().copied().filter(|id| open.contains(id)).max())
}

/// Forgets the lists of tabs that are closed (`open` = the tabs there are now); without a viewer tab the pre-cache is emptied.
pub fn retain(open: &[TabId]) {
    let none_left = TABS.with(|tabs| {
        let mut tabs = tabs.borrow_mut();
        tabs.retain(|id, _| open.contains(id));
        tabs.is_empty()
    });
    if none_left {
        crate::viewer::precache::clear();
    }
}

/// "Open each in its own tab": every other file of the shown tab's selection gets a tab of its own in the background, and the
/// tab keeps its file without a list.
fn split_selection(context: &SystemOpenContext) {
    let Some(tab_id) = context.tab_manager.active_tab_id() else {
        return;
    };
    let Some(paging) = TABS.with(|tabs| tabs.borrow_mut().remove(&tab_id)) else {
        return;
    };
    let ids: Vec<MediaId> = (0..paging.list.len())
        .filter_map(|i| paging.list.get(i).and_then(|e| e.media_id))
        .filter(|&id| id != paging.shown)
        .collect();
    for &id in &ids {
        if let Err(e) = context.tab_manager.open_media_in_background(id, true) {
            tracing::warn!(media_id = id, error = %e, "[ViewerPaging] A file of the selection could not get a tab");
        }
    }
    tracing::info!(
        tab_id,
        tabs = ids.len(),
        "[ViewerPaging] The selection was split into tabs"
    );
    BridgeViewerTabs::sync_ui(
        &context.window,
        &context.tab_manager,
        &context.library,
        &context.settings,
        &context.state,
    );
}
