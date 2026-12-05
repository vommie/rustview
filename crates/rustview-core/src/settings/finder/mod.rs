//! The Settings window's search: the index of everything it finds (the pages, every option of the catalog, and what
//! the app adds: the actions of the keymap, the file formats) and the results grouped as the window shows them, by
//! page and card, best first, with the matched parts of each label and the number of hits per page.
//!
//! Pure: the app builds the extra entries, types the query and walks the hits with the arrow keys
//! (`ui/settings_dialog/search/`).

mod found;

#[cfg(test)]
mod tests;

pub use found::{Found, FoundGroup, FoundRow};

use super::catalog::{self, Page, SYNONYMS, Spec};
use crate::search::{Doc, Field, Index, Query, Synonyms};

/// Where a hit leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The page itself.
    Page,
    /// One option row of the catalog (its key).
    Option(&'static str),
    /// One action of the Hotkeys page (its id).
    Hotkey(String),
    /// One format of the File Formats page (its id).
    Format(String),
}

/// One thing the search finds.
#[derive(Debug, Clone)]
pub struct Entry {
    pub target: Target,
    pub page: Page,
    /// The card it stands in ("" = the page itself).
    pub group: String,
    pub label: String,
    pub help: String,
    pub choices: Vec<String>,
    pub keywords: String,
}

impl Entry {
    /// The entry of a page.
    pub fn page(page: Page) -> Self {
        Self {
            target: Target::Page,
            page,
            group: String::new(),
            label: page.title().to_owned(),
            help: String::new(),
            choices: Vec::new(),
            keywords: page.keywords().to_owned(),
        }
    }

    /// The entry of an option of the catalog.
    pub fn option(spec: &Spec) -> Self {
        Self {
            target: Target::Option(spec.key),
            page: spec.page,
            group: spec.group.to_owned(),
            label: spec.label.to_owned(),
            help: spec.help.to_owned(),
            choices: spec.choices().into_iter().map(str::to_owned).collect(),
            keywords: spec.keywords.to_owned(),
        }
    }

    fn doc(&self) -> Doc {
        let doc = Doc::new(&self.label);
        let doc = match &self.target {
            Target::Option(key) => doc.with_id(key),
            Target::Hotkey(id) | Target::Format(id) => doc.with(Field::Keyword, id),
            Target::Page => doc,
        };
        doc.with(Field::Keyword, &self.keywords)
            .with(Field::Choice, &self.choices.join(" "))
            .with(Field::Help, &self.help)
            .with(Field::Group, &self.group)
            .with(Field::Page, self.page.title())
    }
}

/// The search index of the Settings window.
#[derive(Debug, Clone, Default)]
pub struct Finder {
    entries: Vec<Entry>,
    index: Index,
}

impl Finder {
    /// The pages, every option of the catalog and `extra` (keymap actions, formats), in the order of the pages.
    pub fn new(extra: &[Entry]) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        for page in Page::ALL {
            entries.push(Entry::page(page));
            entries.extend(catalog::all().iter().filter(|s| s.page == page).map(Entry::option));
            entries.extend(extra.iter().filter(|e| e.page == page).cloned());
        }
        let docs = entries.iter().map(Entry::doc).collect();
        Self {
            entries,
            index: Index::new(docs, Synonyms::new(SYNONYMS)),
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn entry(&self, index: usize) -> Option<&Entry> {
        self.entries.get(index)
    }

    /// Everything `text` finds, grouped as the window shows it.
    pub fn find(&self, text: &str) -> Found {
        let hits = self.index.search(&Query::new(text));
        Found::group(&self.entries, &hits)
    }
}
