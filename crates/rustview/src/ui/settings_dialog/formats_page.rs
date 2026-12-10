//! Settings > File Formats: builds the rows of the page and keeps the switches the user is editing.
//!
//! Three switches per format (`docs/system_viewer.md` section 10): Library and Viewer work on copies of the settings
//! (`PageState::mask`, `PageState::viewer`), which the window applies a moment after each edit (every change of the
//! Settings window applies at once); Assoc. is the system's default application, read when the page is shown and written
//! at once on a click (`formats_assoc.rs`). Assoc. on switches the viewer on, viewer off switches Assoc. off. The numbers of indexed files per format are read from the library on a worker thread when the page
//! is opened (database only, never the drive).

use super::formats_assoc;
use crate::ui::models::format_count_with_locale;
use crate::ui::{FormatRowView, SettingsWindow, UnsupportedFormatView};
use parking_lot::Mutex;
use rustview_core::media::desktop_mime::format_mime_types;
use rustview_core::media::{FormatMask, MediaFormat, MediaType, UNSUPPORTED_FORMATS, catalog};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Reads how many active records each format owns (set by the owner of the library).
pub type FormatCounter = Arc<dyn Fn() -> HashMap<MediaFormat, u64> + Send + Sync>;

type FormatCounts = HashMap<MediaFormat, u64>;

#[derive(Default)]
pub(super) struct PageState {
    mask: FormatMask,
    viewer: FormatMask,
    filter: String,
    counts: Option<Arc<FormatCounts>>,
    counting: bool,
    /// The formats whose default application is `RustView` (`None` until read).
    pub(super) assoc: Option<HashSet<MediaFormat>>,
    /// The associations are being read or written.
    pub(super) assoc_busy: bool,
    /// Why the desktop cannot use `RustView`'s own desktop entry ("" when it can): the column is off while there is one.
    pub(super) assoc_problem: String,
    /// The result of the last write, or why a read or write failed.
    pub(super) assoc_report: Option<formats_assoc::Report>,
}

pub(super) type SharedState = Arc<Mutex<PageState>>;

/// Which switch of a row: the column of the page.
const LIBRARY: i32 = 0;
const VIEWER: i32 = 1;

#[derive(Default)]
pub struct FormatsPage {
    state: SharedState,
    counter: Mutex<Option<FormatCounter>>,
}

impl FormatsPage {
    pub fn set_counter(&self, counter: FormatCounter) {
        *self.counter.lock() = Some(counter);
    }

    /// Registers the callbacks of the page on a freshly created settings window.
    pub fn install(&self, window: &SettingsWindow) {
        let weak = window.as_weak();
        let state = self.state.clone();
        window.on_format_toggled(move |id, column, enabled| {
            if let (Some(format), Some(w)) = (MediaFormat::from_id(&id), weak.upgrade()) {
                Self::switch(&w, &state, &[format], column, enabled);
            }
        });

        let weak = window.as_weak();
        let state = self.state.clone();
        window.on_formats_set_all(move |kind, column, enabled| {
            let Some(w) = weak.upgrade() else { return };
            let media_type = if kind == 0 { MediaType::Image } else { MediaType::Video };
            // "All on / all off" applies to what the search shows, so a filtered list can be switched at once.
            let shown: Vec<MediaFormat> = {
                let s = state.lock();
                catalog(media_type, &s.filter).iter().map(|e| e.spec.format).collect()
            };
            Self::switch(&w, &state, &shown, column, enabled);
        });

        let weak = window.as_weak();
        let state = self.state.clone();
        window.on_formats_filter_edited(move |text| {
            if let Some(w) = weak.upgrade() {
                state.lock().filter = text.to_string();
                Self::render(&w, &state);
            }
        });

        let weak = window.as_weak();
        let state = self.state.clone();
        let counter = self.counter.lock().clone();
        window.on_formats_page_shown(move || {
            Self::start_counting(&weak, &state, counter.clone());
            formats_assoc::read(&weak, &state);
        });
    }

    /// Switches `column` of `formats` to `enabled`, with the coupling of Viewer and Assoc.
    fn switch(window: &SettingsWindow, state: &SharedState, formats: &[MediaFormat], column: i32, enabled: bool) {
        let (on, off) = {
            let mut s = state.lock();
            let assoc = s.assoc.clone().unwrap_or_default();
            match column {
                LIBRARY => {
                    s.mask = formats.iter().fold(s.mask, |m, &f| m.with(f, enabled));
                    (Vec::new(), Vec::new())
                }
                VIEWER => {
                    s.viewer = formats.iter().fold(s.viewer, |m, &f| m.with(f, enabled));
                    let dropped = if enabled {
                        Vec::new()
                    } else {
                        formats.iter().copied().filter(|f| assoc.contains(f)).collect()
                    };
                    (Vec::new(), dropped)
                }
                _ if s.assoc.is_none() || s.assoc_busy => return,
                _ if enabled => {
                    s.viewer = formats.iter().fold(s.viewer, |m, &f| m.with(f, true));
                    let added = formats
                        .iter()
                        .copied()
                        .filter(|f| !assoc.contains(f) && !format_mime_types(*f).is_empty())
                        .collect();
                    (added, Vec::new())
                }
                _ => (
                    Vec::new(),
                    formats.iter().copied().filter(|f| assoc.contains(f)).collect(),
                ),
            }
        };
        tracing::info!(
            column,
            enabled,
            formats = formats.len(),
            assoc_on = on.len(),
            assoc_off = off.len(),
            "[Settings: Formats] A switch column changed"
        );
        formats_assoc::write(&window.as_weak(), state, on, off);
        Self::render(window, state);
    }

    /// Narrows the page to `text` (a search hit of the Settings window: the name of a format).
    pub fn show_filtered(&self, window: &SettingsWindow, text: &str) {
        text.clone_into(&mut self.state.lock().filter);
        window.set_formats_filter_text(text.into());
        Self::render(window, &self.state);
    }

    /// Loads the saved policy into the page (called every time the dialog is shown, so unsaved edits are dropped).
    pub fn populate(&self, window: &SettingsWindow, saved: FormatMask, viewer: FormatMask) {
        {
            let mut s = self.state.lock();
            s.mask = saved;
            s.viewer = viewer;
            if !s.assoc_busy {
                // The desktop may have changed them since: read again when the page is shown.
                s.assoc = None;
                s.assoc_problem.clear();
                s.assoc_report = None;
            }
            s.filter.clear();
            s.counts = None;
        }
        window.set_formats_filter_text(SharedString::new());
        Self::render(window, &self.state);
        if window.get_active_category() == 4 {
            Self::start_counting(&window.as_weak(), &self.state, self.counter.lock().clone());
            formats_assoc::read(&window.as_weak(), &self.state);
        }
    }

    /// The formats the user has switched off, as stored in the settings.
    pub fn disabled_ids(&self) -> Vec<String> {
        self.state.lock().mask.disabled_ids()
    }

    /// The formats the user does not open from outside, as stored in the settings.
    pub fn viewer_disabled_ids(&self) -> Vec<String> {
        self.state.lock().viewer.disabled_ids()
    }

    /// Reads the counts on a worker thread; the page shows them as soon as they are in.
    fn start_counting(weak: &slint::Weak<SettingsWindow>, state: &SharedState, counter: Option<FormatCounter>) {
        let Some(counter) = counter else { return };
        {
            let mut s = state.lock();
            if s.counting || s.counts.is_some() {
                return;
            }
            s.counting = true;
        }
        let weak = weak.clone();
        let worker_state = state.clone();
        let spawned = std::thread::Builder::new().name("format-counts".into()).spawn(move || {
            let counts = Arc::new(counter());
            let state_for_ui = worker_state.clone();
            let delivered = weak.upgrade_in_event_loop(move |w| {
                {
                    let mut s = state_for_ui.lock();
                    s.counts = Some(counts);
                    s.counting = false;
                }
                Self::render(&w, &state_for_ui);
            });
            if delivered.is_err() {
                worker_state.lock().counting = false;
            }
        });
        if spawned.is_err() {
            state.lock().counting = false;
        }
    }

    pub(super) fn render(window: &SettingsWindow, state: &SharedState) {
        let (switches, filter, counts, report) = {
            let s = state.lock();
            let switches = Switches {
                mask: s.mask,
                viewer: s.viewer,
                assoc: s.assoc.clone(),
                busy: s.assoc_busy,
                problem: !s.assoc_problem.is_empty(),
            };
            window.set_formats_assoc_notice(s.assoc_problem.as_str().into());
            (switches, s.filter.clone(), s.counts.clone(), s.assoc_report.clone())
        };
        window.set_formats_assoc_active(switches.assoc.is_some() && !switches.busy && !switches.problem);
        let report = report.unwrap_or(formats_assoc::Report {
            ok: true,
            text: String::new(),
            kind: -1,
        });
        window.set_formats_assoc_report(report.text.into());
        window.set_formats_assoc_report_ok(report.ok);
        window.set_formats_assoc_report_kind(report.kind);
        let rows = PageRows::build(&switches, &filter, counts.as_deref());
        window.set_format_image_rows(ModelRc::new(VecModel::from(rows.images)));
        window.set_format_video_rows(ModelRc::new(VecModel::from(rows.videos)));
        window.set_formats_image_summary(rows.image_summary.into());
        window.set_formats_video_summary(rows.video_summary.into());
        window.set_formats_intro(rows.intro.into());
        window.set_formats_hidden_notice(rows.hidden_notice.into());
        window.set_format_unsupported(ModelRc::new(VecModel::from(
            UNSUPPORTED_FORMATS
                .iter()
                .map(|(title, text)| UnsupportedFormatView {
                    title: (*title).into(),
                    text: (*text).into(),
                })
                .collect::<Vec<_>>(),
        )));
    }
}

/// The three switches of every format.
struct Switches {
    mask: FormatMask,
    viewer: FormatMask,
    assoc: Option<HashSet<MediaFormat>>,
    busy: bool,
    /// The desktop cannot use `RustView`'s desktop entry.
    problem: bool,
}

impl Switches {
    fn assoc(&self, format: MediaFormat) -> bool {
        self.assoc.as_ref().is_some_and(|a| a.contains(&format))
    }

    /// Whether the Assoc. switch of `format` can be used, and its tooltip.
    fn assoc_cell(&self, format: MediaFormat, name: &str) -> (bool, String) {
        if format_mime_types(format).is_empty() {
            return (false, format!("Desktops do not know {name} files by a MIME type"));
        }
        if self.busy {
            return (false, "Writing the default applications...".to_owned());
        }
        if self.assoc.is_none() {
            return (false, "Reading the default applications...".to_owned());
        }
        if self.problem {
            return (
                false,
                "The desktop cannot use RustView's desktop entry (see the note above)".to_owned(),
            );
        }
        if self.assoc(format) {
            (true, format!("RustView is the default application of {name} files"))
        } else {
            (true, format!("Make RustView the default application of {name} files"))
        }
    }
}

/// Everything the page shows, computed from the policy, the search and the counts.
struct PageRows {
    images: Vec<FormatRowView>,
    videos: Vec<FormatRowView>,
    image_summary: String,
    video_summary: String,
    intro: String,
    hidden_notice: String,
}

impl PageRows {
    fn build(switches: &Switches, filter: &str, counts: Option<&FormatCounts>) -> Self {
        let mask = switches.mask;
        let images = Self::rows(MediaType::Image, switches, filter, counts);
        let videos = Self::rows(MediaType::Video, switches, filter, counts);
        let (image_on, image_total) = Self::totals(MediaType::Image, mask);
        let (video_on, video_total) = Self::totals(MediaType::Video, mask);

        let hidden_files: u64 = counts.map_or(0, |c| {
            mask.disabled_formats()
                .iter()
                .map(|f| c.get(f).copied().unwrap_or(0))
                .sum()
        });
        let hidden_notice = match hidden_files {
            0 => String::new(),
            1 => "1 indexed file belongs to a switched-off format. It stays in the library and is hidden everywhere until the format is switched on again.".to_string(),
            n => format!("{} indexed files belong to switched-off formats. They stay in the library and are hidden everywhere until the formats are switched on again.", format_count_with_locale(n)),
        };

        Self {
            images,
            videos,
            image_summary: Self::summary(MediaType::Image, switches, image_on, image_total),
            video_summary: Self::summary(MediaType::Video, switches, video_on, video_total),
            intro: format!(
                "{} of {} formats are on.",
                image_on + video_on,
                image_total + video_total
            ),
            hidden_notice,
        }
    }

    fn summary(kind: MediaType, switches: &Switches, on: usize, total: usize) -> String {
        let all = catalog(kind, "");
        let viewer = all.iter().filter(|e| switches.viewer.is_enabled(e.spec.format)).count();
        let text = format!("{on} of {total} in the library, {viewer} open from outside");
        if switches.assoc.is_none() {
            return text;
        }
        let assoc = all.iter().filter(|e| switches.assoc(e.spec.format)).count();
        format!("{text}, RustView is the default of {assoc}")
    }

    fn totals(kind: MediaType, mask: FormatMask) -> (usize, usize) {
        let all = catalog(kind, "");
        (all.iter().filter(|e| mask.is_enabled(e.spec.format)).count(), all.len())
    }

    fn rows(kind: MediaType, switches: &Switches, filter: &str, counts: Option<&FormatCounts>) -> Vec<FormatRowView> {
        let mask = switches.mask;
        catalog(kind, filter)
            .into_iter()
            .map(|entry| {
                let spec = entry.spec;
                let enabled = mask.is_enabled(spec.format);
                let (assoc_enabled, assoc_tip) = switches.assoc_cell(spec.format, spec.name);
                let indexed = counts.map_or(0, |c| c.get(&spec.format).copied().unwrap_or(0));
                let count_text = match indexed {
                    0 => String::new(),
                    1 if enabled => "1 file".to_string(),
                    1 => "1 file hidden".to_string(),
                    n if enabled => format!("{} files", format_count_with_locale(n)),
                    n => format!("{} files hidden", format_count_with_locale(n)),
                };
                FormatRowView {
                    id: spec.id.into(),
                    name: spec.name.into(),
                    long_name: spec.long_name.into(),
                    extensions: ModelRc::new(VecModel::from(
                        spec.extensions
                            .iter()
                            .map(|e| SharedString::from(*e))
                            .collect::<Vec<_>>(),
                    )),
                    decoder: spec.decoder.label().into(),
                    note: spec.note.into(),
                    count_text: count_text.into(),
                    count_is_hidden: !enabled && indexed > 0,
                    group_title: if entry.starts_group {
                        spec.group.title().into()
                    } else {
                        SharedString::new()
                    },
                    enabled,
                    viewer: switches.viewer.is_enabled(spec.format),
                    assoc: switches.assoc(spec.format),
                    assoc_enabled,
                    assoc_tip: assoc_tip.into(),
                }
            })
            .collect()
    }
}
