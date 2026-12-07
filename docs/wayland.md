# RustView on native Wayland

A Wayland session runs RustView as a native Wayland client (`system/window_system/`); `RUSTVIEW_WINDOW_SYSTEM=x11` runs it
through XWayland, where the X11 code (`viewer/x11/`) does what it always did. This file lists every feature that works
differently on X11, how native Wayland does it since 0.6.22 and what is left. The history of the earlier gaps (W1-W7) is in
`video_in_slint/WAYLAND.md`.

## The main window's place, size and state at startup

Wayland lets no client read or set where its window is. KWin can, so RustView asks it (`system/kwin/`, the family's recipe,
first made in RustSearch):

- At start a small KWin script (`system/kwin/place.js`) is loaded over D-Bus (`org.kde.KWin /Scripting`). It reports every
  place of the normal main window to RustView's own D-Bus name (`io.github.vommie.rustview.place_p<pid>`, interface
  `io.github.vommie.rustview.Place`), however the window got there: a drag (`interactiveMoveResizeFinished`), the keyboard, a
  tile, "Move to screen" (`frameGeometryChanged`, skipped while maximized, fullscreen, minimized or in a drag). A place that was
  really the first step of a maximize or fullscreen is taken back. A maximized window sent to another screen takes its normal
  place along (moved into that screen's area), so it opens maximized there next time and a restore puts it there.
- At quit (window close and SIGTERM/SIGINT/SIGHUP take the same path) the place is saved in `WindowState::wayland_x/_y`
  (frame coordinates, kept apart from the X11 `x`/`y`), and a window rule "Apply initially" (`positionrule=3`) is written to
  KWin's `kwinrulesrc` (`system/kwin/rules.rs`): group `rustview-main`, exact title "RustView", the complete window class
  `<executable> io.github.vommie.rustview`. Then KWin is asked to read its rules again and the script is unloaded.
- Next start KWin opens the window at that place before its first frame: no jump.
- Size and the maximized state come from winit as before. A maximized window is created with its normal size on Wayland
  (the compositor's first configure brings the maximized size), so restoring it gives the saved normal size back, and the
  script moves the first restore to the saved place (a window that opened maximized has no place of its own yet).
- A place that is on no screen any more (a monitor was unplugged): KWin opens the window on a visible screen; the saved place
  stays, so the window is back on that monitor when it is there again. A move afterwards saves the new place. A place partly
  outside the screens (the window dragged half out at the left) is not kept either: KWin opens the window fully visible, as the
  X11 start does with its own on-screen check.
- `kwinrulesrc` is KWin's file, so RustView reads KWin's config folder from KWin's environment (`kwin_wayland` itself is not
  dumpable, the parent `kwin_wayland_wrapper` has the same environment) even when RustView runs with other XDG folders. Only
  the group `rustview-main` is touched; the file is backed up once (`kwinrulesrc.rustview-backup`) and written atomically.
- X11/XWayland: nothing of this runs, and the rule never matches the X11 window (its class has an empty instance, the rule
  matches the complete class), so X11 places its window itself as before.
- Without KWin (another compositor): no script, no rule; the compositor places the window, size and maximized state are
  restored.

## The Multiview fullscreen on the chosen monitor (0.6.24)

Settings > Multiview > Displays picks the monitor: a specific one, or the main window's or the other one. On X11 RustView places the
fullscreen itself (`_NET_WM_FULLSCREEN_MONITORS`). Native Wayland lets no client place a window, and asking a shown window for the
fullscreen moves and resizes it in view. Up to 0.6.23 the window was shown first: KWin mapped it where new windows go (the output of the
last pointer motion or activation) at its normal size, then it jumped to the output and grew (measured in the two-output test: shown at
1185,410, moved after 21 ms, fullscreen after 24 ms). And because a Wayland window cannot tell its position (Slint reports 0,0), the main
window always counted as being on the left monitor, so "other monitor" always meant the right one.

Since 0.6.24:

- The window is made anew for every open (`ui/multiview/session_window.rs`), with winit's `Fullscreen::Borderless(output)` in its window
  attributes (`select_backend` installs `fullscreen_mode::window_attributes_hook`). winit sends `xdg_toplevel.set_fullscreen(output)`
  before the first commit, and KWin 6 configures the window fullscreen on that output before it draws anything: no first frame anywhere
  else, no small first frame. Slint makes a new winit window at every `show()` on Wayland with default attributes, which is why the
  component itself is made anew; its video host entry is removed first, and a replaced window's rendering notifier no longer reaches the
  host, so it cannot tear down its successor's render context.
- The output is found by its connector name (winit's output name is the compositor's, the same as `kscreen-doctor`'s), else by position.
- The main window's monitor is the output KWin shows it on: the KWin script reports it (`Output`, on `outputChanged`), `kwin::main_output`;
  without KWin the output winit saw the window's surface enter.
- The check 200 ms later logs "Fullscreen on the chosen output" or warns "The compositor shows the fullscreen on another output"; it asks
  again only when the window is not fullscreen.
- X11/XWayland: unchanged (one reused window, `_NET_WM_FULLSCREEN_MONITORS`).

Tested on 2026-12-07 in a nested `kwin_wayland` (6.8.2, `--output-count 2`: first windowed with two 790x820 outputs and real uinput
input, then `--virtual` with two 1280x800 outputs driven through the Slint MCP build, so nothing reached the desktop) with a KWin script
that logs every geometry, output and fullscreen change of RustView's windows with a millisecond clock. Every open showed the window's
first appearance already fullscreen on the target output and no change afterwards:

| Setting | Main window | Opens | Result |
|---|---|---|---|
| Different display from Main UI | left output | 12 | all on the right output |
| Different display from Main UI | dragged / moved to the right output | 13 | all on the left output (8 of them with the pointer on the right output, where KWin puts new windows) |
| Different display from Main UI | maximized on the right output | 3 | all on the left output |
| Specific monitor = left output | right output | 10 | all on the left output |
| Specific monitor = left output | left output | 7 | all on the left output |
| Specific monitor = an output that is not connected | left output | 3 | the fallback rule: the right output (warning in the log) |

- The panel: a `plasmashell` on a copy of the desktop's panel config in the nested session put its panel at the bottom of the left output.
  The fullscreen sits in KWin's active layer (above the panel's dock layer) and covers it, both with the main window on the other output
  (also while the main window is the active one: `mm-mv-other-output.png`) and on the same output (`mm-mv-same-output.png`; without the
  Multiview: `mm-panel-base.png`).
- The XWayland run (`RUSTVIEW_WINDOW_SYSTEM=x11`) took the X11 path as before.
- In the nested KWin videos stay black in the fullscreen with 0.6.23 as well (a limit of the nested compositor), so videos were checked on
  the VM's own session: they play in the new window on every open, and a tab's Multiview moves to the fullscreen and back with its running
  video.

The main window's place on two outputs (same bed, quit with SIGTERM, restart, KWin's first "added" of the window):

| Before quit | After the restart |
|---|---|
| normal at 1400,100 1000x650 on the right output | the same, from the first frame |
| maximized on the right output | maximized on the right output; a restore gives 1400,100 1000x650 |
| maximized, sent to the left output ("Move to screen") | maximized on the left output; a restore gives 120,100 1000x650 (the place moved along) |
| normal, sent to the left output | normal at 120,100 on the left output |
| quick-tiled to the right half of the left output | normal at the tile's place (640,0); KWin has no "open tiled", and the tile was narrower than RustView's minimum width of 900, so the window is 900 wide |

In the session, maximized, sent to the right output and restored: back at 1400,100 on the right output.

## Feature table

Tested on 2026-12-06 on Plasma 6.8 Wayland with one 1600x900 output; input came from a virtual uinput pointer and keyboard and a
virtual relative mouse for the pointer lock. The file names are the screenshots of that run (kept with the maintainer's test
environment, not in the repository).

| Feature | X11 / XWayland | Native Wayland before 0.6.22 | Native Wayland since 0.6.22 | How it was tested | Left over |
|---|---|---|---|---|---|
| Window place at start | saved `x`/`y`, set by RustView | KWin's own placement (centered or "smart") | KWin rule from the last place, no jump | moved the window to 125,136, quit with SIGTERM, restart: at 125,136 from the first sample (`t2-restart.png`); since 0.6.24 a move by keyboard, tile or "Move to screen" is kept too | needs KWin |
| Maximized at start | `_NET_WM_STATE` before mapping | maximized; restoring kept the maximized size | maximized from the first frame; restore = saved size at saved place | quit maximized, restart maximized, restore = 950x832 at 125,136 (`t3-maxstart.png`, `t3-restored.png`) | |
| Missing monitor | position check against the X screen | - | KWin places it on a visible screen, the saved place stays | place 2500,1500 in rule and settings: opened at 325,6 (`t4-offscreen.png`); a window left half outside (-75,236) opened fully visible; two outputs in a nested KWin (0.6.24): every place and the maximized state come back on the output they were on (see above) | |
| Dragging files to other programs (W1) | XDND source + ghost window | not possible | Wayland drag source (`wl_data_device.start_drag`, `text/uri-list`) with the ghost card as drag icon; starts when the drag leaves the window | dragged a picture onto Dolphin: Dolphin's Copy/Link/Move menu, Copy Here gave an identical file (`dnd-mid.png`, `dnd-after.png`) | Copy only (no Move from RustView's side) |
| Dropping files from other programs into RustView | not supported | not supported | not supported (Slint/winit map no file drops on any window system) | dragged from Dolphin onto RustView: refused, nothing copied (`dnd-in-mid.png`) | a feature of its own, on X11 too |
| Dialogs tied to their window (W2) | `WM_TRANSIENT_FOR` + modal, KWin centers, dims, raises | ordinary windows; a click on the locked parent closed them | the KWin script centers a dialog on the window it came from and brings the modal dialog to the front when the parent is activated | Settings and Rename open centered on the main window; a click on the locked main window keeps Settings open and in front (`w2-open.png`, `w2-clicked.png`, `w8-rename.png`) | KWin's "Dialog Parent" effect needs an X11 parent: since 0.6.23 the locked window draws the whole dim itself (`Theme.modal-scrim-alone`, measured: 28.5 % of the unlocked brightness on both); needs KWin |
| Minimap pointer lock (W3) | XFixes hide + `XWarpPointer` | the rectangle followed the pointer | `CursorGrabMode::Locked` + relative motion (`zwp_pointer_constraints`, `zwp_relative_pointer`) through a winit application handler | relative test mouse: 40 motions arrive, the view moves with the mouse, the pointer is released on button up (`w3r-strip.png`) | an absolute pointer (tablet, the test pointer) sends no relative motion: the lock holds, the picture does not move until the release |
| Multiview fullscreen on a monitor (W4) | `_NET_WM_FULLSCREEN_MONITORS` | shown as a normal window where KWin puts new windows, then made fullscreen on the output: a visible jump; "other monitor than the main window" always took the left monitor as the main window's | since 0.6.24 fullscreen on the chosen output from the first frame, the main window's monitor from KWin (see above) | two outputs in a nested KWin: 48 of 48 opens fullscreen on the chosen output at the first map, every setting, both directions; the panel is covered (`mm-mv-other-output.png`, `mm-mv-same-output.png`); on the VM's own session videos play in the new window and a tab's Multiview goes to the fullscreen and back | without KWin the main window's monitor comes from winit (the output its surface entered first) |
| Window position of "Reset window" (W5) | set by RustView | KWin decides | unchanged | - | no client placement on Wayland |
| Picture to the clipboard (W6) | `xclip` | `wl-copy` | unchanged | Copy > Image Content: `wl-paste -l` = `image/png`, 3840x2160 | needs `wl-clipboard` |
| Settings > Debug X server facts (W7) | shown | not shown | unchanged | - | no X server |
| Clipboard text, tooltips, menus, popups, videos | - | inside the window | unchanged | context menu, submenu, tooltips over the window (`w6-menu.png`) | |

## X11 regression run (`RUSTVIEW_WINDOW_SYSTEM=x11`)

- Started through XWayland with `x`/`y` = 200,120 while the rule held 175,144: opened at 200,120 (`x11-start.png`). A first version
  of the rule matched the class alone and moved the X11 window too; the rule matches the complete class since.
- No KWin helper started, `kwinrulesrc` unchanged (same MD5 before and after), quit saved `x`/`y` and left `wayland_x/_y` alone.
- Dragging a picture onto Dolphin running as an X11 program (`QT_QPA_PLATFORM=xcb`): XDND drop taken, Dolphin's Copy/Link/Move
  menu (`x11-dnd-after.png`). Onto a native Wayland Dolphin the XDND drop finds no X11 window (as before 0.6.22: XWayland's
  RustView reaches X11 programs only; native Wayland RustView reaches both).
- The minimap lock under XWayland is the unchanged X11 code (`XWarpPointer`); it was not run in this pass.

## User decisions (questionnaire 2026-12-06, "wayland-decisions")

- Dropping files from other programs onto RustView: not wanted; it stays as it is (no drop target on any window system).
- Dragging files out of RustView offers Copy only (no Move), as now.
- While a dialog or the Settings window is open, RustView dims the locked window itself on native Wayland (KWin's
  "Dialog Parent" effect needs an X11 parent): since 0.6.23.
- A window closed partly off-screen opens fully visible next time, as now.
