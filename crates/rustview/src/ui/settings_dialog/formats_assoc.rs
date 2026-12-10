//! The Assoc. column of Settings > File Formats: reads which formats have `RustView` as their default application when the
//! page is shown, and writes a click into `mimeapps.list` at once (`system::mime_defaults`), both on a worker thread. While
//! one runs the column is disabled; afterwards the page shows what the files say now.

use super::formats_page::{FormatsPage, SharedState};
use crate::system::mime_defaults::{self, Env};
use crate::ui::SettingsWindow;
use rustview_core::media::{MediaFormat, MediaType, catalog};
use std::collections::HashSet;

/// Every format of the page.
fn all_formats() -> Vec<MediaFormat> {
    [MediaType::Image, MediaType::Video]
        .into_iter()
        .flat_map(|kind| catalog(kind, ""))
        .map(|entry| entry.spec.format)
        .collect()
}

/// Reads the associations when they are not known yet.
pub(super) fn read(weak: &slint::Weak<SettingsWindow>, state: &SharedState) {
    {
        let mut s = state.lock();
        if s.assoc.is_some() || s.assoc_busy {
            return;
        }
        s.assoc_busy = true;
    }
    run(weak, state, "format-assoc-read", |env| {
        Ok(mime_defaults::defaults_among(env, &all_formats()))
    });
}

/// Makes `RustView` the default of `on` and gives `off` back to the desktop.
pub(super) fn write(
    weak: &slint::Weak<SettingsWindow>,
    state: &SharedState,
    on: Vec<MediaFormat>,
    off: Vec<MediaFormat>,
) {
    if on.is_empty() && off.is_empty() {
        return;
    }
    state.lock().assoc_busy = true;
    run(weak, state, "format-assoc-write", move |env| {
        let written = mime_defaults::write(env, &on, &off)
            .map_err(|e| format!("The default applications could not be written: {e}"))?;
        tracing::info!(
            on = ?on.iter().map(|f| f.spec().id).collect::<Vec<_>>(),
            off = ?off.iter().map(|f| f.spec().id).collect::<Vec<_>>(),
            files = written.len(),
            "[Settings: Formats] The default applications were written"
        );
        if !written.is_empty() {
            mime_defaults::refresh_desktop_cache();
        }
        Ok(mime_defaults::defaults_among(env, &all_formats()))
    });
}

fn run(
    weak: &slint::Weak<SettingsWindow>,
    state: &SharedState,
    name: &str,
    work: impl FnOnce(&Env) -> Result<HashSet<MediaFormat>, String> + Send + 'static,
) {
    let (weak, worker_state) = (weak.clone(), state.clone());
    let spawned = std::thread::Builder::new().name(name.into()).spawn(move || {
        let result = Env::from_process()
            .ok_or_else(|| "HOME is not set: the default applications are unknown".to_owned())
            .and_then(|env| work(&env));
        if let Err(error) = &result {
            tracing::warn!(error = %error, "[Settings: Formats] The default applications failed");
        }
        let state = worker_state.clone();
        let delivered = weak.upgrade_in_event_loop(move |w| {
            {
                let mut s = state.lock();
                s.assoc_busy = false;
                match result {
                    Ok(assoc) => {
                        s.assoc = Some(assoc);
                        s.assoc_error.clear();
                    }
                    Err(error) => {
                        s.assoc_error = error;
                        s.assoc.get_or_insert_with(HashSet::new);
                    }
                }
            }
            FormatsPage::render(&w, &state);
        });
        if delivered.is_err() {
            worker_state.lock().assoc_busy = false;
        }
    });
    if let Err(e) = spawned {
        tracing::error!(error = %e, "[Settings: Formats] The default applications could not be read or written");
        state.lock().assoc_busy = false;
    }
}
