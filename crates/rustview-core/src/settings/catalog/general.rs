//! Options of the pages General, Folders, Appearance & Grid, File Formats, Tags & Ratings and API.

use super::{Show, Spec, info, opt};

const THEMES: &[(&str, &str)] = &[("system", "System"), ("dark", "Dark"), ("light", "Light")];
const ASPECTS: &[(&str, &str)] = &[
    ("1:1", "1:1 (Square)"),
    ("4:3", "4:3 (Standard)"),
    ("5:4", "5:4 (Landscape)"),
    ("16:9", "16:9 (Widescreen)"),
    ("3:4", "3:4 (Portrait)"),
    ("4:5", "4:5 (Portrait)"),
    ("9:16", "9:16 (Tall Portrait)"),
];
const OVERFLOW: &[(&str, &str)] = &[("hide", "Hide badges"), ("wrap", "Wrap badges")];

pub(super) fn specs() -> Vec<Spec> {
    let mut all = general();
    all.extend(folders());
    all.extend(appearance());
    all.extend(type_ahead());
    all.extend(others());
    all
}

fn general() -> Vec<Spec> {
    vec![
        info!(
            "general.root_folder",
            General,
            "Root Directory",
            "Root Directory",
            "Specifies the root directory for your media library. If not set, no folders or media are displayed.",
            "library base start folder browse"
        ),
        opt!(
            "general.ignore_nested_mounts",
            General,
            "Root Directory",
            "Ignore mount points inside the root directory during folder scans",
            "",
            "drives partitions usb network",
            Show::OnOff,
            general.ignore_nested_mounts
        ),
        opt!(
            "general.remember_last_folder",
            General,
            "Session",
            "Remember last opened folder on startup",
            "",
            "restore start",
            Show::OnOff,
            general.remember_last_folder
        ),
        opt!(
            "general.confirm_on_file_delete",
            General,
            "Confirmations",
            "Confirm before deleting files",
            "",
            "ask trash question",
            Show::OnOff,
            general.confirm_on_file_delete
        ),
        opt!(
            "general.confirm_open_file_count",
            General,
            "Confirmations",
            "Confirm before opening this many files at once or more",
            "Applies to Open, Open With, Open in File Manager and Open in (Background) Tabs.",
            "ask limit many",
            Show::Unit("files"),
            general.confirm_open_file_count
        ),
        opt!(
            "general.hold_to_confirm_ms",
            General,
            "Confirmations",
            "Hold to confirm (milliseconds)",
            "Buttons and menu entries that reset or discard something act only after they were held this long.",
            "press long click duration",
            Show::Unit("ms"),
            general.hold_to_confirm_ms
        ),
    ]
}

fn folders() -> Vec<Spec> {
    vec![
        opt!(
            "folders.auto_reveal_remembered_folder",
            Folders,
            "Behavior",
            "Auto-reveal and expand remembered folder on startup",
            "",
            "tree open",
            Show::OnOff,
            folders.auto_reveal_remembered_folder
        ),
        opt!(
            "folders.persist_folder_tree_state",
            Folders,
            "Behavior",
            "Persistent folder tree state (remember expanded nodes)",
            "",
            "expanded collapsed restore",
            Show::OnOff,
            folders.persist_folder_tree_state
        ),
        opt!(
            "folders.show_hidden_folders",
            Folders,
            "Behavior",
            "Show hidden folders (dot-folders and .hidden file entries)",
            "",
            "dotfiles invisible",
            Show::OnOff,
            folders.show_hidden_folders
        ),
        opt!(
            "folders.support_dot_hidden_files",
            Folders,
            "Behavior",
            "Support Linux '.hidden' files for folder visibility (Dolphin / Nautilus standard)",
            "",
            "invisible dolphin nautilus",
            Show::OnOff,
            folders.support_dot_hidden_files
        ),
        opt!(
            "folders.show_deleted_folders",
            Folders,
            "Behavior",
            "Show deleted/missing folders (grayed out)",
            "",
            "gone removed",
            Show::OnOff,
            folders.show_deleted_folders
        ),
        opt!(
            "folders.show_folder_metrics",
            Folders,
            "Folders Tree",
            "Show folder metrics (subfolders and file count suffix)",
            "",
            "numbers counts",
            Show::OnOff,
            folders.show_folder_metrics
        ),
    ]
}

fn appearance() -> Vec<Spec> {
    vec![
        opt!(
            "appearance.theme",
            Appearance,
            "Theme",
            "Colors",
            "Dark or light. System follows KDE's color scheme.",
            "dark mode light mode kde scheme",
            Show::Choices(THEMES),
            appearance.theme
        ),
        opt!(
            "appearance.default_thumbnail_size",
            Appearance,
            "Grid & Thumbnail Presentation",
            "Default Thumbnail Width",
            "",
            "size big small",
            Show::Unit("px"),
            appearance.default_thumbnail_size
        ),
        opt!(
            "appearance.thumbnail_aspect_ratio",
            Appearance,
            "Grid & Thumbnail Presentation",
            "Thumbnail Aspect Ratio",
            "",
            "shape square portrait widescreen",
            Show::Choices(ASPECTS),
            appearance.thumbnail_aspect_ratio
        ),
        opt!(
            "appearance.show_filenames",
            Appearance,
            "Grid & Thumbnail Presentation",
            "Display filenames below tiles",
            "",
            "names captions",
            Show::OnOff,
            appearance.show_filenames
        ),
        opt!(
            "appearance.enable_hover_previews",
            Appearance,
            "Grid & Thumbnail Presentation",
            "Enable hover video preview animation (YouTube-style)",
            "",
            "animate frames mouse",
            Show::OnOff,
            appearance.enable_hover_previews
        ),
        opt!(
            "appearance.show_ratings_overlay",
            Appearance,
            "Thumbnail Badges",
            "Show colored rating badge overlay",
            "",
            "stars",
            Show::OnOff,
            appearance.show_ratings_overlay
        ),
        opt!(
            "appearance.show_tags_overlay",
            Appearance,
            "Thumbnail Badges",
            "Show tag indicator overlay",
            "",
            "",
            Show::OnOff,
            appearance.show_tags_overlay
        ),
        opt!(
            "appearance.show_media_type_badges",
            Appearance,
            "Thumbnail Badges",
            "Show media type / status badge on thumbnails (Video / Image / Folder, Missing, Hidden)",
            "",
            "kind",
            Show::OnOff,
            appearance.show_media_type_badges
        ),
        opt!(
            "appearance.show_animated_badge",
            Appearance,
            "Thumbnail Badges",
            "Show ANIM badge on animated pictures (GIF, APNG, WebP, AVIF sequences)",
            "",
            "animation",
            Show::OnOff,
            appearance.show_animated_badge
        ),
        opt!(
            "appearance.show_duration_badge",
            Appearance,
            "Thumbnail Badges",
            "Show duration badge on thumbnails (video)",
            "",
            "length time",
            Show::OnOff,
            appearance.show_duration_badge
        ),
        opt!(
            "appearance.thumbnail_badge_overflow",
            Appearance,
            "Thumbnail Badges",
            "When thumbnail space is insufficient",
            "",
            "too small overflow",
            Show::Choices(OVERFLOW),
            appearance.thumbnail_badge_overflow
        ),
        opt!(
            "appearance.grid_item_padding_horizontal",
            Appearance,
            "Grid Items Layout",
            "Horizontal Item Padding (Left / Right)",
            "",
            "margin space",
            Show::Unit("px"),
            appearance.grid_item_padding_horizontal
        ),
        opt!(
            "appearance.grid_item_padding_vertical",
            Appearance,
            "Grid Items Layout",
            "Vertical Item Padding (Top / Bottom)",
            "",
            "margin space",
            Show::Unit("px"),
            appearance.grid_item_padding_vertical
        ),
        opt!(
            "appearance.grid_spacing",
            Appearance,
            "Grid Items Layout",
            "Spacing Between Items",
            "",
            "gap space",
            Show::Unit("px"),
            appearance.grid_spacing
        ),
        opt!(
            "appearance.grid_padding",
            Appearance,
            "Grid Items Layout",
            "Outer Grid Padding",
            "",
            "margin space",
            Show::Unit("px"),
            appearance.grid_padding
        ),
        opt!(
            "appearance.grid_item_border_width",
            Appearance,
            "Grid Items Layout",
            "Tile Border Width",
            "",
            "frame outline",
            Show::Unit("px"),
            appearance.grid_item_border_width
        ),
        opt!(
            "appearance.grid_item_corner_radius",
            Appearance,
            "Grid Items Layout",
            "Tile Corner Radius",
            "",
            "rounded corners",
            Show::Unit("px"),
            appearance.grid_item_corner_radius
        ),
        opt!(
            "appearance.enable_tooltips",
            Appearance,
            "Tooltips",
            "Enable hover tooltips across application",
            "",
            "",
            Show::OnOff,
            appearance.enable_tooltips
        ),
        opt!(
            "appearance.tooltip_delay_ms",
            Appearance,
            "Tooltips",
            "Tooltip Display Delay",
            "",
            "wait time",
            Show::Unit("ms"),
            appearance.tooltip_delay_ms
        ),
    ]
}

fn type_ahead() -> Vec<Spec> {
    vec![
        opt!(
            "appearance.type_ahead_enabled",
            Appearance,
            "Type-Ahead Find",
            "Enable type-ahead find",
            "Type the beginning of a file or folder name in the Browse view to jump to it.",
            "typing jump letters keyboard",
            Show::OnOff,
            appearance.type_ahead_enabled
        ),
        opt!(
            "appearance.type_ahead_timeout_ms",
            Appearance,
            "Type-Ahead Find",
            "Keep typing within (search timeout)",
            "",
            "typing time",
            Show::Unit("ms"),
            appearance.type_ahead_timeout_ms
        ),
        opt!(
            "appearance.type_ahead_new_search_gap_ms",
            Appearance,
            "Type-Ahead Find",
            "Start a new search after a pause of",
            "A typed letter that continues no name starts a new search after that pause.",
            "typing typo",
            Show::Custom(|d| match d.appearance.type_ahead_new_search_gap_ms {
                0 => "Off".to_owned(),
                ms => format!("{ms} ms"),
            }),
            appearance.type_ahead_new_search_gap_ms
        ),
        opt!(
            "appearance.type_ahead_include_folders",
            Appearance,
            "Type-Ahead Find",
            "Also find folders",
            "",
            "typing",
            Show::OnOff,
            appearance.type_ahead_include_folders
        ),
        opt!(
            "appearance.type_ahead_cycle_repeated_keys",
            Appearance,
            "Type-Ahead Find",
            "Repeating a letter cycles through the names that start with it",
            "",
            "typing",
            Show::OnOff,
            appearance.type_ahead_cycle_repeated_keys
        ),
        opt!(
            "appearance.type_ahead_center_target",
            Appearance,
            "Type-Ahead Find",
            "Center the found item in the view (otherwise scroll only as far as needed)",
            "",
            "typing scroll",
            Show::OnOff,
            appearance.type_ahead_center_target
        ),
        opt!(
            "appearance.type_ahead_show_no_match",
            Appearance,
            "Type-Ahead Find",
            "Show \"No match\" in the status bar when nothing starts with the typed text",
            "",
            "typing message",
            Show::OnOff,
            appearance.type_ahead_show_no_match
        ),
        opt!(
            "appearance.type_ahead_multiview_delay_ms",
            Appearance,
            "Type-Ahead Find",
            "Open Multiview follows the selection after",
            "Only for items selected by typing: a Multiview that follows the selection waits.",
            "typing fullscreen wait",
            Show::Custom(|d| match d.appearance.type_ahead_multiview_delay_ms {
                0 => "At once".to_owned(),
                ms => format!("{ms} ms"),
            }),
            appearance.type_ahead_multiview_delay_ms
        ),
    ]
}

fn others() -> Vec<Spec> {
    vec![
        opt!(
            "formats.auto_detect_extensionless_media",
            Formats,
            "Tools",
            "Auto-detect MIME type and append extension for extensionless files on refresh",
            "Renames only files whose content is a switched-on format.",
            "rename missing extension",
            Show::OnOff,
            formats.auto_detect_extensionless_media
        ),
        opt!(
            "tags.max_history_tags",
            TagsRatings,
            "Tag History",
            "Maximum History Tags to Display",
            "Tags are automatically added to the history whenever they are assigned.",
            "recent limit",
            Show::Unit("tags"),
            tags.max_history_tags
        ),
        opt!(
            "tags.compact_tree",
            TagsRatings,
            "Tag Tree Appearance",
            "Compact tag tree",
            "Dense rows that share one line, in a smaller font (Compact Mode).",
            "dense small",
            Show::OnOff,
            tags.compact_tree
        ),
        opt!(
            "api.auto_complete_external_stubs",
            Api,
            "CLI API & External Applications",
            "Auto-complete external media stubs on folder access",
            "Entering a directory with records created by external tools that still miss metadata or thumbnails completes them.",
            "pycutrv scripts metadata thumbnails",
            Show::OnOff,
            api.auto_complete_external_stubs
        ),
    ]
}
