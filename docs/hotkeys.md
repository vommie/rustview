# Configurable hotkeys

Every key of RustView that triggers an action comes from ONE keymap that the user edits in Settings > Hotkeys, modeled on
RustCut's keymap (`rustcut/crates/rustcut/src/ui/keymap/`, page `ui/settings/hotkeys.rs`). The Multiview keys still run as
`MultiviewCommand`s on the selected medium (`docs/multiview_focus.md`); the keymap only replaced the key -> command tables.
Maintainer decisions: 2026-10-24.

## Areas
An action belongs to one area; the same key may mean different things in areas that are never active together.

| Area | Where it applies |
|---|---|
| General | the main window in every view (Browse, tab view, tab grid) |
| Browse | the Browse view (Rename also in the tab grid, where it acts on the last used panel) |
| Tab-Grid | the tab grid: arrow keys move a mark, Enter / Del, Ctrl+W / F11 act on the marked item (since 0.4.8, questionnaire 2026-10-24) |
| Tab | a Multiview shown in a tab (acts on the selected medium) |
| Viewer Tab | a tab of a file opened from outside RustView: paging through its folder or the files opened together (Left/Page Up, Right/Page Down, Home, End; since 0.6.32, `docs/system_viewer.md`). Active only while the shown tab has such a list; comes after Video player and MPV ab_repeat.lua, so on a video the arrow keys still jump and Home/End set A and B while the script runs |
| Fullscreen | the Multiview fullscreen window (acts on the selected medium) |
| Video player | the selected video in a tab or the fullscreen (comes first while the Multiview holds a video) |
| MPV ab_repeat.lua | the selected video while its player runs the mpv script ab_repeat.lua (comes before Video player; since 0.5.4, `docs/mpv_ab_repeat.md`) |

Conflicts are checked between areas that can be active at the same time: General with Browse, Tab-Grid, Tab, Viewer Tab, Video player
and MPV ab_repeat.lua; Tab with Viewer Tab; Tab, Viewer Tab and Fullscreen each with Video player and MPV ab_repeat.lua; Video
player with MPV ab_repeat.lua. The one allowed overlap: a paging key (Fullscreen previous/next, the Viewer Tab keys) may also be
a Video player or MPV ab_repeat.lua key (the player's areas come first while a video is selected; the fullscreen pages only a
single image). Tab and Fullscreen are separate areas (user: they are not quite the
same, e.g. only the fullscreen of a Browse view pages or becomes a tab) with similar defaults.

## Rules (user decisions)
- MPV ab_repeat.lua (questionnaire 2026-10-25): the script's own keys are not taken over (Delete deletes the medium in RustView,
  Ctrl+S saves an image edit). Defaults: Set A = Home, Set B = End, Clear A and B = Ctrl+Delete; Save (the name bubble), the menu
  of saved repeats, Jump to A and next/previous saved repeat have no key. The keys act on the selected video only, and only
  while the script runs in its player (`MultiviewInstance::ab_repeat_active`); they send the script's commands
  (`PlayerCommand::Ab`, `instance_ab_repeat.rs`) and show the control bar for a moment.
- One row per action and area (Rename in Browse and Rename in Tab are two rows).
- Browse refuses plain printable keys (letters, digits, Space): they belong to type-ahead find.
- Rating keys need Ctrl everywhere (the plain digits of the tab view are gone).
- Paging only in a Multiview opened from Browse (fullscreen): Left / Up / Page Up back, Right / Down / Page Down forward;
  Space never pages; a tab never pages (keys and the toolbar's Prev/Next buttons removed, round 2).
- The buttons of the media bar and the primary bar are actions without a default key (round 2): `MultiviewCommand::Bar` runs a
  media bar button of the selected medium like a click (refused with "Not available for this medium" when it is not on offer),
  a primary bar key runs `perform_primary_action`.
- Plain Backspace is a second zoom reset in the Multiview (Ctrl+0 rates).
- Keys over a video (0.4.6, the "RustView controls the videos" milestone, keyboard part): mpv takes no keys
  (`input-vo-keyboard=no`); X11 then delivers a key pressed over a video to the RustView window under it, so every key over a
  video is the keymap's. The Video Player area comes first while the Multiview holds a video; its actions run `MpvPlayer`
  commands on the selected video (`MultiviewCommand::Player`: pause, mute, jumps of Settings > Multiview > Jump Keys, 5 % volume
  steps, frame steps, speed x1.1); a picture as target shows "Select a video". (0.4.4 had bound the keymap's chords inside mpv as
  `script-message rustview-key`; that path is gone.) The mouse over a video is RustView's since 0.4.7 (see "Mouse over videos" and `docs/video_controls.md`).
- Fixed keys (cannot be changed, shown greyed with a lock and a tooltip that says why): Esc (cancels, closes, clears the
  selection; it also cancels the recording of a key), the cursor keys of Browse (arrows, Page Up/Down, Home/End, Shift
  extends), type-ahead letters. Dialog keys (Enter, Esc) are not listed.
- Text fields: while one has the keyboard only actions marked "while typing" act (close tab, focus the filter, tab
  switching, settings, F1). A field asks the window's keymap for every key it does not use itself (`ui/typing_keys.slint`,
  global `TypingKeys`, called by `SearchField`, connected in `ui::hotkeys::main_window::install`): the window's own key
  handler sits next to the fields, not around them, so it never sees their keys (fixed in 0.4.11).

## Settings page "Hotkeys" (before "API")
- Sections per area, collapsible (collapsed sections, the filter text and "Only changed" persist).
- A filter (action, area or key) and an "Only changed" switch; no other change marker (the active reset button shows it).
- A row: title, its keys as chips (x removes one), "add a key" (then press it; Esc cancels), "back to the default"
  (tooltip names the default; enabled only when changed). Fixed rows have a lock icon in place of the reset button.
- A key another action of an overlapping area has is not taken at once: a note in the row names that action, pressing the
  same key again moves it. Browse refuses plain printable keys with a note.
- "Reset every key" is held (hold to confirm, `ui/hold.slint`, 1 s by default, Settings > General).
- Only actions whose keys differ from the defaults are stored (`hotkeys` in `settings.json`, additive, no migration);
  unknown ids and unreadable keys are dropped with a log note, a key bound twice stays with the configured action.

## Shown keys
Context menus, tooltips, status messages and setting descriptions name the current first key of an action
(`Keymap::first_label`), never a hard-coded key. The Rate Selection submenu shows the rating keys.

## New actions (user decisions)
F5 refreshes the selected files in Browse (the menu promised it), F11 opens the selection in the fullscreen, Ctrl+Enter
opens it in a background tab, F11 / F show a tab in the fullscreen and leave it, Ctrl+Tab / Ctrl+Shift+Tab /
Ctrl+Page Down / Ctrl+Page Up switch tabs, Alt+1 / Alt+2 show Browse / the tab grid, Ctrl+Comma opens the settings, F1 opens
them on the Hotkeys page, Ctrl+T switches Browse between thumbnails and the table. Mouse buttons stay as they are.

Video filters (Video player area, questionnaire `2026-11-05-rustview-videofilter`, since 0.6.11): R rotates the selected video a
quarter turn clockwise and goes round (90, 180, 270, back to 0 degrees; R was free in every area active with the player).
Without a key by default: rotate left, mirror (on top of the rotation), gamma up by 10 (after 100 back to 0), deinterlace
on or off, all filters off. The filter menus name the keys.

## Video zoom
mpv's builtin `positioning` script (loaded: `load-scripts=yes`, `load-positioning` defaults to yes) already zooms toward
the cursor with Ctrl+wheel over a video. The zoom keys of the Multiview zoom the selected video through its player
(`MpvPlayer::zoom_video_by`: `add video-zoom log2(1 + step)` with the image zoom's step; `reset_video_zoom` sets `video-zoom`,
`video-pan-x/y`, `video-align-x/y` and `panscan` to 0); `load_file` resets it, so a new file in the same player starts
unzoomed. No slider or minimap for videos, and a video stays inside its tile.

## Code
- `ui/keymap/`: `chord.rs` (ported from RustCut; Backtab = Shift+Tab), `action.rs` (the `actions!` table: id, area, title, default keys,
  flags FIXED/TYPING/REPEAT/LABELS/BESIDE_PLAYER), `area.rs` (`Area::overlaps`), `mpv_keys.rs` (chord -> mpv key names, keypad variants),
  `mod.rs` (`Keymap`: from/to the stored table with repairs, lookup per area list, conflicts, labels).
- `ui/hotkeys/`: the keymap in use (`apply` at startup and when the settings change: mpv bindings, media bar labels), `resolve`
  (typing, repeat), `main_window.rs` (Browse/tab view/tab grid), `ui/multiview/session_keys.rs` (fullscreen), the router's `video_key`.
- `ui/settings_dialog/hotkeys_page/` (`page.rs` pure: sections, filter, recording, move on the second press, refusals, reset) and
  `ui/settings_page_hotkeys.slint` (global `HotkeysUi`).
- `ui/hold.slint` + `ui/hold_confirm.rs`: hold to confirm (`ToolbarButton.hold`, `CtxMenuItem::with_hold`, tooltip hold badge).

## Mouse over videos (questionnaire round 3, 2026-10-24)
- Order: RustView builds its own video control bar and takes the mouse over videos together with it (no phase without mouse
  seeking); video zoom, panning, minimap and zoom slider like pictures come right after.
- The bar (user spec): play/pause, the current time (live; a click toggles milliseconds), a flat progress bar without chapter
  marks (a click seeks exactly there), the remaining time like mpv (a click toggles milliseconds), a mute button on the right.
  Nothing else. It appears only while the pointer is over it, across the whole width (like mpv's OSC), flat and compact;
  the look is chosen in round 4 (built: `docs/video_controls.md`).
- Mouse wheel over a video: volume. Right click: play/pause. Videos get the minimap and the zoom slider like pictures, and a
  zoomed video may grow beyond its tile into the free room (the canvas draws its texture there, since 0.5.11).
