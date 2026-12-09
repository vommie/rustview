//! Moving or copying a file from outside into a folder of the library. The file is checked against the target on a worker (a
//! file of that name there: the user chooses Keep Both, Replace or Cancel), moved or copied and indexed on a worker, and the
//! UI thread then lets every tab that shows it show the library medium (same picture, same player: nothing is loaded again),
//! updates the folder tree's counts and the listed folder and remembers the target. Browse stays where it is.

use crate::ui::folder_tree::BridgeFolders;
use crate::ui::image_edit::choice_dialog::{Choice, ChoiceDialog, Question};
use crate::ui::media::{BridgeMedia, RefreshOrigin};
use crate::ui::models::format_filesize;
use crate::ui::multiview::tab_host;
use crate::ui::status_bar::StatusBarBridge;
use crate::ui::system_open::{self, SystemOpenContext};
use crate::ui::tabs::BridgeViewerTabs;
use crate::viewer::multiview::hint::HintKind;
use crate::viewer::types::TabId;
use rustview_core::image_edit::conflict::FileIdentity;
use rustview_core::library::Library;
use rustview_core::library::loose;
use rustview_core::library::models::{FileConflictReport, FileTransferKind, FolderId, MediaId, MediaRecord};
use rustview_core::library::{FileOperations, is_same_file_path};
use rustview_core::media::{FormatPolicy, MediaFormat};
use rustview_core::settings::LogObscurer;
use rustview_core::thumbnails::ThumbnailManager;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const KEEP_BOTH: i32 = 1;
const REPLACE: i32 = 2;
const CANCEL: i32 = 0;

/// One transfer: which medium goes where.
#[derive(Clone)]
struct Job {
    tab_id: TabId,
    media_id: MediaId,
    source: PathBuf,
    record: MediaRecord,
    folder_id: FolderId,
    kind: FileTransferKind,
}

/// What the worker found or did.
enum Outcome {
    /// The file is in the library now.
    Done {
        record: MediaRecord,
        path: PathBuf,
        identity: Option<FileIdentity>,
        /// A file of the library was replaced: its thumbnail and previews show the old picture until refreshed.
        replaced: bool,
    },
    /// A file of that name is in the folder; the user decides (`unique` = a free name for Keep Both).
    Conflict {
        report: Box<FileConflictReport>,
        unique: String,
    },
    Failed(String),
}

/// Moves or copies the loose medium `media_id` (shown by tab `tab_id`) into folder `folder_id` (UI thread).
pub fn start(c: &SystemOpenContext, tab_id: TabId, media_id: MediaId, folder_id: FolderId, kind: FileTransferKind) {
    let (Some(source), Some(record)) = (loose::path(media_id), loose::record(media_id)) else {
        return;
    };
    if let Some(refusal) = refusal(c, tab_id, media_id, &record) {
        StatusBarBridge::warn(&c.window, refusal);
        return;
    }
    tracing::info!(
        media_id,
        folder_id,
        ?kind,
        source = %LogObscurer::path(&source),
        "[Adopt] A file from outside goes into the library"
    );
    let job = Job {
        tab_id,
        media_id,
        source,
        record,
        folder_id,
        kind,
    };
    spawn(c.library.clone(), c.thumbnails.clone(), job, None);
}

/// Why the file cannot go into the library now, for the status line.
fn refusal(c: &SystemOpenContext, tab_id: TabId, media_id: MediaId, record: &MediaRecord) -> Option<String> {
    if record.format == MediaFormat::Unknown {
        return Some("RustView's library does not take files of this format".to_owned());
    }
    if !FormatPolicy::mask().shows(record.format) {
        return Some(format!(
            "The library does not take {} files (Settings > File Formats)",
            record.format.default_extension().to_uppercase()
        ));
    }
    if BridgeMedia::is_system_busy(&c.window, &c.thumbnails, &c.state) {
        return Some("Wait until the scan or refresh is done".to_owned());
    }
    let unsaved = c.tab_manager.get_tab(tab_id).is_some_and(|tab| {
        tab.multiview
            .instance
            .lock()
            .unsaved_entries()
            .iter()
            .any(|e| e.media_id == media_id)
    });
    if unsaved {
        tab_host::show_hint(HintKind::SaveEditsFirst);
        return Some("Save or discard the changes of the picture first".to_owned());
    }
    None
}

/// Checks and transfers on a worker. `choice` = the user's answer to a conflict: the name to use and whether to replace.
fn spawn(library: Arc<Library>, thumbnails: Arc<ThumbnailManager>, job: Job, choice: Option<(String, bool)>) {
    let spawned = std::thread::Builder::new().name("library-adopt".into()).spawn(move || {
        let outcome = work(&library, &thumbnails, &job, choice);
        let sent = slint::invoke_from_event_loop(move || {
            system_open::with_context(|c| finish(c, job, outcome));
        });
        if let Err(e) = sent {
            tracing::warn!(error = %e, "[Adopt] The result could not reach the UI thread");
        }
    });
    if let Err(e) = spawned {
        tracing::error!(error = %e, "[Adopt] The transfer could not start");
    }
}

fn work(library: &Library, thumbnails: &ThumbnailManager, job: &Job, choice: Option<(String, bool)>) -> Outcome {
    let ops = library.file_operations();
    let (name, overwrite) = match choice {
        Some(choice) => choice,
        None => match ops.check_adopt_conflict(&job.source, &job.record, job.folder_id) {
            Ok(None) => (job.record.filename.clone(), false),
            Ok(Some(report)) => {
                let unique = ops
                    .adopt_target(job.folder_id, &job.record.filename)
                    .ok()
                    .and_then(|target| target.parent().map(Path::to_path_buf))
                    .map_or_else(
                        || job.record.filename.clone(),
                        |dir| FileOperations::generate_unique_filename(&dir, &job.record.filename),
                    );
                return Outcome::Conflict {
                    report: Box::new(report),
                    unique,
                };
            }
            Err(e) => return Outcome::Failed(e.to_string()),
        },
    };
    match ops.adopt_file(&job.source, job.folder_id, &name, job.kind, overwrite) {
        Ok(record) => {
            let path = ops.adopt_target(job.folder_id, &record.filename).unwrap_or_default();
            let identity = FileIdentity::read(&path).ok();
            if !overwrite {
                // The new medium gets its thumbnail and previews now (a replaced one is refreshed on the UI thread, which also
                // drops its old thumbnail from memory).
                let (report, _) = library.external_media_completer().complete_candidates(
                    vec![(record.id, path.clone(), record.clone())],
                    &thumbnails.get_config(),
                    thumbnails.store(),
                    None::<fn(usize, usize)>,
                );
                if !report.failures.is_empty() {
                    tracing::warn!(
                        media_id = record.id,
                        "[Adopt] The thumbnail of the new medium could not be made; a refresh makes it"
                    );
                }
            }
            Outcome::Done {
                record,
                path,
                identity,
                replaced: overwrite,
            }
        }
        Err(e) => Outcome::Failed(e.to_string()),
    }
}

fn finish(c: &SystemOpenContext, job: Job, outcome: Outcome) {
    match outcome {
        Outcome::Done {
            record,
            path,
            identity,
            replaced,
        } => {
            adopted(c, &job, &record, &path, identity.as_ref());
            if replaced {
                BridgeMedia::refresh_media_ids(
                    &c.window,
                    &c.library,
                    &c.thumbnails,
                    &c.tab_manager,
                    &c.settings,
                    &c.state,
                    &[record.id],
                    RefreshOrigin::Saved,
                );
            }
        }
        Outcome::Conflict { report, unique } => ask(c, job, &report, unique),
        Outcome::Failed(error) => {
            tracing::warn!(media_id = job.media_id, error = %LogObscurer::foreign_text(&error, Some(&job.source)), "[Adopt] The transfer failed");
            StatusBarBridge::warn(&c.window, format!("{} failed: {error}", verb(job.kind, false)));
        }
    }
}

/// A file of that name is in the target folder: Keep Both (a free name), Replace or Cancel.
fn ask(c: &SystemOpenContext, job: Job, report: &FileConflictReport, unique: String) {
    let same = report.source.file_hash == report.destination.file_hash;
    let detail = if same {
        "Both files have the same content.".to_owned()
    } else {
        format!(
            "This file: {}. In the library: {}.",
            format_filesize(report.source.file_size),
            format_filesize(report.destination.file_size)
        )
    };
    let question = Question {
        heading: "A file of this name is there already".to_owned(),
        message: format!(
            "The folder '{}' has a file named '{}'.",
            report.destination.folder_path, report.destination.filename
        ),
        detail,
        choices: vec![
            Choice::new(KEEP_BOTH, format!("Keep Both ({unique})")).primary(),
            Choice::new(REPLACE, "Replace").destructive(),
            Choice::new(CANCEL, "Cancel"),
        ],
        cancel: CANCEL,
    };
    let (library, thumbnails) = (c.library.clone(), c.thumbnails.clone());
    ChoiceDialog::ask(&c.window, &question, move |answer| {
        let choice = match answer {
            KEEP_BOTH => (unique, false),
            REPLACE => (job.record.filename.clone(), true),
            _ => {
                tracing::info!(media_id = job.media_id, "[Adopt] Canceled at the name conflict");
                return;
            }
        };
        spawn(library, thumbnails, job, Some(choice));
    });
}

/// The file is in the library: the tabs show the library medium, the tree and the listed folder show it, the target is kept.
fn adopted(c: &SystemOpenContext, job: &Job, record: &MediaRecord, path: &Path, identity: Option<&FileIdentity>) {
    let moved = job.kind == FileTransferKind::Move;
    c.tab_manager
        .notify_media_adopted(job.media_id, record.id, path, identity);
    crate::ui::viewer_paging::adopted(job.media_id, record.id, moved.then_some(path));
    if moved {
        loose::deleted(job.media_id);
    }
    let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut settings = c.settings.get();
    settings.viewer.library_target = folder.to_string_lossy().into_owned();
    c.settings.save_quiet_async(&settings);

    c.state.write().invalidate_folder_hierarchy();
    BridgeFolders::reload_tree(&c.window, &c.library, &c.settings, &c.state);
    let listed = c
        .state
        .read()
        .current_folder_path
        .as_deref()
        .is_some_and(|current| is_same_file_path(current, &folder));
    if listed {
        BridgeMedia::reload(&c.window, &c.library, &c.thumbnails, &c.settings, &c.state, true, true);
    }
    BridgeViewerTabs::sync_ui(&c.window, &c.tab_manager, &c.library, &c.settings, &c.state);
    tracing::info!(
        tab_id = job.tab_id,
        previous_media_id = job.media_id,
        media_id = record.id,
        moved,
        listed,
        folder = %LogObscurer::path(&folder),
        "[Adopt] The file is in the library; its tabs show the library medium"
    );
    let folder_name = folder.file_name().map_or_else(
        || folder.to_string_lossy().into_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    StatusBarBridge::success(
        &c.window,
        format!("{} '{}' to '{folder_name}'", verb(job.kind, true), record.filename),
    );
}

fn verb(kind: FileTransferKind, done: bool) -> &'static str {
    match (kind, done) {
        (FileTransferKind::Move, true) => "Moved",
        (FileTransferKind::Copy, true) => "Copied",
        (FileTransferKind::Move, false) => "Moving to the library",
        (FileTransferKind::Copy, false) => "Copying to the library",
    }
}
