//! Settings > Viewer, card "Files Opened From the System" (`viewer.system`): how files that the system hands in open.

use crate::ui::SettingsWindow;
use rustview_core::settings::ViewerSystemSettings;
use rustview_core::settings::schema::{
    MAX_CONFIRM_OPEN_FILE_COUNT, MAX_VIEWER_SYSTEM_PRELOAD_COUNT, MIN_CONFIRM_OPEN_FILE_COUNT,
    MIN_VIEWER_SYSTEM_PRELOAD_COUNT, VIEWER_SYSTEM_COLD_START_VIEWS, VIEWER_SYSTEM_TAB_MODES,
};
use rustview_core::util::cast::SaturatingAs;

fn index_of(names: &[&str], name: &str) -> i32 {
    names
        .iter()
        .position(|n| *n == name)
        .unwrap_or(0)
        .saturating_as::<i32>()
}

fn name_at(names: &[&str], index: i32) -> Option<String> {
    usize::try_from(index)
        .ok()
        .and_then(|i| names.get(i))
        .map(|n| (*n).to_owned())
}

pub(super) fn populate(window: &SettingsWindow, settings: &ViewerSystemSettings) {
    window.set_system_tab_mode_idx(index_of(&VIEWER_SYSTEM_TAB_MODES, &settings.tab_mode));
    window.set_system_focus_open_tab(settings.focus_open_tab);
    window.set_system_confirm_file_count(settings.confirm_file_count.saturating_as::<i32>());
    window.set_system_cold_start_idx(index_of(&VIEWER_SYSTEM_COLD_START_VIEWS, &settings.cold_start_view));
    window.set_system_toast(settings.toast);
    window.set_system_preload(settings.preload);
    window.set_system_preload_count(settings.preload_count.saturating_as::<i32>());
}

pub(super) fn save(window: &SettingsWindow, settings: &mut ViewerSystemSettings) {
    if let Some(mode) = name_at(&VIEWER_SYSTEM_TAB_MODES, window.get_system_tab_mode_idx()) {
        settings.tab_mode = mode;
    }
    settings.focus_open_tab = window.get_system_focus_open_tab();
    settings.confirm_file_count = window
        .get_system_confirm_file_count()
        .clamp(
            MIN_CONFIRM_OPEN_FILE_COUNT.saturating_as::<i32>(),
            MAX_CONFIRM_OPEN_FILE_COUNT.saturating_as::<i32>(),
        )
        .saturating_as::<u32>();
    if let Some(view) = name_at(&VIEWER_SYSTEM_COLD_START_VIEWS, window.get_system_cold_start_idx()) {
        settings.cold_start_view = view;
    }
    settings.toast = window.get_system_toast();
    settings.preload = window.get_system_preload();
    settings.preload_count = window
        .get_system_preload_count()
        .clamp(
            MIN_VIEWER_SYSTEM_PRELOAD_COUNT.saturating_as::<i32>(),
            MAX_VIEWER_SYSTEM_PRELOAD_COUNT.saturating_as::<i32>(),
        )
        .saturating_as::<u32>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_indexes_round_trip() {
        for (i, name) in VIEWER_SYSTEM_TAB_MODES.iter().enumerate() {
            assert_eq!(index_of(&VIEWER_SYSTEM_TAB_MODES, name), i.saturating_as::<i32>());
            assert_eq!(
                name_at(&VIEWER_SYSTEM_TAB_MODES, i.saturating_as::<i32>()).as_deref(),
                Some(*name)
            );
        }
        assert_eq!(index_of(&VIEWER_SYSTEM_COLD_START_VIEWS, "unknown"), 0);
        assert_eq!(name_at(&VIEWER_SYSTEM_COLD_START_VIEWS, -1), None);
        assert_eq!(name_at(&VIEWER_SYSTEM_COLD_START_VIEWS, 9), None);
    }
}
