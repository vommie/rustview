//! When an "Open" action asks first and what it says. Pure: no Slint, no settings access.

use rustview_core::settings::schema::MIN_CONFIRM_OPEN_FILE_COUNT;

/// What the user is about to open; decides the wording of the question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenKind {
    Default,
    OpenWith,
    FileManager,
    Tabs,
    BackgroundTabs,
    /// Files the system hands in at once (a selection in a file manager): one tab pages through them.
    SystemFiles,
}

impl OpenKind {
    fn action(self, count: usize) -> String {
        match self {
            Self::Default => format!("open {count} files with their default applications"),
            Self::OpenWith => format!("open {count} files with an application"),
            Self::FileManager => format!("show {count} items in the File Manager"),
            Self::Tabs => format!("open {count} files in tabs"),
            Self::BackgroundTabs => format!("open {count} files in background tabs"),
            Self::SystemFiles => format!("open {count} files from another application in a tab"),
        }
    }

    /// Where the limit of this kind is set.
    pub fn hint(self) -> &'static str {
        match self {
            Self::SystemFiles => SYSTEM_HINT,
            _ => HINT,
        }
    }

    pub fn log_name(self) -> &'static str {
        match self {
            Self::Default => "open",
            Self::OpenWith => "open-with",
            Self::FileManager => "file-manager",
            Self::Tabs => "tabs",
            Self::BackgroundTabs => "background-tabs",
            Self::SystemFiles => "system-files",
        }
    }
}

/// True when `count` items reach the configured limit. A single item never asks, whatever the limit.
pub fn needs_confirmation(count: usize, limit: u32) -> bool {
    let limit = limit.max(MIN_CONFIRM_OPEN_FILE_COUNT) as usize;
    count >= limit
}

pub fn message(kind: OpenKind, count: usize) -> String {
    format!(
        "You are about to {} at once. Do you want to continue?",
        kind.action(count)
    )
}

pub const HINT: &str = "You can change this limit in Settings > General > Confirmations.";
pub const SYSTEM_HINT: &str = "You can change this limit in Settings > Viewer > Files Opened From the System.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_counts_from_two_and_each_kind_names_its_setting() {
        assert!(!needs_confirmation(1, 0), "a single file never asks");
        assert!(!needs_confirmation(4, 5));
        assert!(needs_confirmation(5, 5));
        assert!(needs_confirmation(2, 1), "the limit is at least two");
        assert_eq!(OpenKind::SystemFiles.hint(), SYSTEM_HINT);
        assert_eq!(OpenKind::Tabs.hint(), HINT);
        assert_eq!(
            message(OpenKind::SystemFiles, 7),
            "You are about to open 7 files from another application in a tab at once. Do you want to continue?"
        );
    }
}
