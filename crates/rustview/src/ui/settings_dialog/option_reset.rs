//! The reset arrow of every option (`ui/settings_item.slint`, `RustCut`'s `ResetArrow`): Slint asks whether an option
//! differs from its default and what the default is, Rust answers from the catalog
//! (`rustview_core::settings::catalog`). The set of changed options is worked out once after every apply and every
//! fill; `SettingsUi.revision` then goes up, so every arrow asks again.

#[allow(
    clippy::wildcard_imports,
    reason = "the page helpers and constants of the settings window module"
)]
use super::*;
use crate::ui::SettingsUi;
use rustview_core::settings::catalog;
use std::collections::HashSet;

/// The options that differ from their defaults, as the arrows see them.
#[derive(Default)]
pub(super) struct ChangedOptions {
    keys: RefCell<HashSet<&'static str>>,
    defaults: AppSettings,
}

impl ChangedOptions {
    pub(super) fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Works the set out again for `settings` and lets the arrows of `window` ask again.
    pub(super) fn refresh(&self, window: &SettingsWindow, settings: &AppSettings) {
        let keys: HashSet<&'static str> = catalog::changed_keys(settings, &self.defaults).into_iter().collect();
        let differs = *self.keys.borrow() != keys;
        *self.keys.borrow_mut() = keys;
        if differs {
            let ui = window.global::<SettingsUi>();
            ui.set_revision(ui.get_revision().wrapping_add(1));
        }
    }

    fn is_changed(&self, key: &str) -> bool {
        self.keys.borrow().contains(key)
    }

    fn default_text(&self, key: &str) -> String {
        catalog::find(key)
            .map(|spec| spec.default_text(&self.defaults))
            .unwrap_or_default()
    }
}

impl SettingsDialogController {
    /// Connects the arrows of `window`: their state and the reset itself.
    pub(super) fn register_option_reset(
        window: &SettingsWindow,
        changed: &Rc<ChangedOptions>,
        ctx: &apply::ApplyContext,
    ) {
        let ui = window.global::<SettingsUi>();

        let state = Rc::clone(changed);
        ui.on_changed(move |key, _revision| state.is_changed(key.as_str()));

        let state = Rc::clone(changed);
        ui.on_default_text(move |key| state.default_text(key.as_str()).into());

        let state = Rc::clone(changed);
        let ctx = ctx.clone();
        let weak = window.as_weak();
        ui.on_reset(move |key| {
            let Some(w) = weak.upgrade() else { return };
            let Some(spec) = catalog::find(key.as_str()) else {
                tracing::warn!(key = %key, "[Settings: Reset] No such option in the catalog");
                return;
            };
            // What the window shows is saved first, so only this option changes.
            Self::apply_from_window(&w, &ctx);
            let mut settings = ctx.mgr.get();
            if spec.reset(&mut settings, &state.defaults) {
                tracing::info!(key = spec.key, "[Settings: Reset] Option back to its default");
                ctx.mgr.update(&settings);
                let settings = ctx.mgr.get();
                Self::fill(&ctx, &w, &settings);
                if spec.key == "image_edit.crop.aspect_ratios" {
                    w.set_image_edit_ratio_error(slint::SharedString::new());
                }
            }
            state.refresh(&w, &ctx.mgr.get());
        });
    }
}
