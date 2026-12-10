//! Options of the page Viewer, and the video player cards of the page Multiview (Player, Image Zoom, Jump Keys,
//! mpv script `ab_repeat.lua`).

use super::{Show, Spec, opt};

const CLOSE_BUTTONS: &[(&str, &str)] = &[
    ("every_tab", "On every tab"),
    ("active_and_hovered", "On the shown tab and under the pointer"),
    ("none", "None"),
];
const BACKGROUNDS: &[(&str, &str)] = &[
    ("Dark", "Dark Theme (#11111b)"),
    ("Deep Black", "Deep Black (#000000)"),
    ("Transparent Checkerboard", "Transparent Checkerboard"),
];
const SYSTEM_TAB_MODES: &[(&str, &str)] = &[
    ("new_tab", "A new tab each time"),
    ("replace_last", "The last viewer tab"),
];
const COLD_START_VIEWS: &[(&str, &str)] = &[("window", "The main window"), ("fullscreen", "The fullscreen")];
const BAR_STYLES: &[(&str, &str)] = &[("bar", "Translucent bar"), ("pill", "Floating pill")];
const REVEAL: &[(&str, &str)] = &[
    ("bottom", "Pointer near the bottom"),
    ("anywhere", "Any movement over the video"),
];
const SEEK: &[(&str, &str)] = &[
    ("exact", "Exact"),
    ("osc", "Like mpv's controller"),
    ("keyframes", "Keyframes (fastest)"),
    ("mpv", "As mpv is configured"),
];
const NORMALIZE: &[(&str, &str)] = &[
    ("off", "Off"),
    ("loudness", "Loudness"),
    ("dynamic", "Dynamic"),
    ("speech", "Speech"),
    ("compressor", "Compressor"),
];
const RESAMPLE: &[(&str, &str)] = &[
    ("lanczos3", "Lanczos (best quality)"),
    ("catmull_rom", "Catmull-Rom (cubic)"),
    ("bilinear", "Bilinear (fast)"),
    ("nearest", "Nearest neighbor (pixels)"),
];
const MINIMAP: &[(&str, &str)] = &[("bottom_left", "Bottom left"), ("bottom_right", "Bottom right")];
const AB_COLORS: &[(&str, &str)] = &[("each", "Each its own color"), ("grey", "All grey")];

pub(super) fn specs() -> Vec<Spec> {
    let mut all = viewer();
    all.extend(player());
    all.extend(zoom());
    all.extend(ab_repeat());
    all
}

fn viewer() -> Vec<Spec> {
    vec![
        opt!(
            "viewer.images.open_in_tab",
            Viewer,
            "Images",
            "Open images in internal viewer tabs",
            "Configure how images are opened upon double-clicking media tiles in the browser.",
            "pictures double click",
            Show::OnOff,
            viewer.images.open_in_tab
        ),
        opt!(
            "viewer.images.allow_multiple_tabs",
            Viewer,
            "Images",
            "Allow multiple tabs for the same image",
            "",
            "pictures duplicate",
            Show::OnOff,
            viewer.images.allow_multiple_tabs
        ),
        opt!(
            "viewer.videos.open_in_tab",
            Viewer,
            "Videos",
            "Open videos in internal viewer tabs",
            "Configure how videos are opened upon double-clicking media tiles in the browser.",
            "movies double click",
            Show::OnOff,
            viewer.videos.open_in_tab
        ),
        opt!(
            "viewer.videos.allow_multiple_tabs",
            Viewer,
            "Videos",
            "Allow multiple tabs for the same video",
            "",
            "movies duplicate",
            Show::OnOff,
            viewer.videos.allow_multiple_tabs
        ),
        opt!(
            "viewer.tabs.show_rating_badge",
            Viewer,
            "Tabs",
            "Show rating badge in tabs",
            "",
            "stars",
            Show::OnOff,
            viewer.tabs.show_rating_badge
        ),
        opt!(
            "viewer.tabs.close_buttons",
            Viewer,
            "Tabs",
            "Close buttons",
            "Without a button a tab still closes with a middle click, from its menu or with its key.",
            "x cross",
            Show::Choices(CLOSE_BUTTONS),
            viewer.tabs.close_buttons
        ),
        opt!(
            "viewer.system.tab_mode",
            Viewer,
            "Files Opened From the System",
            "Files opened from the system open in",
            "A double click in a file manager, Open With and the command line hand files to RustView.",
            "dolphin double click default application",
            Show::Choices(SYSTEM_TAB_MODES),
            viewer.system.tab_mode
        ),
        opt!(
            "viewer.system.focus_open_tab",
            Viewer,
            "Files Opened From the System",
            "Bring a tab that shows the file already to the front",
            "",
            "focus existing duplicate",
            Show::OnOff,
            viewer.system.focus_open_tab
        ),
        opt!(
            "viewer.system.confirm_file_count",
            Viewer,
            "Files Opened From the System",
            "Ask before opening this many files at once or more",
            "",
            "confirm limit many",
            Show::Unit("files"),
            viewer.system.confirm_file_count
        ),
        opt!(
            "viewer.system.cold_start_view",
            Viewer,
            "Files Opened From the System",
            "When RustView starts with a file, show",
            "",
            "cold start fullscreen window",
            Show::Choices(COLD_START_VIEWS),
            viewer.system.cold_start_view
        ),
        opt!(
            "viewer.system.toast",
            Viewer,
            "Files Opened From the System",
            "Say so when a file opens behind a dialog",
            "A short message at the bottom right of the main window with a Show button.",
            "toast message notification background",
            Show::OnOff,
            viewer.system.toast
        ),
        opt!(
            "viewer.system.preload",
            Viewer,
            "Files Opened From the System",
            "Preload the pictures around the shown one",
            "Paging shows them at once. Decoded after the shown picture, first in the paging direction.",
            "precache cache preload prefetch fast next previous memory",
            Show::OnOff,
            viewer.system.preload
        ),
        opt!(
            "viewer.system.preload_count",
            Viewer,
            "Files Opened From the System",
            "Pictures to preload on each side",
            "More pictures take more memory, at most a quarter of the RAM budget.",
            "precache cache preload prefetch count",
            Show::Unit("pictures"),
            viewer.system.preload_count
        ),
        opt!(
            "viewer.background_mode",
            Viewer,
            "Viewer Presentation",
            "Viewer Canvas Background",
            "",
            "black checkerboard color",
            Show::Choices(BACKGROUNDS),
            viewer.background_mode
        ),
    ]
}

fn player() -> Vec<Spec> {
    vec![
        opt!(
            "fullscreen.player.bar_style",
            Multiview,
            "Player",
            "Style",
            "Translucent bar: over the whole width of the video, the picture stays visible behind it. Floating pill: rounded, with a small margin to the edges of the video.",
            "control bar video look",
            Show::Choices(BAR_STYLES),
            fullscreen.player.bar_style
        ),
        opt!(
            "fullscreen.player.bar_opacity_percent",
            Multiview,
            "Player",
            "Opacity",
            "How opaque the background of the bar is. Without a compositing manager the bar is always opaque.",
            "control bar transparency",
            Show::Unit("%"),
            fullscreen.player.bar_opacity_percent
        ),
        opt!(
            "fullscreen.player.bar_height_px",
            Multiview,
            "Player",
            "Height",
            "The height of the bar. Its buttons, times and the progress bar grow and shrink with it.",
            "control bar size",
            Show::Unit("px"),
            fullscreen.player.bar_height_px
        ),
        opt!(
            "fullscreen.player.reveal",
            Multiview,
            "Player",
            "Show the bar",
            "Near the bottom: the bar appears while the pointer is in the lower part of the video and goes when it leaves. Any movement: every movement of the pointer over the video shows it, and it goes after a moment without movement.",
            "control bar reveal",
            Show::Choices(REVEAL),
            fullscreen.player.reveal
        ),
        opt!(
            "fullscreen.player.seek",
            Multiview,
            "Player",
            "Seeking",
            "How a click or a drag on the progress bar seeks. Exact: to the exact frame, also while dragging (slower on long or heavy videos). Like mpv's controller: a click exactly, a drag by keyframes. Keyframes: to the nearest keyframe, the fastest but up to a few seconds off. As mpv is configured: mpv's own setting (hr-seek in your mpv.conf).",
            "jump position",
            Show::Choices(SEEK),
            fullscreen.player.seek
        ),
        opt!(
            "fullscreen.player.normalize",
            Multiview,
            "Player",
            "Normalize volume",
            "The volume normalization every video starts with (as in RustCut). Loudness: every video equally loud. Dynamic: quiet parts louder. Speech: voices clear and even. Compressor: loud peaks quieter. The filter menu of a video can choose another one for that video in its view.",
            "audio loudness",
            Show::Choices(NORMALIZE),
            fullscreen.player.normalize
        ),
        opt!(
            "fullscreen.player.fade",
            Multiview,
            "Player",
            "Fade in and out",
            "The bar fades in and out briefly instead of appearing and vanishing at once (only with a compositing manager).",
            "control bar animation",
            Show::OnOff,
            fullscreen.player.fade
        ),
        opt!(
            "fullscreen.player.show_ms",
            Multiview,
            "Player",
            "Times with milliseconds",
            "How the times of a video start. A click on a time in the bar switches the milliseconds on or off for that video until the next one starts.",
            "time precision",
            Show::OnOff,
            fullscreen.player.show_ms
        ),
        opt!(
            "viewer.videos.jump_secs",
            Multiview,
            "Jump Keys",
            "Jump keys move by (seconds)",
            "One press of a jump key moves the selected video this many seconds forward or back.",
            "seek skip forward back",
            Show::Unit("s"),
            viewer.videos.jump_secs
        ),
        opt!(
            "viewer.videos.jump_long_secs",
            Multiview,
            "Jump Keys",
            "Long jump keys move by (seconds)",
            "One press of a long jump key moves the selected video this many seconds forward or back.",
            "seek skip forward back",
            Show::Unit("s"),
            viewer.videos.jump_long_secs
        ),
    ]
}

fn zoom() -> Vec<Spec> {
    vec![
        opt!(
            "fullscreen.zoom.step_percent",
            Multiview,
            "Image Zoom",
            "Zoom step size",
            "Ctrl + wheel notch",
            "magnify wheel",
            Show::Unit("%"),
            fullscreen.zoom.step_percent
        ),
        opt!(
            "fullscreen.zoom.max_percent",
            Multiview,
            "Image Zoom",
            "Maximum zoom in",
            "The slider and the wheel stop here. 100 % is the picture as it fits its place.",
            "magnify limit",
            Show::Unit("%"),
            fullscreen.zoom.max_percent
        ),
        opt!(
            "fullscreen.zoom.out_percent",
            Multiview,
            "Image Zoom",
            "Maximum zoom out",
            "How far the slider and the wheel can make the picture smaller than 100 %: 200 = down to a third, 1000 = down to a eleventh. At 0 the slider only zooms in.",
            "magnify limit smaller",
            Show::Unit("%"),
            fullscreen.zoom.out_percent
        ),
        opt!(
            "fullscreen.zoom.smooth",
            Multiview,
            "Image Zoom",
            "Smooth zoom",
            "Off (default): a zoom step happens at once.",
            "animation",
            Show::OnOff,
            fullscreen.zoom.smooth
        ),
        opt!(
            "fullscreen.zoom.resample",
            Multiview,
            "Image Zoom",
            "Resampling quality",
            "Used when a zoomed picture is made sharp, in both directions.",
            "filter scaling sharp",
            Show::Choices(RESAMPLE),
            fullscreen.zoom.resample
        ),
        opt!(
            "fullscreen.zoom.minimap_position",
            Multiview,
            "Image Zoom: Minimap",
            "Position",
            "The corner of the image where the minimap sits. It appears when the pointer comes near it and for a moment after every zoom change.",
            "minimap overview corner",
            Show::Choices(MINIMAP),
            fullscreen.zoom.minimap_position
        ),
        opt!(
            "fullscreen.zoom.minimap_always",
            Multiview,
            "Image Zoom: Minimap",
            "Always visible while zoomed in",
            "Keep the minimap on screen as long as the image is zoomed in, without having to point at it.",
            "minimap overview",
            Show::OnOff,
            fullscreen.zoom.minimap_always
        ),
        opt!(
            "fullscreen.zoom.minimap_secs",
            Multiview,
            "Image Zoom: Minimap",
            "Hide after",
            "How long the minimap stays after the zoom or the view changed, when the pointer is not on it.",
            "minimap overview time",
            Show::Unit("s"),
            fullscreen.zoom.minimap_secs
        ),
    ]
}

fn ab_repeat() -> Vec<Spec> {
    vec![
        opt!(
            "viewer.videos.ab_repeat.enabled",
            Multiview,
            "mpv script ab_repeat.lua",
            "Look for the script and support it",
            "RustView's players load your mpv configuration and scripts. When ab_repeat.lua runs in a player, the control bar of that video gets the A-B group (A, B, AB, Save, Load) and the playbar shows the saved repeats. The script does the work and saves the repeats in its own file (ab_repeat.json in mpv's configuration folder), so they are the same in mpv. The keys are on Settings > Hotkeys > MPV ab_repeat.lua.",
            "loop repeat a-b",
            Show::OnOff,
            viewer.videos.ab_repeat.enabled
        ),
        opt!(
            "viewer.videos.ab_repeat.colors",
            Multiview,
            "mpv script ab_repeat.lua",
            "Saved repeats in the playbar",
            "Each saved repeat is a thin colored line above the progress bar; overlapping ones show as stronger color. Each keeps its color while RustView runs. Yellow always marks the A-B that is set now.",
            "loop colors",
            Show::Choices(AB_COLORS),
            viewer.videos.ab_repeat.colors
        ),
        opt!(
            "viewer.videos.ab_repeat.click_loads",
            Multiview,
            "mpv script ab_repeat.lua",
            "A click on a saved repeat loads it",
            "",
            "loop",
            Show::OnOff,
            viewer.videos.ab_repeat.click_loads
        ),
        opt!(
            "viewer.videos.ab_repeat.hover_name",
            Multiview,
            "mpv script ab_repeat.lua",
            "The pointer over a saved repeat shows its name",
            "",
            "loop tooltip",
            Show::OnOff,
            viewer.videos.ab_repeat.hover_name
        ),
        opt!(
            "viewer.videos.ab_repeat.hover_times",
            Multiview,
            "mpv script ab_repeat.lua",
            "The pointer over a saved repeat shows its times",
            "",
            "loop tooltip",
            Show::OnOff,
            viewer.videos.ab_repeat.hover_times
        ),
        opt!(
            "viewer.videos.ab_repeat.drag_flags",
            Multiview,
            "mpv script ab_repeat.lua",
            "The A and B flags of the playbar can be dragged",
            "Drag a flag to move its point; the script sets it there when you let go.",
            "loop markers move",
            Show::OnOff,
            viewer.videos.ab_repeat.drag_flags
        ),
        opt!(
            "viewer.videos.ab_repeat.menu",
            Multiview,
            "mpv script ab_repeat.lua",
            "Menu of saved repeats",
            "Pages: the menu shows that many repeats per page and remembers the page of each video while RustView runs. Scroll list: one list, that many rows high.",
            "loop list pages scroll",
            Show::Custom(|d| {
                let r = &d.viewer.videos.ab_repeat;
                match r.menu.as_str() {
                    "scroll" => "Scroll list".to_owned(),
                    _ => format!("Pages of {}", r.page_size),
                }
            }),
            viewer.videos.ab_repeat.menu,
            viewer.videos.ab_repeat.page_size
        ),
    ]
}
