//! The paging list of a viewer tab (`docs/system_viewer.md`, section 7): the media a tab opened from outside pages through with
//! the keys and the wheel. Its entries come from the library (a folder of the library: its records, no drive access), from
//! one read of a folder outside the library (`read::from_dir`, names only) or from the files the user opened together (a
//! selection). The tab sorts and filters them here (pure): natural name order by default, date modified, date taken, size
//! or type, ascending or descending; images, videos or both.

pub mod read;
pub mod taken;

use crate::library::models::MediaId;
use crate::media::{MediaFormat, MediaType};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

/// One file of a paging list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEntry {
    pub path: PathBuf,
    /// The file name (what the name order compares).
    pub name: String,
    pub format: MediaFormat,
    pub media_type: MediaType,
    /// The record of a medium of the library; `None` for a file outside it (opened as a loose medium when shown).
    pub media_id: Option<MediaId>,
    /// Size in bytes and modification time (seconds); `None` until read (`read::fill_stats`, only for those sort orders).
    pub size: Option<u64>,
    pub modified: Option<i64>,
    /// When a photo was taken (EXIF), `None` when it has no date or was not read yet (`taken::fill`).
    pub taken: Option<i64>,
    /// Whether `taken` was read (a file is read once, whatever it holds).
    pub taken_read: bool,
}

/// The order of a paging list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListSort {
    #[default]
    Name,
    Modified,
    Taken,
    Size,
    Type,
}

impl ListSort {
    pub const ALL: [Self; 5] = [Self::Name, Self::Modified, Self::Taken, Self::Size, Self::Type];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Modified => "Date Modified",
            Self::Taken => "Date Taken",
            Self::Size => "Size",
            Self::Type => "Type",
        }
    }

    /// The order needs size and modification time of every file (one `stat` each).
    pub const fn needs_stats(self) -> bool {
        matches!(self, Self::Modified | Self::Size | Self::Taken)
    }
}

/// Which media a paging list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListContent {
    Images,
    Videos,
    #[default]
    Both,
}

impl ListContent {
    pub const ALL: [Self; 3] = [Self::Both, Self::Images, Self::Videos];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Both => "Images and Videos",
            Self::Images => "Images",
            Self::Videos => "Videos",
        }
    }

    pub fn shows(self, media_type: MediaType) -> bool {
        match self {
            Self::Both => true,
            Self::Images => media_type == MediaType::Image,
            Self::Videos => media_type == MediaType::Video,
        }
    }
}

/// Natural, case-insensitive order of file names (numbers by value: "img2" before "img10"), like the file manager.
pub fn compare_names(a: &str, b: &str) -> Ordering {
    alphanumeric_sort::compare_str(a.to_lowercase(), b.to_lowercase()).then_with(|| a.cmp(b))
}

fn compare(a: &ListEntry, b: &ListEntry, sort: ListSort) -> Ordering {
    let by_name = || compare_names(&a.name, &b.name);
    match sort {
        ListSort::Name => by_name(),
        ListSort::Modified => a.modified.cmp(&b.modified).then_with(by_name),
        // A file without a date sorts by its modification time among the others.
        ListSort::Taken => a.taken.or(a.modified).cmp(&b.taken.or(b.modified)).then_with(by_name),
        ListSort::Size => a.size.cmp(&b.size).then_with(by_name),
        ListSort::Type => a
            .format
            .default_extension()
            .cmp(b.format.default_extension())
            .then_with(by_name),
    }
}

/// The paging list of one viewer tab: every entry, and the ones shown in the chosen order.
#[derive(Debug, Clone, Default)]
pub struct PagingList {
    entries: Vec<ListEntry>,
    /// Indexes into `entries`, filtered by `content` and sorted by `sort`.
    order: Vec<usize>,
    sort: ListSort,
    descending: bool,
    content: ListContent,
}

impl PagingList {
    pub fn new(entries: Vec<ListEntry>, sort: ListSort, descending: bool, content: ListContent) -> Self {
        let mut list = Self {
            entries,
            order: Vec::new(),
            sort,
            descending,
            content,
        };
        list.arrange();
        list
    }

    fn arrange(&mut self) {
        let content = self.content;
        let mut order: Vec<usize> = (0..self.entries.len())
            .filter(|&i| content.shows(self.entries[i].media_type))
            .collect();
        let entries = &self.entries;
        let sort = self.sort;
        order.sort_by(|&a, &b| compare(&entries[a], &entries[b], sort));
        if self.descending {
            order.reverse();
        }
        self.order = order;
    }

    /// Sorts anew (the stats or dates needed for `sort` must have been filled in before).
    pub fn set_sort(&mut self, sort: ListSort, descending: bool) {
        self.sort = sort;
        self.descending = descending;
        self.arrange();
    }

    pub fn set_content(&mut self, content: ListContent) {
        self.content = content;
        self.arrange();
    }

    pub fn sort(&self) -> ListSort {
        self.sort
    }

    pub fn descending(&self) -> bool {
        self.descending
    }

    pub fn content(&self) -> ListContent {
        self.content
    }

    /// The number of shown entries.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The shown entry at `position`.
    pub fn get(&self, position: usize) -> Option<&ListEntry> {
        self.order.get(position).map(|&i| &self.entries[i])
    }

    /// Where `path` is among the shown entries.
    pub fn position_of(&self, path: &Path) -> Option<usize> {
        self.order.iter().position(|&i| self.entries[i].path == path)
    }

    /// Where the medium `id` is among the shown entries.
    pub fn position_of_media(&self, id: MediaId) -> Option<usize> {
        self.order.iter().position(|&i| self.entries[i].media_id == Some(id))
    }

    /// The file at `path` was opened as the medium `id` (a file outside the library becomes a loose medium when shown).
    pub fn set_media_id(&mut self, path: &Path, id: MediaId) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.path == path) {
            entry.media_id = Some(id);
        }
    }

    /// The file of medium `old` joined the library as `new` ("Move to Library...", "Copy to Library..."): its entry pages to
    /// the library medium from now on; a moved file also has its new path (`moved_to`). Returns whether an entry had it.
    pub fn adopted(&mut self, old: MediaId, new: MediaId, moved_to: Option<&Path>) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|e| e.media_id == Some(old)) else {
            return false;
        };
        entry.media_id = Some(new);
        if let Some(path) = moved_to {
            entry.path = path.to_path_buf();
        }
        true
    }

    /// Takes the entries back after a worker filled in stats or dates, keeping sort and content.
    pub fn replace_entries(&mut self, entries: Vec<ListEntry>) {
        self.entries = entries;
        self.arrange();
    }

    pub fn entries(&self) -> &[ListEntry] {
        &self.entries
    }

    /// Drops the entry of `path` (its file is gone); the shown positions after it move up.
    pub fn remove(&mut self, path: &Path) {
        if let Some(index) = self.entries.iter().position(|e| e.path == path) {
            self.entries.remove(index);
            self.arrange();
        }
    }

    /// The shown position `steps` away from `from` (negative = back), clamped to the list; `None` for an empty list.
    pub fn step(&self, from: usize, steps: isize) -> Option<usize> {
        let last = self.order.len().checked_sub(1)?;
        Some(from.saturating_add_signed(steps).min(last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, media_type: MediaType, size: u64, modified: i64) -> ListEntry {
        ListEntry {
            path: PathBuf::from(format!("/d/{name}")),
            name: name.to_owned(),
            format: MediaFormat::from_path(Path::new(name)),
            media_type,
            media_id: None,
            size: Some(size),
            modified: Some(modified),
            taken: None,
            taken_read: false,
        }
    }

    fn names(list: &PagingList) -> Vec<&str> {
        (0..list.len())
            .filter_map(|i| list.get(i))
            .map(|e| e.name.as_str())
            .collect()
    }

    #[test]
    fn names_sort_naturally_and_ignore_case() {
        let list = PagingList::new(
            vec![
                entry("img10.jpg", MediaType::Image, 1, 1),
                entry("IMG2.jpg", MediaType::Image, 1, 1),
                entry("img1.jpg", MediaType::Image, 1, 1),
                entry("b.mp4", MediaType::Video, 1, 1),
            ],
            ListSort::Name,
            false,
            ListContent::Both,
        );
        assert_eq!(names(&list), ["b.mp4", "img1.jpg", "IMG2.jpg", "img10.jpg"]);
    }

    #[test]
    fn sort_content_and_steps() {
        let mut list = PagingList::new(
            vec![
                entry("a.jpg", MediaType::Image, 30, 3),
                entry("b.mp4", MediaType::Video, 10, 1),
                entry("c.png", MediaType::Image, 20, 2),
            ],
            ListSort::Size,
            true,
            ListContent::Both,
        );
        assert_eq!(names(&list), ["a.jpg", "c.png", "b.mp4"]);
        list.set_sort(ListSort::Modified, false);
        assert_eq!(names(&list), ["b.mp4", "c.png", "a.jpg"]);
        list.set_content(ListContent::Images);
        assert_eq!(names(&list), ["c.png", "a.jpg"]);
        assert_eq!(list.position_of(Path::new("/d/a.jpg")), Some(1));
        assert_eq!(list.position_of(Path::new("/d/b.mp4")), None);
        list.set_media_id(Path::new("/d/a.jpg"), 7);
        assert_eq!(list.position_of_media(7), Some(1));
        list.set_sort(ListSort::Type, false);
        assert_eq!(names(&list), ["a.jpg", "c.png"]);
        assert_eq!(list.step(0, 5), Some(1));
        assert_eq!(list.step(1, -9), Some(0));
        assert!(list.adopted(7, 9, Some(Path::new("/lib/a.jpg"))));
        assert_eq!(list.position_of_media(9), Some(0));
        assert_eq!(list.position_of(Path::new("/lib/a.jpg")), Some(0));
        assert!(!list.adopted(7, 10, None));
        list.remove(Path::new("/lib/a.jpg"));
        assert_eq!(names(&list), ["c.png"]);
        assert_eq!(PagingList::default().step(0, 1), None);
    }

    #[test]
    fn photos_without_a_date_sort_by_their_modification_time() {
        let mut dated = entry("late.jpg", MediaType::Image, 1, 100);
        dated.taken = Some(5);
        let list = PagingList::new(
            vec![entry("plain.jpg", MediaType::Image, 1, 10), dated],
            ListSort::Taken,
            false,
            ListContent::Both,
        );
        assert_eq!(names(&list), ["late.jpg", "plain.jpg"]);
    }
}
