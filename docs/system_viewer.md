# RustView as the system image viewer (concept)

Status: **M1 implemented (0.6.30), M2 implemented (0.6.31), M3 implemented (0.6.32), M4 implemented (0.6.33), M5 implemented (0.6.34), M6 implemented (0.6.35).** Both rounds of the user's decisions (2026-12-09) are worked in; no
open questions remain. Each further milestone starts after the user's go-ahead.

**M1 as built** (`system/single_instance/`, `system/activation/`, `system/kwin/activate.rs`, `viewer/x11/active_window.rs`,
`ui/system_open/`, core `library/opened_path.rs` and `media/desktop_mime.rs`): checked on native Wayland and on X11 through
XWayland (forwarded starts in about 55 ms with the debug build, two cold starts at once give one window, the name is released
at quit). Differences to the design below: the bus name is derived from the **data** folder (the library is what two
processes must not share); zbus requests names with `AllowReplacement | ReplaceExisting` by default, so both flags are switched
off; on X11 under KWin `_NET_ACTIVE_WINDOW` of an XWayland client is refused while a Wayland window has the focus, so the KWin
script activates the window there as well; several files open as one tab each (the last one in front) until M3 brings the
paging tab; files of cases C-G are named in the status line until M2.

**M2 as built** (core `library/loose.rs`, `file_operations::rename_plain_file`; app `ui/system_open/`, `ui/media/loose_refresh.rs`,
`ui/file_dialogs/rename_loose.rs`, the loose branches of `viewer/manager/open.rs`, `ui/tabs/`, `ui/media/inspector.rs`,
`ui/image_edit/library_update.rs`, `ui/multiview/rating.rs`, `ui/tag_panel.slint`): instead of a `MediaKey` enum through every
signature, a loose medium is a `MediaId` of its own range (`FIRST_LOOSE_ID` 0x7000_0000 to 0x7fff_ffff: below 2^31, so it
crosses Slint's `int` unchanged and never turns negative like the folder rows; `LibraryDatabase::next_id` refuses to enter
it). Every read by id therefore finds no record for it and every write by id changes nothing; the sites that need its file
or facts ask `loose::get/path/record` first (opening a tab, the tab identities, `MediaOpenWith::paths_for`, the rename
dialog, the inspector, the refresh, Save As). A copy saved with Save As joins the library only below the root and in a
format the library takes, without taking over anything; otherwise it is a loose medium too. The rating keys show the
Multiview hint with the marker in the error color instead of a separate pulse (the two were drawn over each other). Case F
(missing or unreadable) stays a status-line message; case G comes with the Viewer switch of M5.

**M3 as built** (core `query/paging_list/` with `read.rs` and `taken.rs`, crates `alphanumeric-sort` for the natural name
order and `kamadak-exif` for the date taken; app `ui/viewer_paging/`, `viewer/manager/paging.rs`, the "Viewer Tab" keymap area,
`ui/image_tab_panel_toolbar.slint`): instead of a third `OriginKind`, a viewer tab is a tab of origin `Tab` with a paging list
kept beside it (`ui::viewer_paging`, keyed by tab id): every rule of a tab (isolated, no follow, the main window locked in its
fullscreen) stays as it is, and a page step replaces the tab's one tile through the same `plan_follow`/`apply_follow` path the
Browse fullscreen uses (a video's player is reused). The tab is named after the file it shows. Since 0.6.37 every list of a
folder comes from one `read_dir` of it (names only, formats that need a header check such as `.ts` left out, formats whose
Viewer switch is off left out, a link to a file of the same folder left out), joined with the library's records when the
folder belongs to the library (`paging_list::read::with_records`: a known file brings its medium and facts, a record whose
file is gone is not listed); until 0.6.36 a folder of the library listed only its records, so a folder not scanned yet
showed "1 / 1" and one scanned long ago counted deleted files. A file without a medium is classified when it is paged to,
like a file opened from the desktop (`opened_path::classify`: below the root it joins the library, elsewhere it becomes a
loose medium). Sizes and times are read only for those orders, EXIF dates only for "Date Taken". **Preloading** (0.6.38,
`viewer/precache/`): the viewer tab plans a window over its list (`window::positions`: the shown picture, then
`viewer.system.preload_count` pictures in the direction of the last step, then as many on the other side; videos are
skipped), the store keeps what the new window still holds and drops the rest (`store.rs`, a jump simply plans a new window),
and worker threads (cores minus two, one to four) decode the missing pictures in that order with the tile's own decoder at the
tile's own size (`MultiviewInstance::image_decode_size`), so a hit is the same picture the tile would decode. The workers wait
while a tile decodes its own picture (`visible_started`/`visible_done`), so preloading never delays the shown picture, the
first one included. A tile asks the cache first (`lookup` in `start_image`): ready = shown in the same frame, being decoded =
the tile waits for that decode, else it decodes and offers the result. Bounded by the count and by
`MemoryPlan::picture_cache_bytes` (25 % of the RAM budget, at least 64 MB, automatic at most 2 GB). The page worker compares
the file's identity with the one taken at decode time (`validate`), a refresh drops the file (`forget`), the last viewer tab
closing empties the cache. Measured with the debug build on a folder of 10,000 files: list read and
sorted in 8 ms, sorted by date modified in 14 ms, by date taken in 298 ms (warm cache), a page step from the key to the new
tile below 1.5 ms. Not yet: paging in the fullscreen of a viewer tab, moving on after deleting the shown file (the tab closes
as before), remembering the order across starts.

**M4 as built** (core `library/file_operations/adopt.rs`; app `ui/adopt/`, `MultiviewInstance::member_adopted`,
`ViewerTabManager::notify_media_adopted`): the tab toolbar of a tab whose panel medium is a file from outside shows Move to
Library, Copy to Library and Already in the Library?; a medium of the library shows Show in Browse. The tab's context menu has
the same entries. The folder picker is a menu of the root's tree (the same projection as Browse's "Copy to..."), the last
target first ("Last Used", stored in `viewer.library_target`). The check, the transfer (`robust_move_file` or a copy), the
record (`index_single_file`) and the thumbnail (`ExternalMediaCompleter::complete_candidates`, as the API's
`regenerate-thumbnail`) run on a worker; a file of that name in the target asks Keep Both (a free name), Replace (the record
keeps its id, rating and tags and is refreshed) or Cancel. Afterwards every tab that showed the loose medium shows the library
medium with the picture or player it has, is named after the file, and its paging list pages to it; rating and tags unlock;
Browse stays where it is (the tree's counts and a listed target folder update). Refused with a status line: an unknown format,
a format switched off for the library, a running scan, unsaved edits (also a hint in the view). Already in the Library? hashes
the file on a worker (only on the click) and looks it up in `media_by_hash`; a hit offers Show in Browse, which opens the
medium's folder and selects it. Not yet: New Folder inside the picker (create it in the tree first).

**M5 as built** (core `FormatsSettings::viewer_disabled_formats`, `desktop_mime::format_mime_types`,
`NotInLibrary::ViewerSwitchedOff`; app `system/mime_defaults/`, `ui/settings_dialog/formats_assoc.rs`): Settings > File
Formats has three switch columns per format, Library, Viewer and Assoc., with a head per column (short title, tooltip, all on
and all off buttons for the formats the search shows). The row still switches the library. Viewer off makes a file of the
format handed in from outside a tab with the error tile "Viewing this format from outside is switched off" (case G, checked
before the library is asked, inside the root as outside). Assoc. is read on a worker when the page is shown, in the spec's
order (`$XDG_CONFIG_HOME`, `$XDG_CONFIG_DIRS`, `$XDG_DATA_HOME/applications`, `$XDG_DATA_DIRS/applications`, each with the
desktop's `kde-mimeapps.list` first; the first default whose desktop entry is installed wins), and a click writes at once:
RustView first in `[Default Applications]` and `[Added Associations]` of `$XDG_CONFIG_HOME/mimeapps.list` (and of the user's
`kde-mimeapps.list` where that names a default, since it wins), off removes only RustView's entries; every other line stays,
the write is atomic, the file as it was before RustView's first change is kept as `*.list.rustview-backup`, then
`kbuildsycoca6` rebuilds KDE's cache. A format counts as associated when all its MIME types (the table's type and
shared-mime-info's names for it) have RustView as default. No crate fits (`xdg-utils` reads only and is GPL-3.0-or-later,
`handlr` is a program), so the spec's order is domain glue on `rust-ini`. Since 0.6.36 "installed" means usable, as the
desktop sees it (`system/mime_defaults/entry.rs`: the entry exists, is an application, is not `Hidden` and its `TryExec`
names a program), and RustView's own entry is checked the same way first: while the desktop cannot use it (not installed,
or hidden like 0.6.30 to 0.6.35 by `TryExec=rustview %F`) the column is off with a note saying why and a click writes
nothing. After every write the files are read again and the card of the formats says what took effect and what did not
(green when all did, a warning naming the formats another list keeps).

**M6 as built** (core `ViewerSystemSettings`, `library/file_place.rs`, `startup_clock::{expect_viewer_open, picture_shown}`;
app `ui/system_open/{tabs,outside_folder,reclassify}.rs`, `ui/system_toast/` + `ui/system_toast.slint`,
`ui/settings_dialog/system_open_card.rs`, `ui/image_edit/save_place.rs`, `HintKind::OpenedBehind`, `OpenKind::SystemFiles`):
Settings > Viewer > Files Opened From the System holds `viewer.system.{tab_mode, focus_open_tab, confirm_file_count,
cold_start_view, toast}`. Where a file opens is decided per request (`tabs::Place`): in front, behind a modal dialog or the
settings window (a tab opened in the background, `sync_ui`, and the toast at the bottom right of the main window above the
dim: name, Show = switch to the tab, close; hides after 4 s), or behind the fullscreen (the fullscreen is brought forward and
shows the hint "Opened in a tab of the main window"). A tab that already shows the file comes forward; "replace the last
viewer tab" pages the newest viewer tab of this kind to the file unless it has unsaved edits. More files than the limit ask
first (the existing open confirmation, its own text and limit). A folder outside the root empties Browse and shows "This
folder is outside your library" through the fallback view (`UiState::outside_folder`, cleared by the next folder
selection). `FilePlace` reads, at the open of a loose file and before a save, rename or delete (explicit actions), whether
its folder can be written (`access(2)`), whether it is in a Trash (the user's or `.Trash-UID`/`.Trash/UID` of a drive) and
whether it is in a temporary folder (`/tmp`, `/var/tmp`, `$TMPDIR`, the runtime and cache folders; `directories`): Delete in
the media bar is disabled with the reason, rename and delete refuse in the status line, Save goes to Save As with the
reason, a finished save into a temporary folder warns. A change of the root classifies the loose media of every tab again on
a worker; one that is below the new root becomes the library medium in place (`notify_media_adopted`, as Move to Library).
A cold start with files expects the `ViewerOpen` stage: the first frame rendered after the opened file's picture is decoded
(or its video's first frame is there). With `cold_start_view = fullscreen` the tab opens in the Multiview fullscreen.
Measured 2026-12-10 in the VM (debug build, test profile, a 320x200 PNG outside the root, 10 cold starts each, `rustview FILE`
from a shell): the picture is in the first frame on both window systems, `ViewerOpen` lies 0.1 ms after `FirstFrame`;
median `FirstFrame` 121 ms on X11 (XWayland, 117-127 ms) and 113 ms on native Wayland (110-128 ms). Edge cases checked in
the test environment: Trash and read-only files (`/usr/share/pixmaps`: Delete disabled with the reason, rename and delete
refused, Save goes to Save As whose folder check refuses the folder), a save below `/tmp` (warning), more files than the
limit (question), a folder outside the root (message), replace the last tab and focus a shown file, the toast behind the
settings window (X11 and native Wayland), the hint over the fullscreen, a cold start into the fullscreen, a root change
that takes in a shown loose file.

## Goal

A double click on a picture (optionally a video) in Dolphin or any other program opens it at once in a RustView tab,
wherever the file lives. RustView stays a root-based media manager: only media below the root folder are in the
library and can be rated and tagged. Files outside the root can be viewed, paged and edited, and can be moved or copied
into the library in one step. Folders can be opened in Browse through "Open With". RustView can register itself as the
default application per format or for all supported images or videos, on the File Formats page, which separates
three things per format: in the library, viewable from outside, and the system's file association.

Non-goals: no second library, no hidden records for outside files, no watching of folders, no KIO or GVfs code of our
own, no lock files, no first-run prompt to become the default viewer.

## What exists today (code facts)

| Area | Today | Consequence |
|---|---|---|
| Command line | `crates/rustview/src/app/cli.rs`: clap, only `--migrate-xnview`, `api ...`, `check`; no positional path | A `paths: Vec<OsString>` argument is new; `args_conflicts_with_subcommands` keeps `api`/`check` apart |
| Desktop file | `packaging/io.github.vommie.rustview.desktop`: `Exec=rustview`, no `MimeType=`, `SingleMainWindow=true`, `StartupNotify=true` | Plasma never offers RustView for a file today |
| Single instance | none (no lock, socket or own bus name; the KWin helper owns `io.github.vommie.rustview.place_p<pid>` only) | Every launch is a new process with its own LMDB environment and window |
| D-Bus | zbus 5 (blocking API) in core and app; `ui/external_changes/` listens on a thread and hops to the UI thread with `upgrade_in_event_loop` | A listener for "open these files" can follow the same pattern |
| Activation | no xdg-activation, no `XDG_ACTIVATION_TOKEN`/`DESKTOP_STARTUP_ID`; only `focus_window` in `ui/dialog_parent.rs` | winit 0.30.13 has `read_token_from_env`, `with_activation_token`, `request_activation_token` (`platform::startup_notify`); activating an *existing* window with a *foreign* token needs our own `xdg_activation_v1` object (the Wayland drag source already binds its own `wayland-client` objects on winit's display) or the KWin helper |
| Tabs | `ViewerTabManager::open_or_focus_media(media_id)` (`viewer/manager/open.rs:65`) loads the record from LMDB; `MediaTabSession` holds a non-optional `MediaRecord`; `TileSeed.media_id` is required | A tab without a record does not exist; this is the main refactor |
| Decoding | images by path (`image_decode::load_scaled`), videos by path (`tile::create_video`); the edit identity (`FileIdentity`, probe) by path | The pixels and playback do not need the library |
| Rating, tags | `apply_rating_to_ids` / `assign_tag` fail with `MediaNotFound` without a record; the Tag & Rate panel already has a grayed state with a reason line (`tab-needs-selection`) | A second reason ("not in the library") fits the existing mechanism |
| Paging | only a Browse-origin Multiview with one image pages (`instance_actions.rs:304`), over the Browse list (`ui/multiview/navigation.rs`); **a tab never pages** (user decision 2026-10-24) | Paging through the folder of an opened file is a new list source; the user allowed it as an exception for these tabs (2026-12-09) |
| Root | `general.root_folder`; a scope for the tree and scans, not an enforced limit; folders by path are indexed (`get_folder_by_path`), media by name inside a folder (O(folder)) | Classifying an opened path is cheap: canonicalize, prefix test, folder lookup, name lookup |
| Hidden folders | dot folders and `.hidden` entries get `is_hidden` (`library/folder_walker.rs`), are scanned and have records; `show_hidden_folders` only changes the display. There is no "excluded folder" feature | A file in a hidden folder below the root is a normal library medium |
| Records for new files | `cli_api::handlers::set_media` creates a record for any path; `index_edited_copy` + `FolderCreator::register_existing` index a saved copy, also outside the root | On-demand indexing of a single file in the root and "move into library" reuse these |
| Formats | `FORMAT_SPECS`: 50 formats (28 image, 22 video), each with one MIME type; Settings > File Formats has one switch per row (`ui/settings_format_row.slint`) | The `MimeType=` line can be generated from the table; the page gets a second switch column |
| Open With | `system/desktop.rs` lists apps with `gio mime`, launches with `freedesktop-desktop-entry`; never reads or writes `mimeapps.list` | Reading and writing defaults is new |
| Feedback | Multiview hint (`HintKind`, text centered over the view), media pulse (`FeedbackIcon`: rating, saved, sound; no error variant), status line; **no toast component**, no desktop notifications | A toast layer and an error pulse are new |
| Error tile | `ui/multiview_canvas.slint:214-240`: warning icon + text, set through `tile.error` (`instance_tiles.rs`, `instance_player_events.rs`) | Unsupported files can use the same tile |
| Tab toolbar | `ui/image_tab_panel_toolbar.slint`: file name, resolution, refresh button above a tab | The home of the viewer-tab buttons (user decision) |
| Precedent | RustCut: single instance over a Unix socket in `$XDG_RUNTIME_DIR`, `Exec=rustcut %F`, `MimeType=video/*;...` | Proven in a sibling; RustView uses D-Bus instead (user decision) |

## How other viewers do it

- **Gwenview**: View mode with a thumbnail bar of the file's folder; sort by name (natural), date, size; long-standing
  complaints that its order does not follow Dolphin's. Plasma's default for images.
- **Loupe** (GNOME): opening a file loads the other images of its folder, sorted alphabetically (the file manager's
  order for non-ASCII names); previous/next buttons and arrow keys; Delete moves to the trash.
- **XnView MP**: option "Allow only one instance": a second launch opens the file as a new tab in the running window
  (known bug reports: the window does not always come to the front).
- **nomacs / qView**: single-instance options; folder paging; minimal chrome.
- Common to all: the folder of the file is the paging list; nothing is written into a catalog just because a file
  was viewed; the viewer reads the folder once when the file is opened.

## Decisions (round 1, 2026-12-09)

| Topic | Decision |
|---|---|
| Running instance | The running RustView takes the file; a reliable, standard single-instance mechanism, no lock files ("maximum reliability, effort does not matter") |
| Hand-over | D-Bus, `org.freedesktop.Application`, strictly by the specs |
| Start from the menu while running | Bring the open window to the front |
| Which tab | Setting, default: a new tab each time (alternative: replace the last viewer tab) |
| File already open | Focus that tab; as a setting (default on) |
| Several files at once | One tab that pages over exactly the selected files; the view or each image can be moved into tabs of their own |
| Confirmation above | 5 files, as a setting |
| Dialog or settings window open | Open the tab in the background at once and show a toast (toast switchable in Settings) |
| Multiview fullscreen open | Open the tab in the background, short hint in the fullscreen |
| Allowed outside the root | Crop and save in place, Save As, rename (F2), trash (Del), Open With / Open in File Manager / Copy Path, Duplicate and tab merge |
| Marker | Icon only on the tab; the same icon with "Not in the library" in the Tag & Rate panel; ratings grayed and disabled; tooltips of disabled controls say why (context-sensitive) |
| Tag & Rate panel | Grayed with the reason only, no buttons |
| Ctrl+0..5 on a loose medium | Animated error icon overlay (like other feedback) plus the hint |
| Inspector | File facts read at open (size, pixels, dates, path) |
| In the root, not scanned | Index this one file at once, then open normally |
| Format switched off | Show it as a loose medium; the File Formats page separates "library" and "viewing" clearly |
| Into the library | Move to Library..., Copy to Library..., Save As into the root |
| Default target folder | The last target used |
| Browse after the transfer | Nothing moves; only the counts update |
| Paging | Yes, through the folder of the file (exception to "a tab never pages", only for these tabs) |
| Sort order | Natural name order by default; a select in the tab toolbar: name, date modified, date taken, size, type, ascending/descending |
| Paging list | Images and videos by default; a select in the tab toolbar changes it |
| Paging keys | Left/Right, Page Up/Down, wheel over the picture, Home/End; unsaved edits ask first |
| Network folders | Always read the folder list, however long it takes (in the background) |
| Cold start | Setting; default: the normal window with the file's tab in front, Browse loads behind it |
| Closing the last viewer tab | RustView stays open and shows Browse |
| Esc in a viewer tab | Nothing new |
| Where to set defaults | Settings > File Formats, three switch columns "Library", "Viewer", "Assoc." (short titles, the header tooltips explain them); Assoc. on turns Viewer on, Assoc. off leaves Viewer alone; "All on / All off" per section and column |
| What it can do | All images at once, all videos at once, per format; no "current application" column, no own "Restore previous" list |
| Switching it off | RustView removes only its own entries; Plasma decides which application opens the type |
| Videos in "Open With" | Yes |
| Folders | RustView is offered for folders in "Open With", never as their default; a folder opens in Browse; a folder outside the root shows only an embedded, centered message with icon and text (no dialog, no content) |
| Desktop entries | One entry "RustView" |
| First-run prompt | No |
| Unsupported file | A tab with the error tile "Not supported", like a corrupt file |
| Temporary folders | Hint when saving there |
| Hidden folders in the root | Normal library media (they are in the library; there is no exclude feature) |
| Ideas | Yes: "Already in the library?" check (button for these tabs), "Show in Browse". No: pending rating, thumbnail strip, Dolphin service menu, recent outside files, light start |
| Marker icon | Tabler `database-off` |
| Toast | Bottom right in the main window, with a "Show" button, gone after 4 s; only ever in the main window (never in dialogs, the settings window or the fullscreen) |
| Tab toolbar of viewer tabs | Icon buttons with tooltips, no labels; groups separated as in section 6a |
| Rating keys on a loose medium | The pulse with the `database-off` icon in the error color plus the hint "Not in the library" |

## Design

### 1. Entry points

- `rustview [PATH|URI]...`: positional paths; `file://` URIs are accepted and decoded (percent-encoding, non-UTF-8
  names via `OsString`). Other URI schemes and `-` are refused with a message.
- Desktop file: `Exec=rustview %F`. With `%F` KIO and GVfs hand us local paths: a mounted share (kio-fuse or the GVfs
  FUSE mount) gives a FUSE path, otherwise KIO downloads a temporary copy and offers to upload it after a change. We
  never speak `smb://` ourselves.
- `MimeType=` lists every image and video MIME type of `FORMAT_SPECS` that shared-mime-info knows, plus common aliases
  (`image/heif`, `image/x-icon`, `image/x-portable-pixmap`/`-graymap`/`-bitmap`, ...), and `inode/directory`. A policy
  test compares the line with the table. Types unknown to shared-mime-info (`image/x-qoi`, `video/h264`, ...) are left
  out. Listing a type only adds RustView to "Open With"; it never makes it the default.
- **Folders**: a directory argument opens Browse. Below the root it selects that folder in the tree. Outside the root
  Browse shows only an embedded, centered message with icon and text ("This folder is outside your library", with the
  root folder named below), no dialog and no content. RustView is never set as the default for
  `inode/directory` (that would replace Dolphin on every folder double click).
- One desktop entry, "RustView".

### 2. Single instance and hand-over

**D-Bus, `org.freedesktop.Application`** on the well-known name `io.github.vommie.rustview` (matches the desktop file
name, as the Desktop Entry spec wants), implemented with zbus. Ownership of a bus name is the single-instance
guarantee: the bus daemon grants a name to exactly one connection and releases it when the process dies (also after a
crash or SIGKILL), so there is no stale lock to clean up.

1. Right after the command line is parsed (before logging, Slint, LMDB), the process connects to the session bus and
   requests the name with `DO_NOT_QUEUE`.
2. **Name granted**: this is the primary instance; it serves the interface on `/io/github/vommie/rustview` and starts
   normally. Requesting the name *before* the window exists closes the race between two cold starts (two quick double
   clicks): the second request fails, that process forwards and exits without ever showing a window.
3. **Name taken**: the process calls `Open(uris, platform_data)` (with paths) or `Activate(platform_data)` (without),
   with `activation-token` (from `XDG_ACTIVATION_TOKEN`) and `desktop-startup-id` (from `DESKTOP_STARTUP_ID`), waits for
   the reply (timeout 5 s) and exits with 0; on a timeout or error it reports it on stderr and exits non-zero (never a
   second window on the same library). Target: < 50 ms, measured.
4. The primary instance's handler thread queues the request and hops to the UI thread (`upgrade_in_event_loop`); the
   D-Bus reply is sent once the request is accepted, so a caller never exits before its files are taken.
5. **No session bus** (a broken session, a bare TTY): RustView starts as today without single-instance guarantees
   and logs a warning.
6. **Per profile**: a profile with another data dir (the test profile, any other `XDG_DATA_HOME`) uses
   `io.github.vommie.rustview.p<hash of the data dir>`, so a test instance never takes files meant for the user's
   RustView, and the other way round.
7. **Shutdown**: the name is released first thing in `shutdown::run`; a caller that arrives then gets no owner and
   starts a fresh instance after the old one is gone.
8. `DBusActivatable=true` stays off for now (the bus would start RustView with the bus daemon's environment); the
   interface is the same, so it can be switched on later.

Every window behavior here is tested on native Wayland (the default) and on X11 through XWayland.

### 3. Focus and activation

- **Cold start**: read the token from the environment (`read_token_from_env`), pass it to the main window's attributes
  (`with_activation_token` in the existing `with_winit_window_attributes_hook`), unset it for child processes.
- **Running instance, Wayland**: activate the main window with the forwarded token through our own `xdg_activation_v1`
  binding on winit's display (same technique as `system/dnd/wayland_source.rs`). Fallback under KWin: the helper
  script activates the window. Without a valid token KWin marks the window as demanding attention instead.
- **Running instance, X11**: `_NET_ACTIVE_WINDOW` client message with the startup id's timestamp (x11rb, in
  `viewer/x11/`).
- A minimized main window is restored; a maximized one stays maximized; the window never moves.
- **A dialog or the settings window is open**: the tab opens in the background at once, the dialog stays in front, and
  a toast says what was opened: bottom right of the main window, "strand.jpg opened in a new tab" with a **Show**
  button, gone after 4 s (switchable in Settings > Viewer). The toast layer belongs to the main window only: Slint
  globals are per window, so it is an element of `MainWindow` and no other window gets one (checked on native Wayland
  and X11).
- **The Multiview fullscreen is open**: the tab opens behind it and the fullscreen shows a hint (`HintKind`).

### 4. Classifying an opened file

Each path is canonicalized (symlinks resolved; the tab shows the name the user opened) and compared with the
canonical root:

| Case | Condition | Opens as |
|---|---|---|
| **A** library medium | below the root, record exists, not deleted (hidden folders included) | a normal tab of that record; everything works |
| **B** new in the root | below the root, no record (never scanned), format enabled for the library | this one file is indexed at once (record from `inspect_physical_file`, folder registered if new, MD5 on a worker afterwards), then case A |
| **C** outside the root | not below the root, or no root set | a **loose medium** (below) |
| **D** switched-off format | the library switch of the format is off | loose medium; the reason says "This format is switched off for the library" |
| **E** not supported | extension and header unknown | a tab with the error tile "Not supported" and the file name, like a corrupt file |
| **G** viewer switched off | the format's "Viewer" switch is off | a tab with the error tile "Viewing this format from outside is switched off" (Settings > File Formats) |
| **F** missing/unreadable | gone between the click and the open, no permission | error tile with the reason |

### 5. Loose media (files outside the library)

- A **`MediaKey`** replaces the bare `MediaId` in tiles, tab sessions and the open path:
  `MediaKey::Library(MediaId)` or `MediaKey::Loose(LooseId)`. A `LooseMediaStore` (memory only) holds path, format,
  media type (from the header), size, mtime, pixel size once decoded, and the edit identity. Nothing of it is written
  to LMDB or the thumbnail packs; thumbnails of loose media live in the RAM cache only.
- The compiler then finds every place that needs a record (panels, rating, tags, rename, delete, refresh, library
  events, `close_guard`); each gets an explicit loose branch. Library events never reach loose tiles, except the
  "moved into library" event below.
- **Locked**: rating and tags (panel, hotkeys, context menu). The Tag & Rate panel is grayed with the icon and "Not in
  the library", no buttons; the stars are disabled.
- **Allowed**: view, zoom, video playback, crop and save in place (same safety checks; disabled on read-only places),
  Save As (into the root indexes the copy as today), rename and trash (plain file operations behind the existing
  dialogs), Open With, Open in File Manager, Copy Path, Duplicate, tab merge.
- **Marker**: one icon for "not in the library", Tabler `database-off`, shown alone on the tab and the tab grid
  item, with the text in the Tag & Rate panel, and named in the tooltip of every control that is disabled for this
  reason ("Rating needs the file in your library").
- **Rating keys** (Ctrl+0..5) on a loose medium: a new `FeedbackIcon` error variant (the marker icon in the error
  color) as the usual pulse, together with the hint "Not in the library".
- **Inspector**: file facts read at open (size, pixel size, dates, path).

### 6. Into the library

- **Move to Library...** / **Copy to Library...** live in the tab toolbar of these tabs (6a) and in the context menu.
  They open a folder picker that shows only the root's tree plus New Folder, preselected on the last target.
- The transfer uses `robust_move_file` / a copy, then `FolderCreator::register_existing` (if the folder is new to the
  library) and a new `index_single_file` built from `index_edited_copy`'s steps; conflicts use the existing
  overwrite/rename questions.
- Afterwards the tile switches from `Loose` to `Library` in place (like `adopt_saved_copy` after Save As): same
  picture, no new decode; rating and tags unlock; Browse stays where it is and only the tree's counts change.
- **"Already in the library?"** (idea accepted): a button for these tabs hashes the loose file (MD5, on a worker, only
  on the click) and looks it up in the library's hash index; a hit names the library file and offers "Show in Browse".
- **Show in Browse** (idea accepted) for files below the root: opens the file's folder in Browse and selects it.

### 6a. The tab toolbar of viewer tabs

The 26 px toolbar above the tab (`ImageTabPanelToolbar`) keeps the file name and resolution on the left. Viewer tabs
(origin `Folder`) add, all as icon buttons with tooltips and without labels, and the two selects from the component
library (`ToolbarSelectButton`):

| Group | Controls |
|---|---|
| Position | "12 / 48" (text) |
| List | Sort select (name, date modified, date taken, size, type; ascending/descending), content select (images, videos, both) |
| Tabs | Open each in its own tab (`arrows-split`; only when the list is a selection of several files) |
| Library | Move to Library... (`database-import`), Copy to Library... (`database-plus`) |
| Find | Already in the library? (`database-search`), Show in Browse (`folder-search`, only for files below the root) |
| (separator) | Refresh (as today) |

The icons are Tabler icons (the project allows no others, `tests/icon_policy.rs`); they are checked side by side in a
real screenshot at implementation and swapped for other Tabler icons if they read wrong at 16 px. Library tabs keep
today's toolbar.

### 7. Paging through the folder

- A third origin, `OriginKind::Folder` (a "viewer tab"), with its own list source: case A/B folders use the library's
  records (no drive access); case C folders are read **once, when the file is opened** (one `readdir`, names only,
  filtered by the extension table; `stat` only for sorting by date or size, on a worker). That read is tied to the
  user's explicit open, so it satisfies the core principle.
- **Sort order**: natural name order by default; the sort select of the tab toolbar (6a). Date taken comes from the
  file's metadata, read on a worker only when chosen.
- **List content**: images and videos by default; the content select of the tab toolbar.
- **Keys**: Left/Right, Page Up/Down, wheel over an image, Home/End, in a new keymap area "Viewer Tab"; on a video the
  arrow keys stay the player's seek keys and Page Up/Down page.
- **Unsaved edits**: paging goes through `close_guard`, so a cropped picture asks first.
- No folder watching (no inotify): a file deleted meanwhile is skipped with a hint; F5 reads the list again.
- **Network folders**: the list is always read completely, in the background, however long it takes; the opened file
  shows at once and paging starts as soon as the list is there.
- Large folders (10,000+ entries) are read on a worker.
- Position "12 / 48" in the tab toolbar.

### 8. Several files and repeated opens

- One `Open` call with several files (Dolphin: select, Enter): one tab that pages over exactly the selected files (the
  selection replaces the folder list). The existing **Open as Tab** of the media bar moves the shown medium into a tab
  of its own; **Open each in its own tab** (tab toolbar) splits the selection into one tab per file.
- More files than the limit (setting, default 5) ask before opening.
- A file that is already open in a tab focuses that tab (setting, default on).
- New tab or replace the last viewer tab: setting, default new tab.

### 9. Cold start and closing

- Setting for the cold start: the normal window with the file's tab in front (default), or the Multiview fullscreen.
  The opened file is decoded first; the folder tree and Browse list come after it. A `ViewerOpen` startup stage marks
  the first picture.
- Closing the last viewer tab leaves RustView open in Browse. Esc keeps its current meaning.

### 10. Settings

- **Settings > File Formats** gets three switch columns per row, with short titles and header tooltips that say
  exactly what they do:
  - **Library** (today's switch): the format is scanned into the library and shown in Browse.
  - **Viewer** (new, stored as `formats.viewer_disabled_formats`, default all on): RustView opens files of this format
    handed in from outside (double click, Open With, command line); off gives case G.
  - **Assoc.** (new, not stored by RustView: it shows and changes the system's file association): RustView is the
    default application for this format. Turning it on turns Viewer on; turning it off leaves Viewer as it is;
    turning Viewer off turns Assoc. off as well (a default application that refuses the file makes no sense).
  - Each section (Images, Videos) gets "All on / All off" per column. The header row is new on this page; the row
    component (`ui/settings_format_row.slint`) gets two more switches with their own click areas, so a click on the
    row keeps toggling only the library switch.
- **Writing**: `$XDG_CONFIG_HOME/mimeapps.list`; switching on puts `type=io.github.vommie.rustview.desktop;` into
  `[Default Applications]` and prepends RustView in `[Added Associations]`; switching off removes only RustView's own
  entries, so the system decides again (Plasma's Default Applications page, the distribution's `kde-mimeapps.list`).
  Every other line is kept (rust-ini, as for `kwinrulesrc`), the file is written atomically
  (`atomic-write-file`). After writing, KDE's cache is refreshed (`kbuildsycoca6` if present).
- **Reading**: the switch shows whether RustView is the effective default, following the mime-apps spec order
  (`~/.config/kde-mimeapps.list`, `~/.config/mimeapps.list`, `/etc/xdg/...`,
  `/usr/share/applications/kde-mimeapps.list`, ...); a crate that implements the spec is preferred (chosen at
  implementation). Read only when the page is opened. A change made in Plasma's System Settings shows on the next open.
- **Settings > Viewer**, new section "Files opened from the system": new tab or replace the last viewer tab; focus a
  tab that already shows the file; ask above N files (default 5); cold start view; toast for files opened in the
  background (on/off).
- Writing outside RustView's own folders happens only on a click on this page, never at install time or start.

### 11. Edge cases

- **Symlinks**: root test on canonical paths; a link into the root counts as inside; the tab title uses the link name.
- **Root changes** while loose tabs are open: their classification is redone (a loose medium now below the root
  becomes case B).
- **File renamed or deleted** outside RustView while open: the picture stays; Save asks (existing conflict identity);
  paging skips it.
- **Temporary files** (mail attachments, browser downloads, KIO copies of remote files): loose; saving below `/tmp`,
  `$XDG_RUNTIME_DIR` or the cache dir shows a hint in the save flow; KIO asks to upload a changed remote copy when
  RustView exits.
- **Archives** (Ark/`zip:/` through KIO): KIO extracts one temporary file; no neighbors.
- **Trash** (`trash:/`): Dolphin passes the real path in `~/.local/share/Trash/files`; loose, Delete disabled.
- **Read-only places** (DVD, mounted ISO, `/usr/share`): save in place, rename and delete disabled with the reason.
- **Removable drives** unmounted while a tab is open: error tile on the next decode; nothing else breaks.
- **Animated and multi-page** files: shown like in Browse; editing refused as today.
- **Two cold starts at once**: decided by the bus name (section 2).
- **Different user profile** (test profile): own bus name, no cross-talk.
- **Running `rustview api`** while the app runs: unchanged (headless, own LMDB handle, no bus name).
- **Unicode and spaces** in names: paths stay `OsString` end to end; logs go through `LogObscurer`.

### 12. Logging and privacy

New messages are prefixed `[SystemViewer]`, `[SingleInstance]`, `[DefaultApps]`; every path through `LogObscurer`;
MIME types and desktop ids are not user data.

## Milestones

| # | Content | Done when |
|---|---|---|
| M1 | CLI paths, D-Bus single instance (`org.freedesktop.Application`, name before the window), forwarding, activation (cold start token, Wayland `xdg_activation_v1`, X11 `_NET_ACTIVE_WINDOW`), `Exec=rustview %F`, generated `MimeType=` + policy test; opens **case A/B** files as normal tabs and folders below the root in Browse | a double click in Dolphin opens a library medium in the running or a new RustView, focused, on native Wayland and X11 |
| M2 | `MediaKey`, `LooseMediaStore`, loose tabs (**case C/D/E**), locks with reasons, marker icon, context tooltips, error pulse, inspector from file facts | any picture or video from anywhere opens; nothing is written to the library |
| M3 | `OriginKind::Folder`, folder list (library for A/B, one `readdir` for C), selection lists, sort menu, list content button, paging keys, skip missing, network folders in the background | paging like Gwenview, measured on a 10,000-file folder |
| M4 | Move/Copy to Library with folder picker, in-place switch to a library tile, "Already in the library?", Show in Browse | a loose file becomes a rated library medium in two clicks |
| M5 | File Formats page: Viewer and Assoc. columns with header tooltips and their coupling, All on/off, reading the effective default, writing `mimeapps.list` | Plasma's Default Applications shows RustView; switching off gives the choice back to Plasma |
| M6 | Toast layer, Settings > Viewer section, background opening behind dialogs and the fullscreen, folders outside the root in Browse, edge cases (temp, remote, read-only, multi-file limits), README, startup measurement | all edge cases of section 11 checked in the test environment, on native Wayland and X11 |

Each milestone is a testable state with its own version bump.

## Risks

- **Record assumptions everywhere**: the `MediaKey` refactor touches tabs, Multiview, panels, editing and library
  events. Mitigation: the enum makes the compiler list every site; loose branches are small; M2 lands only with tests
  per site.
- **Focus on Wayland**: tokens can be refused by KWin (user clicked elsewhere meanwhile); our own `xdg_activation_v1`
  binding must use winit's display and surface. Fallback: KWin helper.
- **Startup time**: forwarding must not load anything heavy, and the cold path must not decode the Browse list before
  the opened picture.
- **mimeapps.list**: KDE caches associations and other tools rewrite the user file; RustView changes only its own
  entries and never writes without a click.
- **LMDB in two processes**: avoided by the single instance; `rustview api` already coexists.

## Side finding

`folders.support_dot_hidden_files` (Settings > Folders, "Support .hidden files") was stored and shown but never read:
`library/folder_walker.rs` read `.hidden` files unconditionally. Fixed in 0.6.35 (`folder_walker::set_dot_hidden_support`,
set by the settings registry with the format policy; the next refresh or folder move uses it).

### Preloading: measured (0.6.38)

Debug build with the Slint MCP (`opt-level = 3`), this VM (6 cores, virtio-gpu), main window maximized (1600x844), a
folder of 30 JPEGs (10x 8000x6000 smooth, 10x 6000x4000 camera-like noise 7.5 MB, 10x 4000x3000), opened from the system,
then 12 steps forward 1.5 s apart and 12 steps back 0.12 s apart. Time = page key to the picture in its tile
(`[Precache] Page step shows its picture`), two interleaved runs each.

| Preloading | slow steps (ms) | fast steps (ms) |
|---|---|---|
| off | 55 / 180 / 265 (by picture kind) | 54 to 194, steps skipped while decoding |
| on (10 per side) | 0 to 2 | 0 |

Every step with preloading on was a cache hit, also the fast steps back. The first picture is not delayed: the workers
start only after it was decoded (`precache-N` decodes follow the `multiview-image` decode in the log).
