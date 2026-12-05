//! The search as the window shows it: the sidebar's pages with their counts, the result cards and the picked row.

use crate::icons::Icon;
use crate::ui::{SearchGroupView, SearchRowView, SearchSegment, SettingsPageView, SettingsUi};
use rustview_core::settings::catalog::Page;
use rustview_core::settings::finder::Found;
use rustview_core::util::cast::SaturatingAs;
use slint::{Model, ModelRc, SharedString, VecModel};
use std::rc::Rc;

/// The icon of a page in the sidebar.
fn page_icon(page: Page) -> Icon {
    match page {
        Page::General => Icon::PageGeneral,
        Page::Folders => Icon::PageFolders,
        Page::Appearance => Icon::PageAppearance,
        Page::Performance => Icon::PagePerformance,
        Page::Formats => Icon::PageFormats,
        Page::Viewer => Icon::PageViewer,
        Page::Multiview => Icon::PageMultiview,
        Page::ImageEdit => Icon::PageImageEdit,
        Page::TagsRatings => Icon::PageTags,
        Page::Hotkeys => Icon::PageHotkeys,
        Page::Api => Icon::PageApi,
        Page::Debug => Icon::PageDebug,
    }
}

/// Fills the sidebar: every page with its icon, and while searching its hits (pages without any are dimmed).
pub(super) fn show_pages(ui: &SettingsUi<'_>, found: Option<&Found>) {
    let pages: Vec<SettingsPageView> = Page::ALL
        .iter()
        .map(|&page| {
            let count = found.map_or(0, |f| f.per_page[page.index()]);
            SettingsPageView {
                title: page.title().into(),
                icon: page_icon(page).to_slint(),
                count: count.saturating_as::<i32>(),
                dimmed: found.is_some() && count == 0,
            }
        })
        .collect();
    ui.set_pages(ModelRc::new(VecModel::from(pages)));
}

/// The rows of the result cards, so the picked one can be marked in place (rebuilding them would lose the scroll place).
#[derive(Default)]
pub(super) struct ResultRows {
    /// For every place of the order the arrow keys walk: the row model of its card and its row there.
    places: Vec<(Rc<VecModel<SearchRowView>>, usize)>,
}

impl ResultRows {
    /// Marks the row at `place` of the order as the picked one, or not.
    pub(super) fn set_current(&self, place: Option<usize>, current: bool) {
        let Some((model, row)) = place.and_then(|p| self.places.get(p)) else {
            return;
        };
        if let Some(mut view) = model.row_data(*row) {
            view.current = current;
            model.set_row_data(*row, view);
        }
    }
}

/// Shows `found`: the result cards, the badge and the sidebar's counts.
/// `Found::order` is the rows of the cards one after the other, so a row's place is its count so far.
pub(super) fn show_found(ui: &SettingsUi<'_>, found: &Found) -> ResultRows {
    let mut places = Vec::with_capacity(found.order.len());
    let mut groups = Vec::with_capacity(found.groups.len());
    for group in &found.groups {
        let model = Rc::new(VecModel::<SearchRowView>::default());
        for row in &group.rows {
            let place = places.len();
            let label: Vec<SearchSegment> = row
                .label
                .iter()
                .map(|(text, marked)| SearchSegment {
                    text: text.into(),
                    marked: *marked,
                })
                .collect();
            model.push(SearchRowView {
                index: place.saturating_as::<i32>(),
                label: ModelRc::new(VecModel::from(label)),
                help: row.help.as_str().into(),
                current: false,
            });
            places.push((Rc::clone(&model), model.row_count() - 1));
        }
        groups.push(SearchGroupView {
            title: group.title.as_str().into(),
            rows: ModelRc::from(model),
        });
    }
    ui.set_results(ModelRc::new(VecModel::from(groups)));
    ui.set_badge(SharedString::from(found.total().to_string()));
    ui.set_searching(true);
    show_pages(ui, Some(found));
    ResultRows { places }
}
