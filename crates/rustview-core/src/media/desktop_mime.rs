//! The MIME types of the desktop entry's `MimeType=` line (`packaging/io.github.vommie.rustview.desktop`): every image and video
//! type of [`FORMAT_SPECS`] that shared-mime-info knows, the names shared-mime-info uses where the table has another one, and
//! `inode/directory`. Listing a type only offers `RustView` in "Open With"; it never makes it the default application. A policy
//! test (`crates/rustview/tests/desktop_entry_policy.rs`) keeps the desktop file equal to [`desktop_mime_types`].

use super::FORMAT_SPECS;

/// Folders: `RustView` is offered for them in "Open With" (they open in Browse), never set as their default.
pub const DIRECTORY_MIME: &str = "inode/directory";

/// MIME types of the table that shared-mime-info does not know (no file manager ever hands such a type to an application).
const UNKNOWN_TO_SHARED_MIME_INFO: [&str; 11] = [
    "application/gxf",
    "image/vnd-ms.dds",
    "image/x-dpx",
    "image/x-qoi",
    "video/h264",
    "video/h265",
    "video/x-dv",
    "video/x-ivf",
    "video/x-ms-wtv",
    "video/x-nut",
    "video/x-yuv4mpeg",
];

/// The names shared-mime-info gives formats of the table that the table names otherwise (its alias, or a type of its own), and
/// the more specific types of a family the table names once (the portable anymap formats).
const SHARED_MIME_INFO_NAMES: [&str; 10] = [
    "image/heif",
    "image/qoi",
    "image/vnd.ms-dds",
    "image/x-icon",
    "image/x-portable-bitmap",
    "image/x-portable-graymap",
    "image/x-portable-pixmap",
    "video/dv",
    "video/matroska",
    "video/vnd.avi",
];

/// The types of the `MimeType=` line, sorted and without duplicates.
pub fn desktop_mime_types() -> Vec<&'static str> {
    let mut types: Vec<&'static str> = FORMAT_SPECS
        .iter()
        .filter(|spec| spec.media_type.is_some())
        .map(|spec| spec.mime)
        .filter(|mime| !UNKNOWN_TO_SHARED_MIME_INFO.contains(mime))
        .chain(SHARED_MIME_INFO_NAMES)
        .chain([DIRECTORY_MIME])
        .collect();
    types.sort_unstable();
    types.dedup();
    types
}

/// The value of the `MimeType=` key: every type followed by `;`.
pub fn desktop_mime_line() -> String {
    desktop_mime_types().iter().fold(String::new(), |mut line, mime| {
        line.push_str(mime);
        line.push(';');
        line
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_unknown_type_is_one_of_the_table() {
        let table: Vec<&str> = FORMAT_SPECS.iter().map(|spec| spec.mime).collect();
        for mime in UNKNOWN_TO_SHARED_MIME_INFO {
            assert!(
                table.contains(&mime),
                "{mime} is no longer in FORMAT_SPECS: drop it from the list"
            );
        }
    }

    #[test]
    fn the_line_has_images_videos_and_folders_only() {
        let types = desktop_mime_types();
        assert!(types.contains(&"image/jpeg") && types.contains(&"video/mp4") && types.contains(&DIRECTORY_MIME));
        assert!(!types.contains(&"application/octet-stream"));
        assert!(!types.iter().any(|t| UNKNOWN_TO_SHARED_MIME_INFO.contains(t)));
        let mut sorted = types.clone();
        sorted.dedup();
        assert_eq!(sorted, types);
        assert!(desktop_mime_line().ends_with(';'));
    }

    /// Where shared-mime-info is installed, every listed type is one of its types or aliases.
    #[test]
    fn shared_mime_info_knows_every_listed_type() {
        let root = std::path::Path::new("/usr/share/mime");
        if !root.join("packages").is_dir() {
            return;
        }
        let aliases = std::fs::read_to_string(root.join("aliases")).unwrap_or_default();
        for mime in desktop_mime_types() {
            let known = root.join(format!("{mime}.xml")).is_file()
                || aliases.lines().any(|line| line.split_whitespace().next() == Some(mime));
            assert!(known, "shared-mime-info does not know {mime}");
        }
    }
}
