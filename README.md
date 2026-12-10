# RustView

[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![Release](https://img.shields.io/github/v/release/vommie/rustview)](https://github.com/vommie/rustview/releases)
![Platform: Arch Linux / Manjaro, KDE Plasma](https://img.shields.io/badge/platform-Arch%20%7C%20Manjaro%20%7C%20KDE%20Plasma-1793d1)

A fast media browser for images and videos on Linux. RustView keeps its own library of your folders, tags and ratings, scrolls
through very large collections without stutter and never touches the drive unless you ask for a refresh. It is written in Rust with a
Slint user interface; videos play through the embedded mpv player and most formats are decoded by FFmpeg.

![A short tour: a video and a picture opened side by side in the Multiview, the picture cropped and saved, back in the Browse view](docs/screenshots/demo.webp)

![The Browse view: folder tree, thumbnail grid with rating and tag badges, the Tag & Rate panel with the selected picture's tags](docs/screenshots/browse.png)

## Quick start

1. Install the package (see [Install](#install)) and start RustView from the application menu.
2. Choose your media folder as the root folder in Settings > General.
3. Click **Refresh > Refresh Entire Tree (Full)** in the Folders toolbar once; RustView reads the drive only when you ask it to.
4. Pick a folder, select media and tag and rate them in the **Tag & Rate** panel (switch it to **ASSIGN**), or open them with a
   double click, `Enter` (tabs) or `F11` (Multiview).

## RustView and RustCut

[RustCut](https://github.com/vommie/rustcut) is the video cutter that belongs to RustView. It cuts, filters and renders clips and tags
and rates them in the same RustView library through RustView's command line API (`rustview api`), so a rendered clip shows up in
RustView with its tags and rating; the clips RustView already knows are recognized by their hash.

## Features

- **Browse** your folders as a thumbnail grid or a sortable table with a resizable column bar. Thumbnails carry badges for the rating, tags,
  media type and video duration; hovering a video or an animated picture plays a short preview. Rubber band selection, keyboard
  navigation and type-ahead find (just start typing a name) work in both views.
- **Folder tree and favorites** with hidden-folder handling, drag and drop of files onto folders, New Folder, rename, move and delete
  dialogs that explain exactly what happens on disk and in the library, and a history (`Alt+Left/Right`).
- **Tags and ratings:** a hierarchical tag tree, a tag history, ratings from 1 to 5 and queries by tag and rating. **Ctrl+0** (no rating) to **Ctrl+5** rate the selection, and in a Multiview every medium that is shown, with a short animation of the new rating.
- **Multiview:** up to four images or videos side by side in a fullscreen, or as a tab. Tiles follow your selection, can be pinned
  ("sticky"), swapped, duplicated and resized with gutters; every tile has a media action bar and **zoom** for images (slider, `Ctrl` + wheel,
  minimap).
- **Crop pictures** in the Multiview: a modern crop tool with live pixel size, aspect-ratio presets (left click landscape, right click portrait, O = original,
  Shift keeps the ratio) that works at every zoom; Undo/Redo, and Save that keeps quality (lossless JPEG crops on the block grid, the file's own quality
  otherwise, lossless formats stay lossless, EXIF/ICC/XMP kept) and never damages the original (written completely and checked first, conflicts are asked
  about). Save As exports to JPEG, PNG, WebP, AVIF, TIFF or BMP with their options; formats RustView only reads are saved that way.
- **Tabs and tab grid:** open media in tabs and see them all in a masonry grid; a lone medium fills the whole tab. Select tabs with Ctrl/Shift+click
  and **merge** them into one Multiview tab (videos keep playing), or merge a tab with its neighbors from its menu.
- **Formats:** 47 image and video formats (JPEG, PNG, WebP, AVIF, HEIC, TIFF, GIF, SVG, EXR, MP4, MKV, WebM, raw H.264/HEVC, ... see
  [docs/file_formats.md](docs/file_formats.md)), each switchable in the settings; the content, not the extension, decides what is an image
  or a video.
- **File operations:** copy, move, rename and delete (to the trash or permanently) with conflict handling, cut/copy/paste through the system
  clipboard and drag and drop to other applications.
- **Fast by design:** a ring pool of tiles keeps scrolling O(visible rows), records take about 300 bytes, large lists are loaded on a worker thread and a
  RAM budget bounds the thumbnail cache ([measurements](docs/perf/RESULTS.md)).
- **Private by design:** optional log obfuscation hides file names, paths and tag names in the log output.
- **Scriptable:** a headless command line API reads and writes ratings, tags and hashes for other tools, and a migration tool imports an
  XnView MP database.
- **Everything persists:** window state, sidebar widths, collapsed panels, the open folder, filters and selections.

| | |
| --- | --- |
| ![Multiview: a video and three pictures side by side, the video with its control bar](docs/screenshots/multiview.png) | ![A video tab with the control bar and the filter menu (rotate, mirror, deinterlace, picture adjustments, volume normalization)](docs/screenshots/video.png) |

![The tab grid: every open tab at a glance, videos keep their position](docs/screenshots/tab-grid.png)

## Platform

RustView targets **Arch Linux and Manjaro with KDE Plasma**. In an X11 session RustView runs on X11. In a Wayland session it runs as a
native Wayland program with every feature: videos and everything over them (drawn by the app itself), dragging files to other
programs, the pointer lock of the minimap drag, and under KWin the main window opens where it was last (or maximized) and dialogs stay
tied to their window. `RUSTVIEW_WINDOW_SYSTEM=x11` runs it through XWayland instead. Other distributions and desktops are not a target.

## Install

**Download the newest release** (Arch Linux, Manjaro) with the [GitHub CLI](https://cli.github.com/) (`sudo pacman -S github-cli`) or from the
Releases page. The [Releases page](https://github.com/vommie/rustview/releases)
lists every version with its changelog:

```bash
gh release download --repo vommie/rustview --pattern 'rustview-x86_64.pkg.tar.zst' --pattern SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing
sudo pacman -U rustview-x86_64.pkg.tar.zst
```

The package needs `ffmpeg` and `mpv` (both are installed as dependencies).

### Build from source

```bash
sudo pacman -S --needed rustup base-devel git clang pkgconf ffmpeg mpv
git clone git@github.com:vommie/rustview.git && cd rustview
cargo build --release            # a cold build takes about 10 minutes
./build-package.sh               # optional: builds dist/rustview-<version>-1-x86_64.pkg.tar.zst
```

Your library lives in `~/.local/share/rustview`, the settings in `~/.config/rustview/settings.json`. A new version always reads the
library and the settings of an older one; a schema change that old data cannot survive is not accepted.

## Command line

```bash
rustview ~/Pictures/beach.jpg ~/Videos/clip.mp4      # open media (and folders) in the RustView that runs, or start it with them
rustview api tag-tree --json
rustview api get-media --path /media/clip.mp4 --json
rustview api set-media --path /media/clip.mp4 --rating 5 --tags 1,4,7 --source MyTool --json
rustview api check-hashes --hashes-file hashes.txt --json
rustview api move-media --from /out/clip.mkv --to /videos/clip.mkv --json   # the record follows a moved file
rustview api regenerate-thumbnail --id 42 --path /videos/clip.mkv --json   # read the file again, new thumbnail (app open or closed)
rustview --migrate-xnview ~/.config/xnviewmp/XnView.db --yes      # import an XnView MP database
rustview api --help
```

### Opening files from other programs

RustView can be the system's image and video viewer: a double click in Dolphin, Open With or `rustview FILE` opens the file in
a tab of the RustView that runs (or starts it). Make it the default application per format in Settings > File Formats
(Assoc. column). A file outside your library folder is shown without being added: rating and tags stay locked until you move
or copy it into the library from the tab's toolbar. The tab pages through the file's folder (Left/Right, Page Up/Down, the
mouse wheel); the ten pictures on each side are decoded ahead in the background once the shown one is on screen, so paging
shows them at once (how many, or none, is a setting). Settings > Viewer > Files Opened From the System decides whether a new file gets a new tab or replaces the last
one, when to ask before opening many files, and whether a cold start opens the window or the fullscreen. While a dialog is
open the file opens in a tab behind it and a note at the bottom right says so; over the fullscreen a hint does. Files in the
Trash or on read-only media cannot be renamed or deleted from RustView, a picture there is saved as a copy, and a save into a
temporary folder (a mail attachment, a browser download) warns that the system may empty it.

## Limitations

- Arch Linux and Manjaro with KDE Plasma only; other distributions and desktops are not tested.
- Dropping files from other programs into RustView is not supported (on X11 neither).
- No light theme yet; the app uses one dark palette.

## Contributing

Bug reports and ideas are welcome as [issues](https://github.com/vommie/rustview/issues) and in the
[discussions](https://github.com/vommie/rustview/discussions). The repository does not take pull requests. [AGENTS.md](AGENTS.md)
holds the rules for contributors and coding agents (stack, licenses, icons, code style, checks). Cargo aliases: `cargo ck` (check),
`cargo cl` (clippy), `cargo t` (tests), `cargo br` (release build). The changes of every version are in [CHANGELOG.md](CHANGELOG.md).

## Security

Please report security problems privately, as described in [SECURITY.md](SECURITY.md).

## License

RustView's own source code is released under the [MIT License](LICENSE).

The built program as a whole is under the GPL-3.0: it links the system's libmpv and FFmpeg libraries, which are usually built under the
GPL (Arch and Manjaro do), and it uses Slint under its GPL-3.0 option. [ATTRIBUTION.md](ATTRIBUTION.md) and `LICENSES/` hold the notices
the licenses require; the package installs them to `/usr/share/licenses/rustview/`.

### Built with

- **[Slint](https://slint.dev)** by SixtyFPS GmbH, used under the GPL-3.0. RustView is made with Slint (<https://slint.dev>).
- [mpv](https://mpv.io) (libmpv) for video playback and [FFmpeg](https://ffmpeg.org) for decoding.
- [Tabler Icons](https://tabler.io/icons) (MIT) for the interface icons.
- [LMDB](https://www.symas.com/lmdb) through [heed](https://github.com/meilisearch/heed), [image](https://github.com/image-rs/image),
  [resvg](https://github.com/linebender/resvg) and many more crates (see `Cargo.lock`).
- The pictures and videos in the screenshots are public domain or CC BY works from Wikimedia Commons and NASA; authors and
  licenses are listed in [docs/screenshots/CREDITS.md](docs/screenshots/CREDITS.md).
