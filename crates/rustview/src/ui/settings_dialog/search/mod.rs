//! The search of the Settings window (`RustCut`'s, 0.0.128): the field at the top of the sidebar finds options, pages,
//! hotkeys and file formats (`rustview_core::settings::finder`); the results take the place of the page, the sidebar
//! counts the hits per page and dims the pages without any. Up and Down walk the hits, Enter or a click jumps to one
//! (its page opens, the row scrolls into view and flashes), Esc ends the search. The query is never stored.

mod extra;
mod jump;
mod view;

use crate::ui::{SettingsUi, SettingsWindow};
use rustview_core::search::MAX_QUERY_CHARS;
use rustview_core::settings::catalog::Page;
use rustview_core::settings::finder::{Finder, Found};
use rustview_core::settings::registry::SettingsManager;
use rustview_core::util::cast::SaturatingAs;
use slint::ComponentHandle;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

pub(super) use jump::JumpContext;

/// Opens `window` on the page shown last time and remembers every page shown (`view.settings_page`).
pub(super) fn remember_page(window: &SettingsWindow, manager: &Arc<SettingsManager>) {
    let page = Page::from_id(&manager.get().view.settings_page);
    window.set_active_category(page.index().saturating_as::<i32>());
    let manager = Arc::clone(manager);
    window.on_page_changed(move |index| {
        let Some(page) = usize::try_from(index).ok().and_then(Page::from_index) else {
            return;
        };
        let mut settings = manager.get();
        if settings.view.settings_page != page.id() {
            page.id().clone_into(&mut settings.view.settings_page);
            manager.save_quiet_async(&settings);
        }
    });
}

/// What the search of one Settings window knows.
#[derive(Default)]
pub(super) struct SettingsSearch {
    /// Built on the first keystroke (the hotkeys and formats it lists do not change while the app runs).
    finder: OnceCell<Finder>,
    found: RefCell<Option<Found>>,
    /// The hit the arrow keys stand on: its place in `Found::order`.
    current: Cell<Option<usize>>,
    rows: RefCell<view::ResultRows>,
}

impl SettingsSearch {
    /// Shows the pages in the sidebar and connects the field, the results and the sidebar of `window`.
    pub(super) fn install(window: &SettingsWindow, jump: &JumpContext) -> Rc<Self> {
        let search = Rc::new(Self::default());
        let ui = window.global::<SettingsUi>();
        view::show_pages(&ui, None);

        let (s, weak) = (Rc::clone(&search), window.as_weak());
        ui.on_search_edited(move |text| {
            if let Some(w) = weak.upgrade() {
                s.edited(&w, text.as_str());
            }
        });
        let s = Rc::clone(&search);
        ui.on_search_step(move |delta| s.step(delta));
        let (s, weak, j) = (Rc::clone(&search), window.as_weak(), jump.clone());
        ui.on_search_accept(move || {
            if let Some(w) = weak.upgrade() {
                s.accept(&w, &j);
            }
        });
        let (s, weak, j) = (Rc::clone(&search), window.as_weak(), jump.clone());
        ui.on_search_pick(move |index| {
            if let Some(w) = weak.upgrade()
                && let Ok(index) = usize::try_from(index)
            {
                s.open(&w, &j, index);
            }
        });
        let (s, weak) = (Rc::clone(&search), window.as_weak());
        ui.on_search_end(move || {
            if let Some(w) = weak.upgrade() {
                s.end(&w);
            }
        });
        let (s, weak) = (Rc::clone(&search), window.as_weak());
        ui.on_page_picked(move |page| {
            if let Some(w) = weak.upgrade() {
                s.end(&w);
                w.set_active_category(page);
            }
        });
        search
    }

    fn finder(&self) -> &Finder {
        self.finder.get_or_init(|| Finder::new(&extra::entries()))
    }

    fn edited(&self, window: &SettingsWindow, text: &str) {
        let ui = window.global::<SettingsUi>();
        if text.chars().count() > MAX_QUERY_CHARS {
            // The results of the last valid query stay; the field says why this one is not searched.
            ui.set_query_error(format!("At most {MAX_QUERY_CHARS} characters, for example \"zoom minimap\".").into());
            return;
        }
        ui.set_query_error(slint::SharedString::new());
        if text.trim().is_empty() {
            self.end(window);
            return;
        }
        let found = self.finder().find(text);
        tracing::debug!(hits = found.total(), "[Settings: Search] Query searched");
        self.current.set(None);
        let rows = view::show_found(&ui, &found);
        *self.rows.borrow_mut() = rows;
        *self.found.borrow_mut() = Some(found);
    }

    fn step(&self, delta: i32) {
        let found = self.found.borrow();
        let Some(found) = found.as_ref() else { return };
        let next = found.step(self.current.get(), delta);
        let rows = self.rows.borrow();
        rows.set_current(self.current.get(), false);
        rows.set_current(next, true);
        self.current.set(next);
    }

    fn accept(&self, window: &SettingsWindow, jump: &JumpContext) {
        let index = {
            let found = self.found.borrow();
            let Some(found) = found.as_ref() else { return };
            if found.is_empty() {
                return;
            }
            self.current.get().unwrap_or(0)
        };
        self.open(window, jump, index);
    }

    /// Opens the hit at `index` of the order the arrow keys walk.
    fn open(&self, window: &SettingsWindow, jump: &JumpContext, index: usize) {
        let entry = {
            let found = self.found.borrow();
            let Some(&entry) = found.as_ref().and_then(|f| f.order.get(index)) else {
                return;
            };
            entry
        };
        let Some(target) = self.finder().entry(entry).map(|e| (e.target.clone(), e.page)) else {
            return;
        };
        self.end(window);
        jump::to(window, jump, &target.0, target.1);
    }

    /// Ends the search: the field is empty, the page is shown again.
    fn end(&self, window: &SettingsWindow) {
        let ui = window.global::<SettingsUi>();
        ui.set_query(slint::SharedString::new());
        ui.set_query_error(slint::SharedString::new());
        ui.set_searching(false);
        ui.set_badge(slint::SharedString::new());
        ui.set_results(slint::ModelRc::default());
        view::show_pages(&ui, None);
        self.found.borrow_mut().take();
        self.current.set(None);
        *self.rows.borrow_mut() = view::ResultRows::default();
    }
}
