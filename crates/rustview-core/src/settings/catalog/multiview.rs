//! Options of the page Multiview: displays, the two action bars, the selected medium, sound, rating and background.

use super::{Show, Spec, opt};

const FALLBACK: &[(&str, &str)] = &[
    ("same", "Same display as Main UI"),
    ("different", "Different display from Main UI"),
];
const BRIGHTEN: &[(&str, &str)] = &[
    ("off", "Off"),
    ("weak", "Weak"),
    ("medium", "Medium"),
    ("strong", "Strong"),
];
const CORNERS: &[(&str, &str)] = &[("short", "Short"), ("medium", "Medium"), ("long", "Long")];
const FOLLOWS: &[(&str, &str)] = &[
    ("first", "The first video (leftmost)"),
    ("newest", "The newest video"),
    ("selected", "The selected video"),
    ("nobody", "Nobody (all muted)"),
];
const BACKGROUND: &[(&str, &str)] = &[
    ("theme", "Theme (automatic)"),
    ("viewer", "Same as viewer background"),
    ("custom", "Custom color"),
];

pub(super) fn specs() -> Vec<Spec> {
    let mut all = displays();
    all.extend(media_bar());
    all.extend(primary_bar());
    all.extend(others());
    all
}

fn displays() -> Vec<Spec> {
    vec![
        opt!(
            "fullscreen.enable_specific_monitor",
            Multiview,
            "Displays",
            "Always display fullscreen on specific monitor",
            "",
            "screen monitor display",
            Show::OnOff,
            fullscreen.enable_specific_monitor
        ),
        opt!(
            "fullscreen.specific_monitor",
            Multiview,
            "Displays",
            "Target Display",
            "",
            "screen monitor output",
            Show::Custom(|d| match d.fullscreen.specific_monitor.as_str() {
                "" => "None chosen".to_owned(),
                name => name.to_owned(),
            }),
            fullscreen.specific_monitor
        ),
        opt!(
            "fullscreen.enable_fallback_rule",
            Multiview,
            "Displays",
            "When no specific monitor is chosen or available",
            "",
            "screen monitor fallback",
            Show::OnOff,
            fullscreen.enable_fallback_rule
        ),
        opt!(
            "fullscreen.fallback_target",
            Multiview,
            "Displays",
            "Fallback Display",
            "",
            "screen monitor",
            Show::Choices(FALLBACK),
            fullscreen.fallback_target
        ),
    ]
}

fn media_bar() -> Vec<Spec> {
    vec![
        opt!(
            "fullscreen.media_bar.enabled",
            Multiview,
            "Media Action Bar",
            "Show the media action bar",
            "Show a small bar of buttons in the corner of a medium when the pointer comes close to it.",
            "buttons toolbar",
            Show::OnOff,
            fullscreen.media_bar.enabled
        ),
        opt!(
            "fullscreen.media_bar.reveal_distance_px",
            Multiview,
            "Media Action Bar",
            "Reveal distance",
            "0 = only on the bar",
            "pointer near",
            Show::Unit("px"),
            fullscreen.media_bar.reveal_distance_px
        ),
        opt!(
            "fullscreen.media_bar.show_mute",
            Multiview,
            "Media Action Bar",
            "Mute",
            "Mute or unmute a video. Shown on videos only.",
            "button sound",
            Show::OnOff,
            fullscreen.media_bar.show_mute
        ),
        opt!(
            "fullscreen.media_bar.show_sticky",
            Multiview,
            "Media Action Bar",
            "Sticky",
            "Keep a medium in view when the selection changes. Shown when the fullscreen follows the selection of the media view.",
            "button keep pin",
            Show::OnOff,
            fullscreen.media_bar.show_sticky
        ),
        opt!(
            "fullscreen.media_bar.show_duplicate",
            Multiview,
            "Media Action Bar",
            "Duplicate",
            "Show the medium a second time, as a tile of its own next to the original. Disabled while the view already shows the maximum number of media.",
            "button copy clone",
            Show::OnOff,
            fullscreen.media_bar.show_duplicate
        ),
        opt!(
            "fullscreen.media_bar.show_open_as_tab",
            Multiview,
            "Media Action Bar",
            "Open in a background tab",
            "Open the medium in a viewer tab of its own, without leaving the fullscreen.",
            "button",
            Show::OnOff,
            fullscreen.media_bar.show_open_as_tab
        ),
        opt!(
            "fullscreen.media_bar.show_open_with",
            Multiview,
            "Media Action Bar",
            "Open with...",
            "A drop-down with the applications that can open the medium, like Open With in the context menu of a medium.",
            "button application program",
            Show::OnOff,
            fullscreen.media_bar.show_open_with
        ),
        opt!(
            "fullscreen.media_bar.show_zoom",
            Multiview,
            "Media Action Bar",
            "Zoom",
            "A button with a zoom slider, for pictures and videos. Ctrl + mouse wheel over a medium zooms without the button.",
            "button magnify",
            Show::OnOff,
            fullscreen.media_bar.show_zoom
        ),
        opt!(
            "fullscreen.media_bar.show_crop",
            Multiview,
            "Media Action Bar",
            "Crop",
            "A button that opens the crop tool on images. Save, Undo and Redo appear by themselves while a picture has unsaved changes.",
            "button edit",
            Show::OnOff,
            fullscreen.media_bar.show_crop
        ),
        opt!(
            "fullscreen.media_bar.show_delete",
            Multiview,
            "Media Action Bar",
            "Delete",
            "Delete the medium (to the trash or permanently), after the usual confirmation. The delete key (Settings > Hotkeys) does the same for the selected medium.",
            "button trash",
            Show::OnOff,
            fullscreen.media_bar.show_delete
        ),
        opt!(
            "fullscreen.media_bar.show_remove",
            Multiview,
            "Media Action Bar",
            "Remove / Close",
            "Removes a medium from the view; on the last medium it closes the fullscreen (or the tab).",
            "button",
            Show::OnOff,
            fullscreen.media_bar.show_remove
        ),
    ]
}

fn primary_bar() -> Vec<Spec> {
    vec![
        opt!(
            "fullscreen.primary_bar.enabled",
            Multiview,
            "Primary Action Bar",
            "Show the primary action bar",
            "Show a small bar of view-wide buttons in the top-left corner when the pointer comes close to it.",
            "buttons toolbar",
            Show::OnOff,
            fullscreen.primary_bar.enabled
        ),
        opt!(
            "fullscreen.primary_bar.reveal_distance_px",
            Multiview,
            "Primary Action Bar",
            "Reveal distance",
            "How close the pointer must come before the bar appears. 0 = only directly on the bar.",
            "pointer near",
            Show::Unit("px"),
            fullscreen.primary_bar.reveal_distance_px
        ),
        opt!(
            "fullscreen.primary_bar.show_send_to_tab",
            Multiview,
            "Primary Action Bar",
            "Send this view to a background tab",
            "Turn the whole fullscreen into a tab and close the fullscreen. Only shown in a fullscreen that follows the media view.",
            "button",
            Show::OnOff,
            fullscreen.primary_bar.show_send_to_tab
        ),
        opt!(
            "fullscreen.primary_bar.show_close",
            Multiview,
            "Primary Action Bar",
            "Close fullscreen / tab",
            "Close the fullscreen, or the tab when the Multiview is shown in a tab. Esc always closes an unpinned fullscreen.",
            "button",
            Show::OnOff,
            fullscreen.primary_bar.show_close
        ),
        opt!(
            "fullscreen.primary_bar.show_mute_all",
            Multiview,
            "Primary Action Bar",
            "Mute / unmute all videos",
            "Mutes all videos, or unmutes them all when every video is muted. Shown when the Multiview has at least two videos.",
            "button sound",
            Show::OnOff,
            fullscreen.primary_bar.show_mute_all
        ),
        opt!(
            "fullscreen.primary_bar.show_play_pause_all",
            Multiview,
            "Primary Action Bar",
            "Play / pause all videos",
            "Pauses all videos, or starts them all when every video is paused. Shown while the Multiview has a video.",
            "button",
            Show::OnOff,
            fullscreen.primary_bar.show_play_pause_all
        ),
        opt!(
            "fullscreen.primary_bar.show_reset_layout",
            Multiview,
            "Primary Action Bar",
            "Reset the arrangement",
            "Sets all resizers back to the automatic arrangement. Shown with two or more media; disabled while nothing was resized.",
            "button layout",
            Show::OnOff,
            fullscreen.primary_bar.show_reset_layout
        ),
        opt!(
            "fullscreen.primary_bar.show_hide_cursor",
            Multiview,
            "Primary Action Bar",
            "Button: hide the idle mouse cursor",
            "A switch for the setting below, so you can change it without opening the settings.",
            "pointer",
            Show::OnOff,
            fullscreen.primary_bar.show_hide_cursor
        ),
        opt!(
            "fullscreen.primary_bar.show_pin",
            Multiview,
            "Primary Action Bar",
            "Pin the fullscreen",
            "While pinned, the fullscreen cannot be closed by Esc, double click or its buttons.",
            "button keep",
            Show::OnOff,
            fullscreen.primary_bar.show_pin
        ),
        opt!(
            "fullscreen.primary_bar.hide_idle_cursor",
            Multiview,
            "Primary Action Bar: Mouse cursor",
            "Hide the mouse cursor when it rests",
            "Hides the cursor over the Multiview (fullscreen and tab) after it has not moved for the time below. It shows again when it moves and is never hidden over other windows. The marks of the selected medium can go with it (below). The button of the primary bar changes this setting too.",
            "pointer idle",
            Show::OnOff,
            fullscreen.primary_bar.hide_idle_cursor
        ),
        opt!(
            "fullscreen.primary_bar.idle_cursor_ms",
            Multiview,
            "Primary Action Bar: Mouse cursor",
            "Hide after",
            "How long the mouse cursor has to rest before it is hidden.",
            "pointer idle time",
            Show::Custom(|d| format!("{} s", d.fullscreen.primary_bar.idle_cursor_ms / 1000)),
            fullscreen.primary_bar.idle_cursor_ms
        ),
        opt!(
            "fullscreen.primary_bar.hide_selection_with_cursor",
            Multiview,
            "Primary Action Bar: Mouse cursor",
            "Hide the selection marks too",
            "While the resting mouse cursor is hidden, the marks of the selected medium are hidden as well. They show again with the cursor; the keys still act on the selected medium, and a key that does shows them for a moment.",
            "pointer corners",
            Show::OnOff,
            fullscreen.primary_bar.hide_selection_with_cursor
        ),
    ]
}

fn others() -> Vec<Spec> {
    vec![
        opt!(
            "fullscreen.selection.brighten",
            Multiview,
            "Selected Medium",
            "Brighten its area",
            "The empty area around the selected medium (above, below or beside it in its column) is lightened. Off: only the corner marks show the selection.",
            "focus highlight",
            Show::Choices(BRIGHTEN),
            fullscreen.selection.brighten
        ),
        opt!(
            "fullscreen.selection.corner_marks",
            Multiview,
            "Selected Medium",
            "Corner marks",
            "The length of the blue marks inside the corners of the selected medium (on a video too). They are always shown, so the selection never goes unnoticed.",
            "focus frame",
            Show::Choices(CORNERS),
            fullscreen.selection.corner_marks
        ),
        opt!(
            "fullscreen.sound.auto_control",
            Multiview,
            "Sound",
            "Automatic sound control",
            "Mute surplus videos automatically so that only one video plays sound at a time. When off, every video keeps its own sound state.",
            "audio mute volume",
            Show::OnOff,
            fullscreen.sound.auto_control
        ),
        opt!(
            "fullscreen.sound.follows",
            Multiview,
            "Sound",
            "The sound belongs to",
            "First video: the leftmost video plays, videos that join start muted. Newest video: a video that joins takes the sound. Selected video: the video you select takes the sound (the leftmost until you select one). Nobody: every video starts muted.",
            "audio mute",
            Show::Choices(FOLLOWS),
            fullscreen.sound.follows
        ),
        opt!(
            "fullscreen.sound.hand_over",
            Multiview,
            "Sound",
            "Pass the sound on when its video leaves",
            "When the video that plays sound is removed or deleted, the next video takes over instead of the view falling silent.",
            "audio",
            Show::OnOff,
            fullscreen.sound.hand_over
        ),
        opt!(
            "fullscreen.rating.show_feedback",
            Multiview,
            "Rating",
            "Show the rating animation",
            "The rating is always saved.",
            "stars feedback",
            Show::OnOff,
            fullscreen.rating.show_feedback
        ),
        opt!(
            "fullscreen.background.source",
            Multiview,
            "Background",
            "Fullscreen background",
            "Theme: the background color of the app theme. Same as viewer: the background chosen under Viewer. Custom color: pick any color.",
            "color black",
            Show::Choices(BACKGROUND),
            fullscreen.background.source
        ),
        opt!(
            "fullscreen.background.color",
            Multiview,
            "Background",
            "Custom color",
            "",
            "background",
            Show::Plain,
            fullscreen.background.color
        ),
    ]
}
