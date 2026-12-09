# RustView as the system image viewer (concept)

Status: **concept, not implemented.** Open decisions are marked **[Q]** and are asked in a questionnaire; this document
is updated with the answers before any code is written.

## Goal

A double click on a picture (optionally a video) in Dolphin or any other program opens it at once in a RustView tab,
wherever the file lives. RustView stays a root-based media manager: only media below the root folder are in the
library and can be rated and tagged. Files outside the root can be viewed, paged and (where safe) edited, and can be
moved or copied into the library in one step. RustView can register itself as the default application, per format or
for all supported formats, and undo that.

Non-goals: no second library, no hidden records for outside files, no watching of folders, no KIO or GVfs code of our
own, no change of the Browse view.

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
| Paging | only a Browse-origin Multiview with one image pages (`instance_actions.rs:304`), over the Browse list (`ui/multiview/navigation.rs`); **a tab never pages** (user decision 2026-10-24) | Paging through the folder of an opened file is a new list source and an exception to that decision **[Q]** |
| Root | `general.root_folder`; a scope for the tree and scans, not an enforced limit; folders by path are indexed (`get_folder_by_path`), media by name inside a folder (O(folder)) | Classifying an opened path is cheap: canonicalize, prefix test, folder lookup, name lookup |
| Records for new files | `cli_api::handlers::set_media` creates a record for any path; `index_edited_copy` + `FolderCreator::register_existing` index a saved copy, also outside the root | On-demand indexing of a single file in the root and "move into library" reuse these |
| Formats | `FORMAT_SPECS`: 50 formats (28 image, 22 video), each with one MIME type | The `MimeType=` line can be generated and tested from the table |
| Open With | `system/desktop.rs` lists apps with `gio mime`, launches with `freedesktop-desktop-entry`; never reads or writes `mimeapps.list` | Reading and writing defaults is new |
| Precedent | RustCut: single instance over a Unix socket in `$XDG_RUNTIME_DIR` named by a hash of the config dir, `Exec=rustcut %F`, `MimeType=video/*;...` | Proven in a sibling; the bus name below follows the same per-profile idea |

## How other viewers do it

- **Gwenview**: one window per launch unless reused; View mode with a thumbnail bar of the file's folder; sort by name
  (natural), date, size; long-standing complaints that its order does not follow Dolphin's. Plasma's default for images.
- **Loupe** (GNOME): opening a file loads the other images of its folder, sorted alphabetically (the file manager's
  order for non-ASCII names); previous/next buttons and arrow keys; Delete moves to the trash; one window per file.
- **XnView MP**: option "Allow only one instance": a second launch opens the file as a new tab in the running window
  (known bug reports: the window does not always come to the front).
- **nomacs / qView**: single-instance options; folder paging; minimal chrome.
- Common to all: the folder of the file is the paging list; nothing is written into a catalog just because a file
  was viewed; the viewer reads the folder once when the file is opened.

## Design

### 1. Entry points

- `rustview [PATH|URI]...`: positional paths; `file://` URIs are accepted and decoded (percent-encoding, non-UTF-8
  names via `OsString`). A directory argument opens that folder in Browse when it is in the root, else it is refused
  with a message **[Q]**.
- Desktop file: `Exec=rustview %F`. With `%F` KIO and GVfs hand us local paths: a mounted share (kio-fuse or the GVfs
  FUSE mount) gives a FUSE path, otherwise KIO downloads a temporary copy and offers to upload it after a change. We
  never speak `smb://` ourselves. `%U` would make us handle remote URLs; not wanted.
- `MimeType=` lists every MIME type of `FORMAT_SPECS` that the system's shared-mime-info knows, plus common aliases
  (`image/heif`, `image/x-icon`, `image/x-portable-pixmap`/`-graymap`/`-bitmap`, ...). A policy test compares the line
  with the table. Types unknown to shared-mime-info (`image/x-qoi`, `video/h264`, ...) are left out: no file manager
  would ever ask for them. Whether video types are listed at all is **[Q]** (listing them only adds RustView to
  "Open With"; it never makes it the default).
- One desktop file or a second, hidden one (`io.github.vommie.rustview.viewer.desktop`, `NoDisplay=true`,
  `Exec=rustview --viewer %F`) that appears as "RustView Viewer" in "Open With" **[Q]**. Recommended: one file.

### 2. Single instance and hand-over

Recommended: **D-Bus, `org.freedesktop.Application`** on the well-known name `io.github.vommie.rustview` (matches
the desktop file name, as the Desktop Entry spec wants), implemented with zbus (already a dependency).

1. Right after the command line is parsed (before logging, Slint, LMDB), a launch with paths tries to call
   `Open(uris, platform_data)` on the name. `platform_data` carries `activation-token` (from `XDG_ACTIVATION_TOKEN`)
   and `desktop-startup-id` (from `DESKTOP_STARTUP_ID`). If the call succeeds, the process exits (target: < 50 ms,
   measured). A launch without paths calls `Activate` (the window comes to the front) **[Q]**.
2. Otherwise the process starts normally and requests the name after the first frame; a race between two cold starts
   is decided by the bus (the loser forwards to the winner and exits; it has not shown a window yet).
3. The running instance's listener thread receives `Open`, hops to the UI thread (`upgrade_in_event_loop`) and runs
   the same open path as a cold start.
4. Per profile: a profile with another config dir (the test profile, `--home DIR`) uses
   `io.github.vommie.rustview.p<hash of the config dir>`, so a test instance never takes files meant for the user's
   RustView, and the other way round.
5. Not `DBusActivatable=true` for now: the bus would start RustView with the bus daemon's environment (no display
   variables before systemd's import, no working directory), and every launcher would depend on the service file.
   It can come later; the interface is the same.

Alternative: a Unix socket like RustCut's (`$XDG_RUNTIME_DIR/rustview-<hash>.sock`). Same behavior, no standard
interface, no `gapplication` tooling. **[Q]**

### 3. Focus and activation

- **Cold start**: read the token from the environment (`read_token_from_env`), pass it to the main window's attributes
  (`with_activation_token` in the existing `with_winit_window_attributes_hook`), unset it for child processes. KWin then
  focuses the new window even with strict focus-stealing prevention.
- **Running instance, Wayland**: activate the main window with the forwarded token through our own `xdg_activation_v1`
  binding on winit's display (same technique as `system/dnd/wayland_source.rs`). Fallback under KWin: the helper
  script activates the window (`workspace.activeWindow`). Without a valid token KWin marks the window as demanding
  attention (task bar) instead of raising it; that is the compositor's rule and is accepted.
- **Running instance, X11**: `_NET_ACTIVE_WINDOW` client message with the startup id's timestamp (x11rb, in
  `viewer/x11/`).
- A minimized main window is restored; a maximized one stays maximized; the window never moves.
- If a modal dialog or the settings window is open, the files are queued and opened when it closes; the dialog comes
  to the front meanwhile **[Q]**. If the Multiview fullscreen is open, the tab opens behind it and a hint says so **[Q]**.

### 4. Classifying an opened file

Each path is canonicalized (symlinks resolved; the tab shows the name the user opened) and compared with the
canonical root:

| Case | Condition | Opens as |
|---|---|---|
| **A** library medium | below the root, record exists, not deleted | a normal tab of that record (`open_or_focus_media`); everything works |
| **B** new in the root | below the root, no record (never scanned), format enabled | **[Q]** recommended: index this one file at once (record from `inspect_physical_file`, folder registered if new, MD5 on a worker afterwards), then case A |
| **C** outside the root | not below the root, or no root set | a **loose medium** (below) |
| **D** switched-off format | format disabled in Settings > File Formats | loose medium with the reason "format switched off" **[Q]** |
| **E** not supported | extension and header unknown | not opened; a notification names the file (or RustView hands it to the system's next application **[Q]**) |
| **F** missing/unreadable | gone between the click and the open, no permission | error tile with the reason |

"Below the root" also holds for a hidden or excluded folder inside the root; those open as loose media too, because
the library deliberately does not cover them.

### 5. Loose media (files outside the library)

- A **`MediaKey`** replaces the bare `MediaId` in tiles, tab sessions and the open path:
  `MediaKey::Library(MediaId)` or `MediaKey::Loose(LooseId)`. A `LooseMediaStore` (memory only) holds path, format,
  media type (from the header), size, mtime, pixel size once decoded, and the edit identity. Nothing of it is written
  to LMDB or the thumbnail packs; thumbnails of loose media (tab grid, paging strip) live in the RAM cache only.
- The compiler then finds every place that needs a record (panels, rating, tags, rename, delete, refresh, library
  events, `close_guard`); each gets an explicit loose branch. Library events never reach loose tiles, except the
  "moved into library" event below.
- **Locked for loose media** (grayed, with the reason as tooltip and in the panel):
  rating and tags (panel, hotkeys Ctrl+0..5, context menu) always. Hotkeys show the Multiview hint
  "Not in the library: copy or move it there to rate" instead of doing nothing.
- **Allowed for loose media** **[Q]** (recommendation in brackets): view, zoom, video playback (yes); crop, Save As
  (yes: no record is needed; Save As into the root indexes the copy as today); Save in place (yes, with the same
  safety checks; disabled on read-only places); Open With, Open in File Manager, Copy path (yes); rename and delete to
  the trash (plain file operations, no library involved: yes, each behind the existing dialogs); Duplicate tile, merge
  tabs (yes).
- **Visible marker**: a badge on the tab and the tab grid item ("Outside library", icon), a line at the top of the
  Tag & Rate panel with the actions **Move to Library...** / **Copy to Library...**, and the inspector showing the file
  facts read at open (size, pixel size, dates, path) instead of library fields **[Q]** (variants in the questionnaire).
- Pending rating (idea **[Q]**): a rating given to a loose medium is kept in memory and applied when the file is moved
  or copied into the library in the same session; lost otherwise (said in the tooltip).

### 6. Into the library

- **Move to Library...** / **Copy to Library...** open a folder picker that shows only the root's tree (the existing
  folder dialog with the root as its top) plus New Folder; default target **[Q]**: the last folder used, or an
  "Inbox" folder in the root.
- The transfer uses `robust_move_file` / a copy, then `FolderCreator::register_existing` (if the folder is new to the
  library) and a new `index_single_file` built from `index_edited_copy`'s steps; conflicts use the existing
  overwrite/rename questions.
- Afterwards the tile switches from `Loose` to `Library` in place (like `adopt_saved_copy` after Save As): same
  picture, no new decode; rating and tags unlock; the Browse tree reloads that folder's counts; a pending rating is
  applied.
- Drag and drop of a loose tab onto a tree folder does the same (later milestone).

### 7. Paging through the folder

Recommended: an opened file pages through **its folder** (like Gwenview and Loupe), which is an exception to "a tab
never pages" **[Q]**:

- A third origin, `OriginKind::Folder`, with its own list source: case A/B folders use the library's records (no
  drive access, the library's sort order); case C folders are read **once, when the file is opened** (one `readdir`,
  names only, filtered by the extension table; no `stat` unless sorting by date or size, then on a worker). That read
  is tied to the user's explicit open, so it satisfies the core principle.
- Sort order **[Q]**: natural name order (Dolphin's default) recommended; date and size as choices; no attempt to read
  Dolphin's per-folder view properties.
- Keys: the Fullscreen paging keys of the keymap (Left/Right, Page Up/Down, wheel over an image) in a new keymap area
  "Viewer Tab" **[Q]**; videos keep their player keys as today.
- No folder watching (no inotify): a file deleted meanwhile is skipped with a hint; F5 reads the list again.
- Paging replaces the tile's medium (through `close_guard` for unsaved edits), never opens new tabs.
- Large folders (10,000+ entries) are read on a worker; the tab shows the opened file at once.
- Remote/FUSE folders **[Q]**: no neighbor list by default (a `readdir` on a slow share can take seconds), or read it
  with a time limit.
- Videos in the list: images only, or images and videos **[Q]**.

### 8. Several files and repeated opens

- One `Open` call with several files (Dolphin: select, Enter) **[Q]**: recommended one tab that pages over exactly the
  selected files (the selection replaces the folder list); alternatives: one tab per file, or one Multiview tab for
  2-4 files.
- More than a limit (e.g. 20) asks before opening.
- A file that is already open in a tab focuses that tab instead of opening a second one **[Q]**.
- Reuse (Gwenview style) **[Q]**: each open makes a new tab, or the last viewer tab is replaced (keeps the tab bar
  short), as a setting.

### 9. Cold start as a viewer

- The window is shown with the tab already active (the Browse state loads as usual in the background). The opened
  file is decoded first; the folder tree and Browse list come after it. Startup stages get a `ViewerOpen` mark; the
  time to the first picture is measured like the existing startup stages.
- Closing: when RustView was started for a file and the last viewer tab is closed, the app **[Q]**: stays open in
  Browse (recommended for a media manager) or quits (Gwenview-like). Esc in a viewer tab **[Q]**: nothing (today),
  close the tab, or quit when started as a viewer.
- Optional "light start" (do not load the Browse list until Browse is shown) is a measured optimization, not part of
  the first version.

### 10. Default application (Settings)

New settings page **System Integration** (sidebar after Viewer) **[Q]** for the name and place:

- **Status line**: "RustView opens N of 28 image formats and M of 22 video formats".
- **Buttons**: "Make RustView the default for all images", "... for all videos", "Restore previous defaults".
- **Per-format table**: format, MIME type, current default application (name and icon), a switch. Grouped Images /
  Videos, with the search field of the Formats page.
- **Writing**: `$XDG_CONFIG_HOME/mimeapps.list`, `[Default Applications]` gets `type=io.github.vommie.rustview.desktop;`
  and `[Added Associations]` gets RustView prepended; every other line is kept (rust-ini, as for `kwinrulesrc`), the
  file is written atomically (`atomic-write-file`), a backup is made once. Before the change, the previous default of
  every changed type is stored in `$XDG_STATE_HOME/rustview/default-apps.json`; "Restore" writes those back and removes
  RustView's lines (then the distribution's `kde-mimeapps.list`, i.e. Gwenview, applies again). After writing, KDE's
  cache is refreshed (`kbuildsycoca6` if present, else nothing: KService notices the file change).
- **Reading**: the effective default follows the mime-apps spec order (`~/.config/kde-mimeapps.list`,
  `~/.config/mimeapps.list`, `/etc/xdg/...`, `/usr/share/applications/kde-mimeapps.list`, ...); a crate that implements
  the spec is preferred over own code (to be chosen at implementation), `xdg-mime query default` as a cross-check in
  tests only. Read only when the page is opened.
- **Plasma**: System Settings > Default Applications (Image viewer, Video player) and > File Associations read the
  same file, so they show RustView afterwards; choosing Gwenview there undoes it, which RustView's page then shows.
- Writing outside RustView's own folders is an explicit user action on this page only, never automatic, never at
  install time.

### 11. Edge cases

- **Symlinks**: root test on canonical paths; a link into the root counts as inside; the tab title uses the link name.
- **Root changes** while loose tabs are open: their classification is redone (a loose medium now below the root
  becomes case B).
- **File renamed or deleted** outside RustView while open: the picture stays; Save asks (existing conflict identity);
  paging skips it.
- **Temporary files** (mail attachments, browser downloads, KIO copies of remote files): loose; Save in place writes
  into the temporary copy, and KIO asks to upload it when RustView exits; a hint in the save dialog for paths below
  `/tmp`, `$XDG_RUNTIME_DIR` or the cache dir **[Q]**.
- **Archives** (Ark/`zip:/` through KIO): KIO extracts one temporary file; no neighbors.
- **Trash** (`trash:/`): Dolphin passes the real path in `~/.local/share/Trash/files`; loose, Delete disabled.
- **Read-only places** (DVD, mounted ISO, `/usr/share`): Save in place, rename and delete disabled with the reason.
- **Removable drives** unmounted while a tab is open: error tile on the next decode; nothing else breaks.
- **Animated and multi-page** files: shown like in Browse; editing refused as today.
- **Disabled format, corrupt file, huge picture**: the existing error tile and decoder limits.
- **Two cold starts at once** (two Dolphin double clicks quickly): the bus decides; no second window.
- **Different user profile** (test profile): own bus name, no cross-talk.
- **Running `rustview api`** while the app runs: unchanged (headless, own LMDB handle).
- **Shutdown in progress** when `Open` arrives: the listener refuses; the caller starts a new instance after the old
  name is gone (waits up to 2 s).
- **Unicode and spaces** in names: paths stay `OsString` end to end; logs go through `LogObscurer`.
- **Directory argument**, **`-` (stdin)**, **URLs other than `file://`**: refused with a message (no stdin support).

### 12. Logging and privacy

New messages are prefixed `[SystemViewer]`, `[SingleInstance]`, `[DefaultApps]`; every path through `LogObscurer`;
MIME types and desktop ids are not user data.

## Milestones

| # | Content | Done when |
|---|---|---|
| M1 | CLI paths, `org.freedesktop.Application` listener and forwarding, activation (cold start token, Wayland `xdg_activation_v1`, X11 `_NET_ACTIVE_WINDOW`), `Exec=rustview %F`, generated `MimeType=` + policy test; opens **case A** files as normal tabs | double click in Dolphin opens a library medium in the running or a new RustView, focused, on Wayland and X11 |
| M2 | `MediaKey`, `LooseMediaStore`, loose tabs (**case C/D**), locks with reasons, markers, inspector from file facts, hints for rating keys | any picture or video from anywhere opens; nothing is written to the library |
| M3 | `OriginKind::Folder`, folder list (library for A/B, one `readdir` for C), sort, paging keys, skip missing | paging like Gwenview, measured on a 10,000-file folder |
| M4 | Case B on-demand indexing, Move/Copy to Library with folder picker, in-place switch to a library tile, pending rating | a loose file becomes a rated library medium in two clicks |
| M5 | Settings > System Integration: read effective defaults, set per format / all, restore, backup | Plasma's Default Applications shows RustView; Restore brings Gwenview back |
| M6 | Edge cases (temp, remote, read-only, multi-file limits, dialogs/fullscreen queueing), docs (`docs/system_viewer.md`, README), startup measurement | all edge cases of section 11 checked in the test environment |

Each milestone is a testable state with its own version bump.

## Risks

- **Record assumptions everywhere**: the `MediaKey` refactor touches tabs, Multiview, panels, editing and library
  events. Mitigation: the enum makes the compiler list every site; loose branches are small; M2 lands only with tests
  per site.
- **Focus on Wayland**: tokens can be refused by KWin (user clicked elsewhere meanwhile); our own `xdg_activation_v1`
  binding must use winit's display and surface. Fallback: KWin helper.
- **Startup time**: a viewer is judged by its cold start; forwarding must not load anything heavy, and the cold path
  must not decode the Browse list before the opened picture.
- **mimeapps.list**: KDE caches associations, distributions ship `kde-mimeapps.list`, and other tools rewrite the user
  file; RustView keeps a backup and a restore and never writes without a click.
- **User decision "a tab never pages"**: folder paging needs an explicit exception.
- **LMDB in two processes**: avoided by the single instance; `rustview api` already coexists.
