//! One page step of a viewer tab: the next file of its list in the chosen direction. The file is looked at on a worker (a
//! file of the library: is it still there; a file outside it: its facts, as a loose medium), files that are gone are skipped
//! and dropped from the list, then the UI thread puts the found file into the tab's tile (`ViewerTabManager::page_tab`). A
//! sticky medium stays (its button flashes), unsaved edits are asked about first (`close_guard`).

use super::{TABS, sync_toolbar};
use crate::ui::multiview::tab_host;
use crate::ui::system_open::{self, SystemOpenContext};
use crate::ui::tabs::BridgeViewerTabs;
use crate::viewer::edit::unsaved::CloseReason;
use crate::viewer::manager::Paged;
use crate::viewer::multiview::hint::HintKind;
use crate::viewer::types::TabId;
use rustview_core::library::Library;
use rustview_core::library::loose::{self, LooseMedium};
use rustview_core::library::models::MediaId;
use rustview_core::library::opened_path::NotInLibrary;
use rustview_core::query::paging_list::ListEntry;
use std::path::PathBuf;
use std::sync::Arc;

/// How many files a step looks at before it gives up (all of them gone).
const MAX_CANDIDATES: usize = 64;

/// A page step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Back,
    Forward,
    First,
    Last,
}

/// Pages the shown viewer tab; `false` when it has no list (the key goes on to the next area).
pub fn page(step: Step) -> bool {
    system_open::with_context(|context| page_in(context, step)).unwrap_or(false)
}

/// What a step looks at: the files from the target on, in the direction of the step.
struct Request {
    tab_id: TabId,
    seq: u64,
    candidates: Vec<ListEntry>,
    reason: NotInLibrary,
}

/// What a key press leads to: a hint (nothing to page to yet) or a look at the next files.
enum Plan {
    Hint(HintKind),
    Look(Request),
}

fn page_in(context: &SystemOpenContext, step: Step) -> bool {
    let Some(tab_id) = context.tab_manager.active_tab_id() else {
        return false;
    };
    let Some(instance) = context.tab_manager.tab_instance(tab_id) else {
        return false;
    };
    let plan = TABS.with(|tabs| {
        let mut tabs = tabs.borrow_mut();
        let paging = tabs.get_mut(&tab_id)?;
        if paging.loading {
            return Some(Plan::Hint(HintKind::ListLoading));
        }
        let list = &paging.list;
        let last = list.len().checked_sub(1)?;
        let current = list.position_of_media(paging.shown);
        let (target, backward) = match (step, current) {
            (Step::Back | Step::First, Some(0)) => return Some(Plan::Hint(HintKind::FirstFile)),
            (Step::Forward | Step::Last, Some(at)) if at == last => return Some(Plan::Hint(HintKind::LastFile)),
            (Step::Back, Some(at)) => (at - 1, true),
            (Step::Forward, Some(at)) => (at + 1, false),
            (Step::Back | Step::First, None) | (Step::First, Some(_)) => (0, false),
            (Step::Forward | Step::Last, None) | (Step::Last, Some(_)) => (last, true),
        };
        // From the target towards the end of the list in the step's direction, never past the shown file.
        let positions: Vec<usize> = if backward {
            (0..=target).rev().take_while(|&p| Some(p) != current).collect()
        } else {
            (target..=last).take_while(|&p| Some(p) != current).collect()
        };
        let candidates: Vec<ListEntry> = positions
            .into_iter()
            .take(MAX_CANDIDATES)
            .filter_map(|p| list.get(p).cloned())
            .collect();
        paging.seq += 1;
        Some(Plan::Look(Request {
            tab_id,
            seq: paging.seq,
            candidates,
            reason: paging.reason,
        }))
    });
    let request = match plan {
        None => return false,
        Some(Plan::Hint(kind)) => {
            tab_host::show_hint(kind);
            return true;
        }
        Some(Plan::Look(request)) => request,
    };
    {
        let mut mv = instance.lock();
        if mv.solo_tile().is_some_and(|(_, _, sticky)| sticky) {
            mv.flash_blocked_navigation();
            drop(mv);
            tab_host::refresh();
            return true;
        }
    }
    // Paging replaces the picture: its unsaved edits are saved or discarded first (the user decides).
    if instance.lock().has_unsaved_edits() {
        if let Some((app, window)) = context.fullscreen.app_and_window_for_edit() {
            crate::ui::image_edit::close_guard::confirm(
                &context.fullscreen.edit_context(app, &window),
                vec![(instance, None)],
                CloseReason::SelectionChange,
                move || {
                    page(step);
                },
            );
        }
        return true;
    }
    look(context.library.clone(), request);
    true
}

/// What the worker found.
struct Found {
    tab_id: TabId,
    seq: u64,
    shown: Option<(PathBuf, MediaId)>,
    gone: Vec<PathBuf>,
}

fn look(library: Arc<Library>, request: Request) {
    let spawned = std::thread::Builder::new().name("viewer-page".into()).spawn(move || {
        let mut gone = Vec::new();
        let mut shown = None;
        for entry in request.candidates {
            match resolve(&library, &entry, request.reason) {
                Some(id) => {
                    shown = Some((entry.path, id));
                    break;
                }
                None => gone.push(entry.path),
            }
        }
        let found = Found {
            tab_id: request.tab_id,
            seq: request.seq,
            shown,
            gone,
        };
        let sent = slint::invoke_from_event_loop(move || {
            system_open::with_context(|context| apply(context, found));
        });
        if let Err(e) = sent {
            tracing::warn!(error = %e, "[ViewerPaging] The next file could not reach the UI thread");
        }
    });
    if let Err(e) = spawned {
        tracing::error!(error = %e, "[ViewerPaging] The next file could not be looked at");
    }
}

/// The medium of `entry` when its file is there (worker thread): a medium of the library, or the file as a loose medium.
fn resolve(library: &Library, entry: &ListEntry, reason: NotInLibrary) -> Option<MediaId> {
    if let Some(id) = entry.media_id {
        let path = if loose::is_loose(id) {
            loose::path(id)
        } else {
            library.resolve_media_path(id).ok()
        }?;
        return std::fs::metadata(&path).is_ok().then_some(id);
    }
    let canonical = std::fs::canonicalize(&entry.path).ok()?;
    match LooseMedium::inspect(&entry.path, &canonical, reason) {
        Ok(medium) => Some(loose::add(medium)),
        Err(e) => {
            tracing::info!(media = %rustview_core::settings::LogObscurer::path(&entry.path), error = %e,
                "[ViewerPaging] A file of the list cannot be read; it is skipped");
            None
        }
    }
}

fn apply(context: &SystemOpenContext, found: Found) {
    let Found {
        tab_id,
        seq,
        shown,
        gone,
    } = found;
    let current = TABS.with(|tabs| {
        let mut tabs = tabs.borrow_mut();
        let paging = tabs.get_mut(&tab_id)?;
        for path in &gone {
            paging.list.remove(path);
        }
        if let Some((path, id)) = &shown {
            paging.list.set_media_id(path, *id);
        }
        Some(paging.seq == seq)
    });
    if current != Some(true) {
        return;
    }
    if !gone.is_empty() {
        tracing::info!(
            tab_id,
            files = gone.len(),
            "[ViewerPaging] Files that are gone were skipped"
        );
    }
    let Some((_, media_id)) = shown else {
        tab_host::show_hint(HintKind::FilesGone);
        sync_toolbar(&context.window, context.tab_manager.active_tab_id());
        return;
    };
    match context.tab_manager.page_tab(tab_id, media_id) {
        Ok(Paged::Shown) => {
            TABS.with(|tabs| {
                if let Some(paging) = tabs.borrow_mut().get_mut(&tab_id) {
                    paging.shown = media_id;
                }
            });
        }
        Ok(other) => tracing::info!(tab_id, ?other, "[ViewerPaging] The tab cannot page now"),
        Err(e) => tracing::warn!(tab_id, media_id, error = %e, "[ViewerPaging] The file could not be shown"),
    }
    BridgeViewerTabs::sync_ui(
        &context.window,
        &context.tab_manager,
        &context.library,
        &context.settings,
        &context.state,
    );
    tab_host::refresh();
    if !gone.is_empty() {
        tab_host::show_hint(HintKind::FilesGone);
    }
}
