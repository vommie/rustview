//! The desktop entry hands files to `RustView` (`Exec=rustview %F`) and offers it in "Open With" for every type it can show:
//! its `MimeType=` line is the one `rustview_core::media::desktop_mime` derives from the format table.

use std::path::PathBuf;

fn desktop_file() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packaging/io.github.vommie.rustview.desktop");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn value<'a>(entry: &'a str, key: &str) -> Option<&'a str> {
    entry
        .lines()
        .find_map(|line| line.strip_prefix(key).and_then(|rest| rest.strip_prefix('=')))
}

#[test]
fn the_desktop_entry_takes_files() {
    let entry = desktop_file();
    assert_eq!(value(&entry, "Exec"), Some("rustview %F"));
    // TryExec names a program file without arguments: "rustview %F" is no file, and Plasma then hides the whole entry
    // (no menu entry, no Open With, no file association; 0.6.30 to 0.6.35).
    assert_eq!(value(&entry, "TryExec"), Some("rustview"));
    assert_eq!(
        value(&entry, "DBusActivatable"),
        None,
        "D-Bus activation is off (docs/system_viewer.md)"
    );
}

#[test]
fn the_mime_line_matches_the_format_table() {
    let entry = desktop_file();
    let expected = rustview_core::media::desktop_mime::desktop_mime_line();
    assert_eq!(
        value(&entry, "MimeType"),
        Some(expected.as_str()),
        "packaging/io.github.vommie.rustview.desktop needs:\nMimeType={expected}"
    );
}
