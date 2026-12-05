//! Options of the page Image Edit.

use super::{Show, Spec, opt};

const GRID: &[(&str, &str)] = &[("dragging", "While dragging"), ("always", "Always"), ("never", "Never")];
const OVERWRITE: &[(&str, &str)] = &[
    ("safe", "Safe (temporary backup)"),
    ("trash", "Original to the trash"),
    ("direct", "Replace directly"),
];
const SUBSAMPLING: &[(&str, &str)] = &[("420", "4:2:0"), ("422", "4:2:2"), ("444", "4:4:4")];
const PNG: &[(&str, &str)] = &[("fast", "Fast"), ("default", "Balanced"), ("best", "Smallest file")];
const TIFF: &[(&str, &str)] = &[("none", "None"), ("lzw", "LZW"), ("deflate", "Deflate")];

pub(super) fn specs() -> Vec<Spec> {
    let mut all = cropping();
    all.extend(presets());
    all
}

fn cropping() -> Vec<Spec> {
    vec![
        opt!(
            "image_edit.crop.aspect_ratios",
            ImageEdit,
            "Cropping",
            "Ratios of the crop tool",
            "The ratio button of the crop tool goes through these ratios.",
            "aspect presets 16:9 4:3",
            Show::Plain,
            image_edit.crop.aspect_ratios
        ),
        opt!(
            "image_edit.crop.grid",
            ImageEdit,
            "Cropping",
            "Rule-of-thirds lines",
            "Two lines each way inside the crop rectangle, a classic guide for placing a subject.",
            "grid guides thirds",
            Show::Choices(GRID),
            image_edit.crop.grid
        ),
        opt!(
            "image_edit.crop.align_jpeg_to_lossless_grid",
            ImageEdit,
            "Cropping",
            "Keep JPEG crops lossless",
            "The top left corner of the rectangle snaps to the 8 or 16 pixel blocks of the JPEG.",
            "blocks snap quality",
            Show::OnOff,
            image_edit.crop.align_jpeg_to_lossless_grid
        ),
        opt!(
            "image_edit.save.overwrite_mode",
            ImageEdit,
            "Saving",
            "Replacing the original",
            "What happens to the original file when an edited picture is saved over it.",
            "overwrite backup trash",
            Show::Choices(OVERWRITE),
            image_edit.save.overwrite_mode
        ),
    ]
}

fn presets() -> Vec<Spec> {
    vec![
        opt!(
            "image_edit.presets.jpeg_quality",
            ImageEdit,
            "Format Presets: JPEG",
            "Quality",
            "",
            "jpg photo compression",
            Show::Unit(""),
            image_edit.presets.jpeg_quality
        ),
        opt!(
            "image_edit.presets.jpeg_subsampling",
            ImageEdit,
            "Format Presets: JPEG",
            "Chroma subsampling",
            "",
            "jpg color",
            Show::Choices(SUBSAMPLING),
            image_edit.presets.jpeg_subsampling
        ),
        opt!(
            "image_edit.presets.jpeg_progressive",
            ImageEdit,
            "Format Presets: JPEG",
            "Progressive",
            "",
            "jpg interlaced",
            Show::OnOff,
            image_edit.presets.jpeg_progressive
        ),
        opt!(
            "image_edit.presets.png_compression",
            ImageEdit,
            "Format Presets: PNG",
            "Compression",
            "",
            "png lossless",
            Show::Choices(PNG),
            image_edit.presets.png_compression
        ),
        opt!(
            "image_edit.presets.tiff_compression",
            ImageEdit,
            "Format Presets: TIFF",
            "Compression",
            "",
            "tiff tif lossless",
            Show::Choices(TIFF),
            image_edit.presets.tiff_compression
        ),
        opt!(
            "image_edit.presets.webp_lossless",
            ImageEdit,
            "Format Presets: WebP",
            "Lossless",
            "",
            "webp",
            Show::OnOff,
            image_edit.presets.webp_lossless
        ),
        opt!(
            "image_edit.presets.webp_quality",
            ImageEdit,
            "Format Presets: WebP",
            "Quality",
            "",
            "webp compression",
            Show::Unit(""),
            image_edit.presets.webp_quality
        ),
        opt!(
            "image_edit.presets.avif_quality",
            ImageEdit,
            "Format Presets: AVIF",
            "Quality",
            "",
            "avif compression",
            Show::Unit(""),
            image_edit.presets.avif_quality
        ),
        opt!(
            "image_edit.presets.avif_speed",
            ImageEdit,
            "Format Presets: AVIF",
            "Speed",
            "",
            "avif encoder slow fast",
            Show::Unit(""),
            image_edit.presets.avif_speed
        ),
    ]
}
