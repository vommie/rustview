//! Into the library and back to Browse (`docs/system_viewer.md`, section 6). A tab that shows a file from outside the library
//! (a loose medium) offers "Move to Library..." and "Copy to Library...": a menu of the root's folder tree (the last target
//! first) picks the folder, the file is moved or copied there on a worker and becomes one new record of the library, and the
//! tab shows that medium from now on, with the picture it has (`transfer`). "Already in the library?" compares the file's
//! content with the library's hash index; "Show in Browse" opens the folder of a library medium and selects it (`lookup`).
//! Entries: the tab toolbar of the tab view and the context menu of a tab.

mod lookup;
mod transfer;

pub use lookup::{find_in_library, show_in_browse};

use crate::ctx_menu::{CtxMenu, CtxMenuBuilder, CtxMenuItem};
use crate::icons::Icon;
use crate::ui::MainWindow;
use crate::ui::context_menu::BridgeContextMenu;
use crate::ui::folder_tree::projection::FolderProjection;
use crate::ui::system_open::{self, SystemOpenContext};
use crate::viewer::types::TabId;
use rustview_core::library::loose;
use rustview_core::library::models::{FileTransferKind, FolderId, MediaId};
use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;

/// Menu ids: a folder of the move menu is `ADOPT_MOVE_BASE + folder id`, of the copy menu `ADOPT_COPY_BASE + folder id`.
pub const ADOPT_MOVE_BASE: u64 = 700_000;
pub const ADOPT_COPY_BASE: u64 = 800_000;
/// "Already in the library?" and "Show in Browse" in the context menu of a tab.
pub const ADOPT_FIND: u64 = 900_001;
pub const ADOPT_SHOW_IN_BROWSE: u64 = 900_002;

/// Whether `action` is one of this module's menu entries.
pub fn is_action(action: u64) -> bool {
    (ADOPT_MOVE_BASE..=ADOPT_SHOW_IN_BROWSE).contains(&action)
}

thread_local! {
    /// The tab and medium the open menu acts on (the menu stays open while the tab could change behind it).
    static MENU_TARGET: Cell<Option<(TabId, MediaId)>> = const { Cell::new(None) };
}

/// Wires the buttons of the tab toolbar (UI thread, once).
pub fn bind(window: &MainWindow) {
    window.on_viewer_adopt_clicked(|kind, x, y| {
        let kind = if kind == 0 {
            FileTransferKind::Move
        } else {
            FileTransferKind::Copy
        };
        system_open::with_context(|c| {
            if let Some(target) = active_target(c) {
                open_menu(c, target, kind, x, y);
            }
        });
    });
    window.on_viewer_find_in_library(|| {
        system_open::with_context(|c| {
            if let Some((_, media_id)) = active_target(c) {
                find_in_library(c, media_id);
            }
        });
    });
    window.on_viewer_show_in_browse(|| {
        system_open::with_context(|c| {
            if let Some((_, media_id)) = active_target(c) {
                show_in_browse(c, media_id);
            }
        });
    });
}

/// The shown tab and the medium its panels show (the lone one, or the selected one of several).
fn active_target(c: &SystemOpenContext) -> Option<(TabId, MediaId)> {
    let tab = c.tab_manager.get_active_tab()?;
    Some((tab.id, tab.panel_media_id()?))
}

/// The entries of a tab's context menu for its medium `media_id`: the two target menus, "Already in the library?" for a file
/// from outside; "Show in Browse" for a medium of the library.
pub fn tab_menu_items(tab_id: TabId, media_id: MediaId) -> Vec<CtxMenuItem> {
    system_open::with_context(|c| tab_entries(c, CtxMenuBuilder::new(), tab_id, media_id).build().items)
        .unwrap_or_default()
}

fn tab_entries(c: &SystemOpenContext, builder: CtxMenuBuilder, tab_id: TabId, media_id: MediaId) -> CtxMenuBuilder {
    MENU_TARGET.with(|t| t.set(Some((tab_id, media_id))));
    if !loose::is_loose(media_id) {
        return builder.separator().action(
            ADOPT_SHOW_IN_BROWSE,
            "Show in Browse",
            None,
            Some(Icon::ViewerShowInBrowse),
            true,
        );
    }
    let move_items = target_items(c, ADOPT_MOVE_BASE);
    let copy_items = target_items(c, ADOPT_COPY_BASE);
    let enabled = !move_items.is_empty();
    builder
        .separator()
        .submenu("Move to Library", Some(Icon::ViewerAdoptMove), enabled, move |sub| {
            move_items.into_iter().fold(sub, CtxMenuBuilder::item)
        })
        .submenu("Copy to Library", Some(Icon::ViewerAdoptCopy), enabled, move |sub| {
            copy_items.into_iter().fold(sub, CtxMenuBuilder::item)
        })
        .action(
            ADOPT_FIND,
            "Already in the Library?",
            None,
            Some(Icon::ViewerFindInLibrary),
            true,
        )
}

/// The menu of target folders of the toolbar's button, below it.
fn open_menu(c: &SystemOpenContext, target: (TabId, MediaId), kind: FileTransferKind, x: f32, y: f32) {
    if !loose::is_loose(target.1) {
        return;
    }
    MENU_TARGET.with(|t| t.set(Some(target)));
    let base = match kind {
        FileTransferKind::Move => ADOPT_MOVE_BASE,
        FileTransferKind::Copy => ADOPT_COPY_BASE,
    };
    let items = target_items(c, base);
    let title = match kind {
        FileTransferKind::Move => "Move to Library",
        FileTransferKind::Copy => "Copy to Library",
    };
    let menu: CtxMenu = if items.is_empty() {
        CtxMenuBuilder::new()
            .header(title)
            .action(
                0,
                "No library folder (Settings > General > Root Folder)",
                None,
                None,
                false,
            )
            .build()
    } else {
        items
            .into_iter()
            .fold(CtxMenuBuilder::new().header(title), CtxMenuBuilder::item)
            .build()
    };
    BridgeContextMenu::open_custom_menu(&c.window, &c.state, &c.tab_manager, menu, x, y);
}

/// The folders of the library as menu entries (`base` + folder id): the last target first, then the root's tree.
fn target_items(c: &SystemOpenContext, base: u64) -> Vec<CtxMenuItem> {
    let snapshot = {
        let existing = c.state.read().folder_hierarchy.clone();
        if let Some(snapshot) = existing {
            snapshot
        } else {
            let loaded = Arc::new(c.library.folders().load_hierarchy_snapshot().unwrap_or_default());
            c.state.write().folder_hierarchy = Some(loaded.clone());
            loaded
        }
    };
    let show_hidden = c.settings.get().folders.show_hidden_folders;
    let tree = snapshot.project_target_folder_menu(base, None, None, show_hidden);
    if tree.is_empty() {
        return tree;
    }
    let mut items = Vec::with_capacity(tree.len() + 2);
    if let Some(last) = last_target(c) {
        items.extend(
            CtxMenuBuilder::new()
                .action(
                    base + last.0,
                    format!("Last Used: {}", last.1),
                    None,
                    Some(Icon::FolderOpen),
                    true,
                )
                .separator()
                .build()
                .items,
        );
    }
    items.extend(tree);
    items
}

/// The folder used last, when the library still has it: its id and name.
fn last_target(c: &SystemOpenContext) -> Option<(FolderId, String)> {
    let path = c.settings.get().viewer.library_target;
    if path.is_empty() {
        return None;
    }
    let folder = c
        .library
        .folders()
        .get_folder_by_path(Path::new(&path))
        .ok()
        .flatten()?;
    if folder.is_deleted {
        return None;
    }
    Some((folder.id, folder.name))
}

/// A menu entry of this module was chosen (UI thread).
pub fn menu_action(action: u64) {
    let Some((tab_id, media_id)) = MENU_TARGET.with(Cell::take) else {
        return;
    };
    system_open::with_context(|c| match action {
        ADOPT_FIND => find_in_library(c, media_id),
        ADOPT_SHOW_IN_BROWSE => show_in_browse(c, media_id),
        a if a >= ADOPT_COPY_BASE => transfer::start(c, tab_id, media_id, a - ADOPT_COPY_BASE, FileTransferKind::Copy),
        a => transfer::start(c, tab_id, media_id, a - ADOPT_MOVE_BASE, FileTransferKind::Move),
    });
}
