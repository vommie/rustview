//! One-time changes of stored values, applied when the settings file is loaded: when a default changes and the old value of
//! existing settings has to follow once (after that the user's choice stays). The file is copied before it is changed.

use super::schema::AppSettings;
use std::fs;
use std::path::Path;

/// Applies every one-time change `settings` still needs; true when one was applied (the caller saves the settings).
pub fn apply(settings: &mut AppSettings) -> bool {
    let mut changed = false;
    let debug = &mut settings.debug;
    if !debug.log_files_default_applied {
        debug.log_files_default_applied = true;
        if !debug.log_files {
            debug.log_files = true;
            tracing::info!(
                "[Settings: Migration] Log files switched on once (on by default since 0.6.27; Settings > Debug switches them off)"
            );
        }
        changed = true;
    }
    changed
}

/// Copies the settings file to `settings.before-<version>.bak` next to it before a migration changes it; an existing backup
/// of the same version is kept.
pub fn back_up(file: &Path, version: &str) {
    let backup = file.with_extension(format!("before-{version}.bak"));
    if backup.exists() {
        return;
    }
    match fs::copy(file, &backup) {
        Ok(_) => {
            tracing::info!(backup = %backup.display(), "[Settings: Migration] Settings backed up before the migration");
        }
        Err(error) => tracing::warn!(%error, "[Settings: Migration] The settings could not be backed up"),
    }
}

#[cfg(test)]
mod tests {
    use super::apply;
    use crate::settings::schema::AppSettings;

    #[test]
    fn older_settings_get_the_log_files_once() {
        let mut settings: AppSettings = serde_json::from_str(r#"{"debug": {"log_files": false}}"#).unwrap();
        assert!(apply(&mut settings));
        assert!(settings.debug.log_files && settings.debug.log_files_default_applied);
        settings.debug.log_files = false;
        assert!(!apply(&mut settings), "the user's later choice stays");
        assert!(!settings.debug.log_files);
    }

    #[test]
    fn new_and_migrated_settings_need_nothing() {
        let mut settings = AppSettings::default();
        assert!(!apply(&mut settings));
        let mut settings: AppSettings =
            serde_json::from_str(r#"{"debug": {"log_files": false, "log_files_default_applied": true}}"#).unwrap();
        assert!(!apply(&mut settings));
        assert!(!settings.debug.log_files);
    }
}
