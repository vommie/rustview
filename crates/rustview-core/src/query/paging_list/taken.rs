//! When a photo was taken: EXIF `DateTimeOriginal` (or `DateTimeDigitized`, then `DateTime`), read with `kamadak-exif` on a
//! worker, and only when the user sorts a paging list by it. The time is compared as written by the camera (no time zone).

use super::ListEntry;
use crate::media::MediaType;
use std::path::Path;

/// The time `path` was taken, in seconds as if it were UTC; `None` without EXIF or a date in it.
pub fn read(path: &Path) -> Option<i64> {
    let file = std::fs::File::open(path).ok()?;
    let exif = exif::Reader::new()
        .read_from_container(&mut std::io::BufReader::new(file))
        .ok()?;
    [
        exif::Tag::DateTimeOriginal,
        exif::Tag::DateTimeDigitized,
        exif::Tag::DateTime,
    ]
    .into_iter()
    .find_map(|tag| {
        let field = exif.get_field(tag, exif::In::PRIMARY)?;
        let exif::Value::Ascii(ref values) = field.value else {
            return None;
        };
        let date = exif::DateTime::from_ascii(values.first()?).ok()?;
        let day = chrono::NaiveDate::from_ymd_opt(i32::from(date.year), u32::from(date.month), u32::from(date.day))?;
        let time = day.and_hms_opt(u32::from(date.hour), u32::from(date.minute), u32::from(date.second))?;
        Some(time.and_utc().timestamp())
    })
}

/// Reads the dates of the images that were not read yet (worker thread). Videos have none.
pub fn fill(entries: &mut [ListEntry]) {
    for entry in entries.iter_mut().filter(|e| !e.taken_read) {
        entry.taken_read = true;
        if entry.media_type == MediaType::Image {
            entry.taken = read(&entry.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_without_exif_has_no_date() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("plain.png");
        image::RgbImage::from_pixel(2, 2, image::Rgb([1, 2, 3]))
            .save(&file)
            .expect("write");
        assert_eq!(read(&file), None);
        assert_eq!(read(&dir.path().join("missing.jpg")), None);
    }
}
