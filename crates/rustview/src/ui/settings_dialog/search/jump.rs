//! Opening a hit of the search: its page opens, an option row scrolls into view and flashes (`ui/settings_item.slint`),
//! a hotkey or a file format narrows its page to that row.

use super::super::debug_page::DebugPageController;
use super::super::formats_page::FormatsPage;
use super::super::hotkeys_page::HotkeysPageController;
use crate::ui::{SettingsUi, SettingsWindow};
use rustview_core::media::FORMAT_SPECS;
use rustview_core::settings::catalog::Page;
use rustview_core::settings::finder::Target;
use rustview_core::util::cast::SaturatingAs;
use slint::ComponentHandle;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// How long a row that was jumped to stays lit before it fades.
const FLASH: Duration = Duration::from_millis(1400);

/// The pages a jump narrows or opens a card of.
#[derive(Clone)]
pub(in super::super) struct JumpContext {
    pub formats: Arc<FormatsPage>,
    pub hotkeys: Rc<HotkeysPageController>,
    pub debug: Rc<DebugPageController>,
}

/// The card of Settings > Debug that holds `key` (the cards fold, a hit inside a closed one is opened first).
fn debug_card(key: &str) -> Option<&'static str> {
    match key {
        "debug.log_level" | "debug.log_files" | "debug.mpv_log" => Some("log"),
        "debug.obfuscate_logs" => Some("privacy"),
        _ => None,
    }
}

/// Opens `target` on `page`.
pub(super) fn to(window: &SettingsWindow, ctx: &JumpContext, target: &Target, page: Page) {
    tracing::info!(page = page.title(), "[Settings: Search] Jump to a hit");
    match target {
        Target::Page => window.set_active_category(page.index().saturating_as::<i32>()),
        Target::Option(key) => {
            if let Some(card) = debug_card(key) {
                ctx.debug.open_card(card);
            }
            window.set_active_category(page.index().saturating_as::<i32>());
            flash(window, key);
        }
        Target::Hotkey(id) => {
            window.set_active_category(page.index().saturating_as::<i32>());
            let title = crate::ui::keymap::Action::from_id(id).map_or("", |a| a.title());
            ctx.hotkeys.show_filtered(title);
        }
        Target::Format(id) => {
            window.set_active_category(page.index().saturating_as::<i32>());
            let name = FORMAT_SPECS
                .iter()
                .find(|spec| spec.id == id)
                .map_or("", |spec| spec.name);
            ctx.formats.show_filtered(window, name);
        }
    }
}

/// Lights the row of `key` and lets it fade again (a later jump keeps its own light).
fn flash(window: &SettingsWindow, key: &str) {
    let ui = window.global::<SettingsUi>();
    let serial = ui.get_flash_serial().wrapping_add(1);
    ui.set_flash_serial(serial);
    ui.set_flash_key(key.into());
    let weak = window.as_weak();
    slint::Timer::single_shot(FLASH, move || {
        if let Some(w) = weak.upgrade() {
            let ui = w.global::<SettingsUi>();
            if ui.get_flash_serial() == serial {
                ui.set_flash_key(slint::SharedString::new());
            }
        }
    });
}
