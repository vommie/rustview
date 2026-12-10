//! The Assoc. column of Settings > File Formats: reads which formats have `RustView` as their default application when the
//! page is shown, and writes a click into `mimeapps.list` at once (`system::mime_defaults`), both on a worker thread. While
//! one runs the column is disabled; afterwards the page shows what the files say now. `RustView`'s own desktop entry is
//! checked first: while the desktop cannot use it (not installed, hidden by a broken `TryExec`) nothing is written, every
//! switch is off and the page says why. After a write the page says what the desktop now uses, read back from the files.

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

/// What a read or a write found.
pub(super) struct Outcome {
    /// The formats whose default application is `RustView` now.
    pub defaults: HashSet<MediaFormat>,
    /// Why the desktop cannot use `RustView`'s entry ("" when it can).
    pub problem: String,
    /// The result of a write for the user.
    pub report: Option<Report>,
}

/// The result of a write, shown in the card of the formats it was about.
#[derive(Debug, Clone)]
pub(super) struct Report {
    /// Everything took effect.
    pub ok: bool,
    pub text: String,
    /// The card: 0 = images, 1 = videos, -1 = both.
    pub kind: i32,
}

/// The card of `formats`.
fn card_of(formats: &[MediaFormat]) -> i32 {
    let kinds: HashSet<Option<MediaType>> = formats.iter().map(|f| f.spec().media_type).collect();
    match kinds.into_iter().collect::<Vec<_>>().as_slice() {
        [Some(MediaType::Image)] => 0,
        [Some(MediaType::Video)] => 1,
        _ => -1,
    }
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
        let problem = own_problem(env);
        Ok(Outcome {
            defaults: mime_defaults::defaults_among(env, &all_formats()),
            problem,
            report: None,
        })
    });
}

fn own_problem(env: &Env) -> String {
    match env.own_entry() {
        Ok(_) => String::new(),
        Err((path, problem)) => {
            tracing::warn!(
                ?problem,
                "[Settings: Formats] The desktop cannot use RustView's desktop entry"
            );
            problem.text(path.as_deref())
        }
    }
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
        let problem = own_problem(env);
        if !problem.is_empty() && !on.is_empty() {
            return Ok(Outcome {
                defaults: mime_defaults::defaults_among(env, &all_formats()),
                problem,
                report: Some(Report {
                    ok: false,
                    text: "Nothing was written: the desktop would ignore RustView.".to_owned(),
                    kind: card_of(&on),
                }),
            });
        }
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
        let defaults = mime_defaults::defaults_among(env, &all_formats());
        let (ok, text) = report(&on, &off, &defaults);
        tracing::info!(ok, "[Settings: Formats] The default applications were read back");
        let report = Report {
            ok,
            text,
            kind: card_of(&[on.as_slice(), off.as_slice()].concat()),
        };
        Ok(Outcome {
            defaults,
            problem,
            report: Some(report),
        })
    });
}

/// What the user learns after a click: how many formats changed, and which did not take the change (read back).
fn report(on: &[MediaFormat], off: &[MediaFormat], defaults: &HashSet<MediaFormat>) -> (bool, String) {
    let names = |formats: Vec<&MediaFormat>| formats.iter().map(|f| f.spec().name).collect::<Vec<_>>().join(", ");
    let failed_on: Vec<&MediaFormat> = on.iter().filter(|f| !defaults.contains(f)).collect();
    let failed_off: Vec<&MediaFormat> = off.iter().filter(|f| defaults.contains(f)).collect();
    let plural = |n: usize| if n == 1 { "format" } else { "formats" };
    let mut parts = Vec::new();
    let taken = on.len() - failed_on.len();
    if taken > 0 {
        parts.push(format!(
            "RustView is now the default application of {taken} {}.",
            plural(taken)
        ));
    }
    let given_back = off.len() - failed_off.len();
    if given_back > 0 {
        parts.push(format!(
            "{given_back} {} went back to the desktop's choice.",
            plural(given_back)
        ));
    }
    let ok = failed_on.is_empty() && failed_off.is_empty();
    if !failed_on.is_empty() {
        parts.push(format!(
            "Not taken over (another list of the system wins): {}.",
            names(failed_on)
        ));
    }
    if !failed_off.is_empty() {
        parts.push(format!(
            "Still RustView (a list of the system names it): {}.",
            names(failed_off)
        ));
    }
    (ok, parts.join(" "))
}

fn run(
    weak: &slint::Weak<SettingsWindow>,
    state: &SharedState,
    name: &str,
    work: impl FnOnce(&Env) -> Result<Outcome, String> + Send + 'static,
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
                    Ok(outcome) => {
                        s.assoc = Some(outcome.defaults);
                        s.assoc_problem = outcome.problem;
                        if outcome.report.is_some() {
                            s.assoc_report = outcome.report;
                        }
                    }
                    Err(error) => {
                        s.assoc_report = Some(Report {
                            ok: false,
                            text: error,
                            kind: -1,
                        });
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_report_names_what_did_not_take_effect() {
        let png = MediaFormat::from_path(Path::new("a.png"));
        let jpeg = MediaFormat::from_path(Path::new("a.jpg"));
        let gif = MediaFormat::from_path(Path::new("a.gif"));
        let (ok, text) = report(&[png, jpeg], &[], &HashSet::from([png, jpeg]));
        assert!(ok);
        assert_eq!(text, "RustView is now the default application of 2 formats.");

        let (ok, text) = report(&[png, jpeg], &[gif], &HashSet::from([png]));
        assert!(!ok);
        assert!(text.starts_with("RustView is now the default application of 1 format. 1 format went back"));
        assert!(text.ends_with(&format!(
            "Not taken over (another list of the system wins): {}.",
            jpeg.spec().name
        )));
    }
}
