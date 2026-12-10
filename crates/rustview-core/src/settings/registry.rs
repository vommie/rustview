use super::diff::SettingsDiff;
use super::obscurer::LogObscurer;
use super::schema::AppSettings;
use super::store::SettingsStore;
use crate::media::FormatPolicy;
use parking_lot::RwLock;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How long a background save waits for further changes before it writes (see `save_quiet_async`).
const ASYNC_SAVE_DELAY: Duration = Duration::from_millis(300);

pub type SettingsChangeHook = Box<dyn Fn(&AppSettings, &AppSettings, &SettingsDiff) + Send + Sync>;

/// Pure decoupled settings manager and intelligent delta subscriber registry.
pub struct SettingsManager {
    store: SettingsStore,
    current: Arc<RwLock<AppSettings>>,
    hooks: RwLock<Vec<SettingsChangeHook>>,
    /// A background saver waits to write; further background saves ride along with it.
    save_pending: Arc<AtomicBool>,
    /// Background savers started so far (diagnostics and tests).
    savers_started: AtomicU64,
}

impl SettingsManager {
    pub fn new(config_dir: &Path) -> Arc<Self> {
        let store = SettingsStore::new(config_dir);
        let loaded = store.load();
        LogObscurer::set_obfuscate(loaded.debug.obfuscate_logs);
        FormatPolicy::set(loaded.formats.format_mask());
        crate::library::folder_walker::set_dot_hidden_support(loaded.folders.support_dot_hidden_files);
        let current = Arc::new(RwLock::new(loaded));

        Arc::new(Self {
            store,
            current,
            hooks: RwLock::new(Vec::new()),
            save_pending: Arc::new(AtomicBool::new(false)),
            savers_started: AtomicU64::new(0),
        })
    }

    pub fn get(&self) -> AppSettings {
        self.current.read().clone()
    }

    /// Evaluates settings deltas, persists changes atomically, and selectively notifies subscribers.
    /// If no actual settings were changed, all costly view resets and background reloads are bypassed.
    pub fn update(&self, new_settings: &AppSettings) {
        let t0 = Instant::now();
        let (old_settings, diff) = {
            let reader = self.current.read();
            let old = reader.clone();
            let diff = SettingsDiff::compute(&old, new_settings);
            (old, diff)
        };

        if !diff.has_changes {
            tracing::info!(
                "[SettingsManager: Diff] Settings save requested with ZERO changes. Bypassing disk I/O and all UI view resets."
            );
            return;
        }

        // Live update log obfuscator state before emitting detailed summary
        LogObscurer::set_obfuscate(new_settings.debug.obfuscate_logs);
        FormatPolicy::set(new_settings.formats.format_mask());
        crate::library::folder_walker::set_dot_hidden_support(new_settings.folders.support_dot_hidden_files);

        let summary = diff.detailed_summary(&old_settings, new_settings);
        tracing::info!(
            changed_items_count = summary.len(),
            changes = ?summary,
            "[SettingsManager: Diff] Granular settings modification detected"
        );

        {
            let mut writer = self.current.write();
            *writer = new_settings.clone();
        }

        if let Err(e) = self.persist() {
            tracing::error!(error = %e, "[SettingsManager] Failed to persist settings to disk");
        } else {
            tracing::debug!(
                elapsed_us = t0.elapsed().as_micros(),
                "[SettingsManager] Settings JSON file atomically written to disk"
            );
        }

        let hooks = self.hooks.read();
        for hook in hooks.iter() {
            hook(&old_settings, new_settings, &diff);
        }
    }

    /// Persists settings quietly without triggering subscriber reload loops.
    pub fn save_quiet(&self, settings: &AppSettings) {
        LogObscurer::set_obfuscate(settings.debug.obfuscate_logs);
        FormatPolicy::set(settings.formats.format_mask());
        crate::library::folder_walker::set_dot_hidden_support(settings.folders.support_dot_hidden_files);
        {
            let mut writer = self.current.write();
            *writer = settings.clone();
        }
        if let Err(e) = self.persist() {
            tracing::error!(error = %e, "[SettingsManager] Failed to persist settings to disk");
        }
    }

    /// Writes the current in-memory settings to disk. Writers take turns and each one writes whatever is current once it is
    /// its turn, so the file never ends up older than the state in memory.
    fn persist(&self) -> Result<(), std::io::Error> {
        self.store.save_latest(|| self.current.read().clone())
    }

    /// Makes sure the file on disk holds the current settings: waits for a background saver that is writing right now and
    /// writes once more. Called when the application exits.
    pub fn flush(&self) {
        match self.persist() {
            Ok(()) => tracing::info!("[SettingsManager: Flush] Settings written to disk"),
            Err(e) => tracing::error!(error = %e, "[SettingsManager: Flush] Failed to write the settings to disk"),
        }
    }

    /// Takes the settings over in memory at once and writes them to disk a moment later on a background thread. Calls that
    /// follow each other closely (a resizer that is dragged reports every pointer movement) share one write: while a saver
    /// waits, a further call only updates the memory, and the saver writes whatever is current when its wait is over.
    pub fn save_quiet_async(&self, settings: &AppSettings) {
        LogObscurer::set_obfuscate(settings.debug.obfuscate_logs);
        FormatPolicy::set(settings.formats.format_mask());
        crate::library::folder_walker::set_dot_hidden_support(settings.folders.support_dot_hidden_files);
        {
            let mut writer = self.current.write();
            *writer = settings.clone();
        }
        if self.save_pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let store = self.store.clone();
        let current = self.current.clone();
        let pending = self.save_pending.clone();
        let spawned = std::thread::Builder::new()
            .name("settings-async-saver".into())
            .spawn(move || {
                std::thread::sleep(ASYNC_SAVE_DELAY);
                // Cleared before the state is read: a change that arrives from here on starts a saver of its own.
                pending.store(false, Ordering::Release);
                if let Err(e) = store.save_latest(|| current.read().clone()) {
                    tracing::error!(error = %e, "[SettingsManager] Failed to persist settings to disk");
                }
            });
        match spawned {
            Ok(_) => {
                self.savers_started.fetch_add(1, Ordering::Relaxed);
            }
            Err(e) => {
                self.save_pending.store(false, Ordering::Release);
                tracing::error!(error = %e, "[SettingsManager] No thread for saving the settings; they are written when the application exits");
            }
        }
    }

    /// Registers an event hook that receives the previous settings, new settings, and the computed granular diff.
    pub fn subscribe<F>(&self, hook: F)
    where
        F: Fn(&AppSettings, &AppSettings, &SettingsDiff) + Send + Sync + 'static,
    {
        self.hooks.write().push(Box::new(hook));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_of_background_saves_is_written_once_with_the_last_state() {
        let dir = tempfile::tempdir().expect("a temporary folder");
        let manager = SettingsManager::new(dir.path());
        let mut settings = manager.get();
        for width in 1..=50u8 {
            settings.view.sidebar_left_width = 200.0 + f32::from(width);
            manager.save_quiet_async(&settings);
        }
        assert_eq!(
            manager.savers_started.load(Ordering::Relaxed),
            1,
            "one saver for the whole burst"
        );
        assert!(
            (manager.get().view.sidebar_left_width - 250.0).abs() < f32::EPSILON,
            "memory holds the last state at once"
        );

        std::thread::sleep(ASYNC_SAVE_DELAY * 3);
        let stored = SettingsStore::new(dir.path()).load();
        assert!(
            (stored.view.sidebar_left_width - 250.0).abs() < f32::EPSILON,
            "the file holds the last state"
        );

        settings.view.sidebar_left_width = 300.0;
        manager.save_quiet_async(&settings);
        assert_eq!(
            manager.savers_started.load(Ordering::Relaxed),
            2,
            "a later change starts a saver again"
        );
        manager.flush();
        let stored = SettingsStore::new(dir.path()).load();
        assert!(
            (stored.view.sidebar_left_width - 300.0).abs() < f32::EPSILON,
            "a flush does not wait for the saver"
        );
    }
}
