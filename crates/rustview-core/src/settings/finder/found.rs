//! The results of a search, as the Settings window shows them.

use super::Entry;
use crate::search::{Hit, segments};
use crate::settings::catalog::Page;

/// One found entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundRow {
    /// Its place in the finder's entries.
    pub entry: usize,
    /// Its label cut at the matched parts: (text, matched).
    pub label: Vec<(String, bool)>,
    pub help: String,
}

/// The hits of one card of one page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundGroup {
    pub page: Page,
    /// "Page › Card", or the page alone for the page itself.
    pub title: String,
    pub rows: Vec<FoundRow>,
}

/// Everything a query found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The best card first; inside a card the best hit first.
    pub groups: Vec<FoundGroup>,
    /// The hits of each page, by its sidebar index.
    pub per_page: [usize; Page::ALL.len()],
    /// The entries in the order they are shown (what the arrow keys walk through).
    pub order: Vec<usize>,
}

impl Found {
    pub(super) fn group(entries: &[Entry], hits: &[Hit]) -> Self {
        let mut found = Self::default();
        for hit in hits {
            let Some(entry) = entries.get(hit.doc) else { continue };
            if let Some(count) = found.per_page.get_mut(entry.page.index()) {
                *count += 1;
            }
            let title = if entry.group.is_empty() {
                entry.page.title().to_owned()
            } else {
                format!("{} \u{203a} {}", entry.page.title(), entry.group)
            };
            let row = FoundRow {
                entry: hit.doc,
                label: segments(&entry.label, &hit.marks),
                help: entry.help.clone(),
            };
            match found
                .groups
                .iter_mut()
                .find(|g| g.page == entry.page && g.title == title)
            {
                Some(group) => group.rows.push(row),
                None => found.groups.push(FoundGroup {
                    page: entry.page,
                    title,
                    rows: vec![row],
                }),
            }
        }
        found.order = found
            .groups
            .iter()
            .flat_map(|g| g.rows.iter().map(|r| r.entry))
            .collect();
        found
    }

    /// The number of hits.
    pub fn total(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The hit after (`delta` 1) or before (-1) the one at `current` of [`Self::order`], going round at the ends; the
    /// first step down picks the first hit, the first step up the last.
    pub fn step(&self, current: Option<usize>, delta: i32) -> Option<usize> {
        let len = self.order.len();
        if len == 0 {
            return None;
        }
        Some(match current.filter(|c| *c < len) {
            None if delta < 0 => len - 1,
            None => 0,
            Some(c) if delta < 0 => (c + len - 1) % len,
            Some(c) => (c + 1) % len,
        })
    }
}
