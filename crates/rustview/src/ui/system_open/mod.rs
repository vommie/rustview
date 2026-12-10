//! Files and folders handed to `RustView` from outside: this start's command line and every later start that forwarded its files
//! (`system::single_instance`). A forwarded request brings the main window to the front first (`system::activation`). The paths
//! are classified on a worker (`rustview_core::library::opened_path`: canonicalized, compared with the root, a new file below
//! the root indexed at once), then the UI thread opens the media as one viewer tab that pages through the folder of a single
//! file or through the files opened together (`ui::viewer_paging`), and a folder in Browse.
//! Files the library does not take (outside the root, no root set, a format switched off for the library, a format `RustView`
//! does not know) open as loose media (`rustview_core::library::loose`): in a tab like the others, with rating and tags locked
//! and nothing written to the library; a file of an unknown format shows an error tile saying so. Folders outside the root and
//! paths that cannot be read are named in the status line.

use crate::system::single_instance::inbox::{self, Request};
use crate::ui::MainWindow;
use crate::ui::browse_folders::BrowseFolders;
use crate::ui::folder_tree::BridgeFolders;
use crate::ui::multiview::MultiviewHandle;
use crate::ui::state::{LastActivePanel, UiState};
use crate::ui::status_bar::StatusBarBridge;
use crate::ui::tabs::BridgeViewerTabs;
use crate::ui::viewer_paging;
use crate::viewer::ViewerTabManager;
use parking_lot::RwLock;
use rustview_core::library::Library;
use rustview_core::library::loose::{self, LooseMedium};
use rustview_core::library::models::{FolderId, MediaId};
use rustview_core::library::opened_path::{self, NotInLibrary, OpenedPath};
use rustview_core::media::FormatPolicy;
use rustview_core::query::paging_list::{ListEntry, read};
use rustview_core::settings::{LogObscurer, SettingsManager};
use rustview_core::thumbnails::ThumbnailManager;
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// What opening needs of the application (made by `UiBridge::system_open`).
pub struct SystemOpenContext {
    pub window: MainWindow,
    pub library: Arc<Library>,
    pub thumbnails: Arc<ThumbnailManager>,
    pub settings: Arc<SettingsManager>,
    pub state: Arc<RwLock<UiState>>,
    pub tab_manager: Arc<ViewerTabManager>,
    pub fullscreen: MultiviewHandle,
}

thread_local! {
    /// The application's parts (UI thread only: the window is not `Send`); the worker's result comes back to them.
    static CONTEXT: RefCell<Option<Rc<SystemOpenContext>>> = const { RefCell::new(None) };
}

/// Starts taking requests (UI thread, once the bridge is ready); requests that came before are handled now.
pub fn install(context: SystemOpenContext) {
    crate::ui::viewer_paging::bind(&context.window);
    crate::ui::adopt::bind(&context.window);
    let context = Rc::new(context);
    CONTEXT.with(|slot| *slot.borrow_mut() = Some(context.clone()));
    inbox::install(move |request| handle(&context, request));
}

/// Runs `f` with the application's parts (UI thread; `None` before `install`).
pub fn with_context<R>(f: impl FnOnce(&SystemOpenContext) -> R) -> Option<R> {
    let context = CONTEXT.with(|slot| slot.borrow().clone())?;
    Some(f(&context))
}

fn handle(context: &SystemOpenContext, request: Request) {
    if crate::ui::shutdown::is_started() {
        tracing::info!("[SystemViewer] A request came during the shutdown; it is ignored");
        return;
    }
    if request.forwarded {
        crate::system::activation::activate_main_window(
            context.window.window(),
            request.activation_token.as_deref(),
            request.startup_id.as_deref(),
        );
    }
    if request.paths.is_empty() {
        return;
    }
    tracing::info!(
        paths = request.paths.len(),
        forwarded = request.forwarded,
        "[SystemViewer] Opening files handed in from outside"
    );
    let library = context.library.clone();
    let (root, viewer) = {
        let settings = context.settings.get();
        (settings.general.root_folder, settings.formats.viewer_mask())
    };
    let paths = request.paths;
    let spawned = std::thread::Builder::new().name("system-open".into()).spawn(move || {
        let mask = FormatPolicy::mask();
        let classified: Vec<(PathBuf, Opened)> = paths
            .into_iter()
            .map(|path| {
                let opened = match opened_path::classify(&library, root.as_deref(), mask, viewer, &path) {
                    OpenedPath::NotInLibrary(reason) => open_loose(&path, reason),
                    other => Opened::Library(other),
                };
                (path, opened)
            })
            .collect();
        let shown = slint::invoke_from_event_loop(move || {
            CONTEXT.with(|slot| {
                if let Some(context) = slot.borrow().clone() {
                    apply(&context, classified);
                }
            });
        });
        if let Err(e) = shown {
            tracing::warn!(error = %e, "[SystemViewer] The opened files could not reach the UI thread");
        }
    });
    if let Err(e) = spawned {
        tracing::error!(error = %e, "[SystemViewer] The files could not be classified");
    }
}

/// What an opened path became on the worker.
enum Opened {
    Library(OpenedPath),
    /// A file shown without the library (its loose id).
    Loose(MediaId),
}

/// Reads the facts of a file the library does not take and adds it to the loose media (worker thread).
fn open_loose(path: &Path, reason: NotInLibrary) -> Opened {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    match LooseMedium::inspect(path, &canonical, reason) {
        Ok(medium) => {
            let id = loose::add(medium);
            tracing::info!(
                media = %LogObscurer::path(path),
                media_id = id,
                ?reason,
                "[SystemViewer] A file outside the library opens as a loose medium"
            );
            Opened::Loose(id)
        }
        Err(e) => Opened::Library(OpenedPath::Unreadable(e.to_string())),
    }
}

/// Opens what was classified (UI thread): media as tabs, the last folder in Browse, the rest named in the status line.
fn apply(context: &SystemOpenContext, classified: Vec<(PathBuf, Opened)>) {
    let mut media: Vec<(MediaId, PathBuf)> = Vec::new();
    let mut folder: Option<(FolderId, PathBuf)> = None;
    let mut library_changed = false;
    let mut problems: Vec<String> = Vec::new();
    for (path, opened) in classified {
        let opened = match opened {
            Opened::Loose(id) => {
                if !media.iter().any(|(m, _)| *m == id) {
                    media.push((id, path));
                }
                continue;
            }
            Opened::Library(opened) => opened,
        };
        log_result(&path, &opened);
        match opened {
            OpenedPath::Medium { media_id, indexed } => {
                library_changed |= indexed;
                if !media.iter().any(|(m, _)| *m == media_id) {
                    media.push((media_id, path.clone()));
                }
            }
            OpenedPath::Folder {
                folder_id,
                path,
                registered,
            } => {
                library_changed |= registered;
                folder = Some((folder_id, path));
            }
            OpenedPath::NotInLibrary(reason) => {
                problems.push(format!("{}: {}", file_name(&path), reason_text(reason)));
            }
            OpenedPath::FolderOutsideRoot => {
                problems.push(format!("{}: this folder is outside your library", file_name(&path)));
            }
            OpenedPath::Unreadable(reason) => problems.push(format!("{}: {reason}", file_name(&path))),
        }
    }
    let c = context;
    if library_changed {
        // The tree's counts and folders come from the folder snapshot: it is read again with the new records.
        c.state.write().invalidate_folder_hierarchy();
        BridgeFolders::reload_tree(&c.window, &c.library, &c.settings, &c.state);
    }
    if let Some((folder_id, path)) = folder.filter(|_| media.is_empty()) {
        BridgeFolders::ensure_snapshot(&c.library, &c.state);
        BrowseFolders::expand_chain_to(&c.state, folder_id);
        c.state.write().last_active_panel = LastActivePanel::Media;
        BridgeFolders::select_folder(
            folder_id,
            &path,
            &c.window,
            &c.library,
            &c.thumbnails,
            &c.settings,
            &c.state,
        );
        c.window.invoke_browse_clicked();
    }
    open_viewer_tab(c, &media);
    match problems.as_slice() {
        [] => {}
        [one] => StatusBarBridge::warn(&c.window, format!("Not opened: {one}")),
        [first, rest @ ..] => {
            StatusBarBridge::warn(&c.window, format!("Not opened: {first} (and {} more)", rest.len()));
        }
    }
}

/// Opens the media as one viewer tab (`ui::viewer_paging`): a single file pages through its folder, several files through
/// themselves. The first one is shown; a file that is open in a tab already focuses that tab (a single file keeps its tab's
/// list, several files give it theirs).
fn open_viewer_tab(c: &SystemOpenContext, media: &[(MediaId, PathBuf)]) {
    let Some((first, first_path)) = media.first() else {
        return;
    };
    let before: Vec<_> = c.tab_manager.list_tabs().iter().map(|t| t.id).collect();
    BridgeViewerTabs::open_media_tab(
        *first,
        &c.window,
        &c.tab_manager,
        &c.library,
        &c.settings,
        &c.state,
        &c.fullscreen,
    );
    let Some(tab_id) = c.tab_manager.active_tab_id() else {
        return;
    };
    let created = !before.contains(&tab_id);
    if media.len() == 1 {
        if created {
            viewer_paging::attach(c, tab_id, *first, viewer_paging::Source::Folder(first_path.clone()));
        }
        return;
    }
    let entries: Vec<ListEntry> = media
        .iter()
        .filter_map(|(id, path)| {
            let (record, _) = c.tab_manager.record_and_path(*id).ok()?;
            Some(read::opened(path.clone(), *id, &record))
        })
        .collect();
    tracing::info!(
        tab_id,
        files = entries.len(),
        "[SystemViewer] The files opened together page in one tab"
    );
    viewer_paging::attach(c, tab_id, *first, viewer_paging::Source::Selection(entries));
}

/// Why a loose medium is not in the library, as the Tag & Rate panel says it.
pub fn reason_text(reason: NotInLibrary) -> &'static str {
    match reason {
        NotInLibrary::NoRoot => "No library folder is set yet (Settings > General)",
        NotInLibrary::OutsideRoot => "The file is outside your library folder",
        NotInLibrary::FormatSwitchedOff => "This format is switched off for the library (Settings > File Formats)",
        NotInLibrary::NotSupported => "RustView does not support this format",
        NotInLibrary::ViewerSwitchedOff => "Viewing this format from outside is switched off (Settings > File Formats)",
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn log_result(path: &Path, opened: &OpenedPath) {
    match opened {
        OpenedPath::Medium { media_id, indexed } => tracing::info!(
            media = %LogObscurer::path(path),
            media_id,
            indexed,
            "[SystemViewer] A medium of the library"
        ),
        OpenedPath::Folder {
            folder_id, registered, ..
        } => tracing::info!(
            folder = %LogObscurer::folder(Some(*folder_id), path),
            registered,
            "[SystemViewer] A folder of the library"
        ),
        OpenedPath::NotInLibrary(reason) => {
            tracing::info!(path = %LogObscurer::path(path), ?reason, "[SystemViewer] Not a medium of the library");
        }
        OpenedPath::FolderOutsideRoot => {
            tracing::info!(path = %LogObscurer::path(path), "[SystemViewer] A folder outside the library");
        }
        OpenedPath::Unreadable(reason) => {
            tracing::warn!(path = %LogObscurer::path(path), %reason, "[SystemViewer] The path cannot be opened");
        }
    }
}
