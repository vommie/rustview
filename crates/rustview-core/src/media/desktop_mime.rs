//! The MIME types of the desktop entry's `MimeType=` line (`packaging/io.github.vommie.rustview.desktop`): every image and video
//! type of [`FORMAT_SPECS`] that shared-mime-info knows, the names shared-mime-info uses where the table has another one, and
//! `inode/directory`. Listing a type only offers `RustView` in "Open With"; it never makes it the default application. A policy
//! test (`crates/rustview/tests/desktop_entry_policy.rs`) keeps the desktop file equal to [`desktop_mime_types`].

use super::{FORMAT_SPECS, MediaFormat};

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
/// the more specific types of a family the table names once (the portable anymap formats): (the table's type, the name).
const SHARED_MIME_INFO_NAMES: [(&str, &str); 10] = [
    ("image/heic", "image/heif"),
    ("image/x-qoi", "image/qoi"),
    ("image/vnd-ms.dds", "image/vnd.ms-dds"),
    ("image/vnd.microsoft.icon", "image/x-icon"),
    ("image/x-portable-anymap", "image/x-portable-bitmap"),
    ("image/x-portable-anymap", "image/x-portable-graymap"),
    ("image/x-portable-anymap", "image/x-portable-pixmap"),
    ("video/x-dv", "video/dv"),
    ("video/x-matroska", "video/matroska"),
    ("video/x-msvideo", "video/vnd.avi"),
];

/// The types of the `MimeType=` line, sorted and without duplicates.
pub fn desktop_mime_types() -> Vec<&'static str> {
    let mut types: Vec<&'static str> = FORMAT_SPECS
        .iter()
        .filter(|spec| spec.media_type.is_some())
        .flat_map(|spec| format_mime_types(spec.format))
        .chain([DIRECTORY_MIME])
        .collect();
    types.sort_unstable();
    types.dedup();
    types
}

/// The MIME types a file manager may hand in for files of `format` (its type when shared-mime-info knows it, and the names
/// shared-mime-info uses for it): what a default application is set for. Empty = no desktop knows the format by a type.
pub fn format_mime_types(format: MediaFormat) -> Vec<&'static str> {
    let Some(spec) = FORMAT_SPECS
        .iter()
        .find(|spec| spec.format == format && spec.media_type.is_some())
    else {
        return Vec::new();
    };
    let own = Some(spec.mime).filter(|mime| !UNKNOWN_TO_SHARED_MIME_INFO.contains(mime));
    own.into_iter()
        .chain(
            SHARED_MIME_INFO_NAMES
                .iter()
                .filter(|(table, _)| *table == spec.mime)
                .map(|(_, name)| *name),
        )
        .collect()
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

    #[test]
    fn a_format_has_its_type_and_the_names_of_shared_mime_info() {
        assert_eq!(
            format_mime_types(MediaFormat::from_path(std::path::Path::new("a.jpg"))),
            ["image/jpeg"]
        );
        assert_eq!(
            format_mime_types(MediaFormat::from_path(std::path::Path::new("a.qoi"))),
            ["image/qoi"]
        );
        let heic = format_mime_types(MediaFormat::from_path(std::path::Path::new("a.heic")));
        assert!(heic.contains(&"image/heic") && heic.contains(&"image/heif"));
        assert_eq!(format_mime_types(MediaFormat::Unknown), Vec::<&str>::new());
        let table: Vec<&str> = FORMAT_SPECS.iter().map(|spec| spec.mime).collect();
        for (mime, _) in SHARED_MIME_INFO_NAMES {
            assert!(table.contains(&mime), "{mime} is no longer in FORMAT_SPECS");
        }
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
