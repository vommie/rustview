//! The pages of the Settings window, in the order of its sidebar.

/// One page of the Settings window; its index is its place in the sidebar (`active-category` of the window).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    General,
    Folders,
    Appearance,
    Performance,
    Formats,
    Viewer,
    Multiview,
    ImageEdit,
    TagsRatings,
    Hotkeys,
    Api,
    Debug,
}

impl Page {
    /// Every page, in the sidebar's order.
    pub const ALL: [Self; 12] = [
        Self::General,
        Self::Folders,
        Self::Appearance,
        Self::Performance,
        Self::Formats,
        Self::Viewer,
        Self::Multiview,
        Self::ImageEdit,
        Self::TagsRatings,
        Self::Hotkeys,
        Self::Api,
        Self::Debug,
    ];

    /// Its place in the sidebar.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    /// The page at `index` of the sidebar.
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// Its stable name in the settings file (`view.settings_page`); never rename one.
    pub const fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Folders => "folders",
            Self::Appearance => "appearance",
            Self::Performance => "performance",
            Self::Formats => "formats",
            Self::Viewer => "viewer",
            Self::Multiview => "multiview",
            Self::ImageEdit => "image_edit",
            Self::TagsRatings => "tags_ratings",
            Self::Hotkeys => "hotkeys",
            Self::Api => "api",
            Self::Debug => "debug",
        }
    }

    /// The page stored as `id` (General for an unknown name, e.g. a hand-edited file).
    pub fn from_id(id: &str) -> Self {
        Self::ALL.into_iter().find(|p| p.id() == id).unwrap_or(Self::General)
    }

    /// Its title in the sidebar.
    pub const fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Folders => "Folders",
            Self::Appearance => "Appearance & Grid",
            Self::Performance => "Performance & Cache",
            Self::Formats => "File Formats",
            Self::Viewer => "Viewer",
            Self::Multiview => "Multiview",
            Self::ImageEdit => "Image Edit",
            Self::TagsRatings => "Tags & Ratings",
            Self::Hotkeys => "Hotkeys",
            Self::Api => "API",
            Self::Debug => "Debug",
        }
    }

    /// Other words that find the page itself.
    pub const fn keywords(self) -> &'static str {
        match self {
            Self::General => "root confirmations about version license",
            Self::Folders => "tree directories hidden",
            Self::Appearance => "theme look grid tiles badges tooltips type ahead",
            Self::Performance => "speed memory ram cache threads thumbnails database",
            Self::Formats => "extensions file types images videos decoders",
            Self::Viewer => "tabs open double click background",
            Self::Multiview => "fullscreen player video bar zoom sound monitor",
            Self::ImageEdit => "crop save export quality jpeg png webp",
            Self::TagsRatings => "tag history tree compact rating",
            Self::Hotkeys => "keyboard shortcuts keys bindings",
            Self::Api => "command line cli external stubs",
            Self::Debug => "logs diagnostics privacy report",
        }
    }
}
