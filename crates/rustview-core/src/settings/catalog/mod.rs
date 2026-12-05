//! The catalog of every option of the Settings window: one declarative entry per option row (key, page, card, label,
//! help, extra search words, how its default reads) with what it changes in [`AppSettings`]. It is the single source of
//! truth of the window's search index, of the reset arrow at the end of each row ("differs from its default") and of the
//! default named in the arrow's tooltip.
//!
//! The pages draw their rows themselves (`ui/settings_page_*.slint`); each row names its catalog key
//! (`SettingItem { key: "..."; }`). The policy test `tests/settings_catalog_policy.rs` keeps both in step: every key
//! of the catalog has exactly one row and every row's key is in the catalog, with the same label.

mod debug;
mod general;
mod image_edit;
mod multiview;
mod page;
mod performance;
mod show;
mod synonyms;
mod viewer;

#[cfg(test)]
mod tests;

use std::sync::LazyLock;

pub use page::Page;
pub use show::Show;
pub use synonyms::SYNONYMS;

use super::AppSettings;

/// One option of the Settings window.
#[derive(Clone, Copy)]
pub struct Spec {
    /// Stable id, the settings.json path of its (first) field, e.g. `appearance.show_filenames`.
    pub key: &'static str,
    pub page: Page,
    /// The card it stands in.
    pub group: &'static str,
    /// The row's label, exactly as the page shows it.
    pub label: &'static str,
    /// Its description (may be empty).
    pub help: &'static str,
    /// Other words that find it ("dark" for the theme).
    pub keywords: &'static str,
    /// How its value reads (the default in the reset arrow's tooltip, the choices for the search).
    pub show: Show,
    /// `false` for rows without a default to go back to (the root folder).
    pub resettable: bool,
    changed: fn(&AppSettings, &AppSettings) -> bool,
    reset: fn(&mut AppSettings, &AppSettings),
    value: fn(&AppSettings) -> serde_json::Value,
}

impl Spec {
    /// The option differs from its default (never for a row that cannot be reset).
    pub fn changed(&self, current: &AppSettings, defaults: &AppSettings) -> bool {
        self.resettable && (self.changed)(current, defaults)
    }

    /// Puts the option back to its default; `true` when that changed something.
    pub fn reset(&self, current: &mut AppSettings, defaults: &AppSettings) -> bool {
        if !self.changed(current, defaults) {
            return false;
        }
        (self.reset)(current, defaults);
        true
    }

    /// The default in words ("190 px", "On", "4:3 (Standard)").
    pub fn default_text(&self, defaults: &AppSettings) -> String {
        self.show.words(&(self.value)(defaults), defaults)
    }

    /// The labels of the choices it offers (searched as choices).
    pub fn choices(&self) -> Vec<&'static str> {
        self.show.choice_labels()
    }
}

impl std::fmt::Debug for Spec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spec")
            .field("key", &self.key)
            .field("page", &self.page)
            .finish_non_exhaustive()
    }
}

/// A clone that clippy does not take for a needless one on `Copy` fields (the macro clones every field alike).
#[doc(hidden)]
pub fn take<T: Clone>(value: &T) -> T {
    value.clone()
}

/// One option: key, page, card, label, help, keywords, how its value reads, then the fields it covers (the first one is
/// shown as its default; a reset puts every field back).
macro_rules! opt {
    ($key:literal, $page:ident, $group:literal, $label:literal, $help:literal, $kw:literal, $show:expr,
     $($first:ident).+ $(, $($f:ident).+)* $(,)?) => {
        $crate::settings::catalog::Spec::new_option(
            $key,
            $crate::settings::catalog::Page::$page,
            $group,
            $label,
            $help,
            $kw,
            $show,
            |s, d| s.$($first).+ != d.$($first).+ $(|| s.$($f).+ != d.$($f).+)*,
            |s, d| {
                s.$($first).+ = $crate::settings::catalog::take(&d.$($first).+);
                $(s.$($f).+ = $crate::settings::catalog::take(&d.$($f).+);)*
            },
            |d| serde_json::to_value(&d.$($first).+).unwrap_or_default(),
        )
    };
}

/// A row that is found by the search but has no default to go back to.
macro_rules! info {
    ($key:literal, $page:ident, $group:literal, $label:literal, $help:literal, $kw:literal) => {
        $crate::settings::catalog::Spec::new_info(
            $key,
            $crate::settings::catalog::Page::$page,
            $group,
            $label,
            $help,
            $kw,
        )
    };
}

pub(crate) use {info, opt};

impl Spec {
    #[doc(hidden)]
    #[expect(clippy::too_many_arguments, reason = "called only by the `opt!` macro")]
    pub const fn new_option(
        key: &'static str,
        page: Page,
        group: &'static str,
        label: &'static str,
        help: &'static str,
        keywords: &'static str,
        show: Show,
        changed: fn(&AppSettings, &AppSettings) -> bool,
        reset: fn(&mut AppSettings, &AppSettings),
        value: fn(&AppSettings) -> serde_json::Value,
    ) -> Self {
        Self {
            key,
            page,
            group,
            label,
            help,
            keywords,
            show,
            resettable: true,
            changed,
            reset,
            value,
        }
    }

    #[doc(hidden)]
    pub const fn new_info(
        key: &'static str,
        page: Page,
        group: &'static str,
        label: &'static str,
        help: &'static str,
        keywords: &'static str,
    ) -> Self {
        Self {
            key,
            page,
            group,
            label,
            help,
            keywords,
            show: Show::Plain,
            resettable: false,
            changed: |_, _| false,
            reset: |_, _| {},
            value: |_| serde_json::Value::Null,
        }
    }
}

static ALL: LazyLock<Vec<Spec>> = LazyLock::new(|| {
    let mut all = Vec::new();
    all.extend(general::specs());
    all.extend(performance::specs());
    all.extend(viewer::specs());
    all.extend(multiview::specs());
    all.extend(image_edit::specs());
    all.extend(debug::specs());
    all
});

/// Every option, in the order of the pages.
pub fn all() -> &'static [Spec] {
    &ALL
}

/// The option with this key.
pub fn find(key: &str) -> Option<&'static Spec> {
    ALL.iter().find(|s| s.key == key)
}

/// The keys of every option that differs from its default.
pub fn changed_keys(current: &AppSettings, defaults: &AppSettings) -> Vec<&'static str> {
    ALL.iter()
        .filter(|s| s.changed(current, defaults))
        .map(|s| s.key)
        .collect()
}
