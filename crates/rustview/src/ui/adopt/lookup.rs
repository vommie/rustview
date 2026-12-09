//! "Already in the library?" (a file from outside: its content is hashed on a worker, only on the click, and looked up in the
//! library's hash index) and "Show in Browse" (a medium of the library: Browse opens its folder and selects it).

use crate::ui::browse_folders::BrowseFolders;
use crate::ui::folder_tree::BridgeFolders;
use crate::ui::image_edit::choice_dialog::{Choice, ChoiceDialog, Question};
use crate::ui::multiview::tab_host;
use crate::ui::selection::BridgeFileSelection;
use crate::ui::state::LastActivePanel;
use crate::ui::status_bar::StatusBarBridge;
use crate::ui::system_open::{self, SystemOpenContext};
use crate::viewer::multiview::hint::HintKind;
use rustview_core::library::loose;
use rustview_core::library::models::MediaId;
use rustview_core::media::MediaHasher;
use rustview_core::settings::LogObscurer;
use std::path::PathBuf;
use std::time::Instant;

const SHOW: i32 = 1;
const CLOSE: i32 = 0;

/// Looks for a medium of the library with the content of the loose medium `media_id` (UI thread; the work runs on a worker).
pub fn find_in_library(c: &SystemOpenContext, media_id: MediaId) {
    let Some(path) = loose::path(media_id) else {
        return;
    };
    tab_host::show_hint(HintKind::LookingInLibrary);
    let library = c.library.clone();
    let spawned = std::thread::Builder::new()
        .name("library-lookup".into())
        .spawn(move || {
            let started = Instant::now();
            let found: Result<Vec<(MediaId, PathBuf)>, String> = MediaHasher::hash_file(&path)
                .map_err(|e| e.to_string())
                .and_then(|hash| library.media().get_by_hash(&hash).map_err(|e| e.to_string()))
                .map(|records| {
                    records
                        .into_iter()
                        .filter_map(|r| library.resolve_media_path(r.id).ok().map(|p| (r.id, p)))
                        .collect()
                });
            tracing::info!(
                media_id,
                found = found.as_ref().map_or(0, Vec::len),
                elapsed_ms = started.elapsed().as_millis(),
                file = %LogObscurer::path(&path),
                "[Adopt: Lookup] Compared the file with the library"
            );
            let sent = slint::invoke_from_event_loop(move || {
                system_open::with_context(|c| answer(c, found));
            });
            if let Err(e) = sent {
                tracing::warn!(error = %e, "[Adopt: Lookup] The result could not reach the UI thread");
            }
        });
    if let Err(e) = spawned {
        tracing::error!(error = %e, "[Adopt: Lookup] The comparison could not start");
    }
}

fn answer(c: &SystemOpenContext, found: Result<Vec<(MediaId, PathBuf)>, String>) {
    let found = match found {
        Ok(found) => found,
        Err(error) => {
            StatusBarBridge::warn(&c.window, format!("The file could not be compared: {error}"));
            return;
        }
    };
    let Some((first_id, first_path)) = found.first().cloned() else {
        tab_host::show_hint(HintKind::NotInLibraryYet);
        return;
    };
    let more = match found.len() {
        1 => String::new(),
        2 => "\nThe library has one more copy.".to_owned(),
        n => format!("\nThe library has {} more copies.", n - 1),
    };
    let question = Question {
        heading: "Already in the library".to_owned(),
        message: "The library has a file with the same content:".to_owned(),
        detail: format!("{}{more}", first_path.display()),
        choices: vec![
            Choice::new(SHOW, "Show in Browse").primary(),
            Choice::new(CLOSE, "Close"),
        ],
        cancel: CLOSE,
    };
    ChoiceDialog::ask(&c.window, &question, move |answer| {
        if answer == SHOW {
            system_open::with_context(|c| show_in_browse(c, first_id));
        }
    });
}

/// Browse opens the folder of the library medium `media_id` and selects it.
pub fn show_in_browse(c: &SystemOpenContext, media_id: MediaId) {
    if loose::is_loose(media_id) {
        return;
    }
    let folder = c
        .library
        .media()
        .get(media_id)
        .ok()
        .flatten()
        .filter(|record| !record.is_deleted)
        .and_then(|record| c.library.folders().get_folder(record.folder_id).ok().flatten());
    let Some(folder) = folder else {
        StatusBarBridge::warn(&c.window, "The medium is no longer in the library");
        return;
    };
    let path = PathBuf::from(&folder.path);
    BridgeFolders::ensure_snapshot(&c.library, &c.state);
    BrowseFolders::expand_chain_to(&c.state, folder.id);
    c.state.write().last_active_panel = LastActivePanel::Media;
    BridgeFolders::select_folder(
        folder.id,
        &path,
        &c.window,
        &c.library,
        &c.thumbnails,
        &c.settings,
        &c.state,
    );
    c.window.invoke_browse_clicked();
    BridgeFileSelection::select_and_reveal_media(
        media_id,
        &c.window,
        &c.library,
        Some(&c.thumbnails),
        &c.settings,
        &c.state,
    );
    tracing::info!(
        media_id,
        folder_id = folder.id,
        "[Adopt] Browse shows the medium in its folder"
    );
}
