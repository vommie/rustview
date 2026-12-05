//! The entries of the search that are not options of the catalog: every action of the Hotkeys page and every format of
//! the File Formats page (both are rows of their pages, made from their own tables).

use crate::ui::hotkeys;
use crate::ui::keymap::Action;
use rustview_core::media::{FORMAT_SPECS, MediaType};
use rustview_core::settings::catalog::Page;
use rustview_core::settings::finder::{Entry, Target};

/// The hotkey actions and the file formats as entries of the search.
pub(super) fn entries() -> Vec<Entry> {
    let keymap = hotkeys::keymap();
    let actions = Action::ALL.iter().map(|&action| Entry {
        target: Target::Hotkey(action.id().to_owned()),
        page: Page::Hotkeys,
        group: action.area().title().to_owned(),
        label: action.title().to_owned(),
        help: keymap.tooltip_keys(action),
        choices: Vec::new(),
        keywords: format!("hotkey shortcut key {}", action.id().replace(['.', '_', '-'], " ")),
    });
    let formats = FORMAT_SPECS.iter().filter_map(|spec| {
        let group = match spec.media_type? {
            MediaType::Image => "Images",
            MediaType::Video => "Videos",
        };
        Some(Entry {
            target: Target::Format(spec.id.to_owned()),
            page: Page::Formats,
            group: group.to_owned(),
            label: spec.name.to_owned(),
            help: spec.long_name.to_owned(),
            choices: Vec::new(),
            keywords: format!("format extension {}", spec.extensions.join(" ")),
        })
    });
    actions.chain(formats).collect()
}
