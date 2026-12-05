//! Options of the page Performance & Cache.

use super::{Show, Spec, opt};

const IMAGE_FORMATS: &[(&str, &str)] = &[("WebP", "WebP"), ("JPEG", "JPEG")];
const SCALING: &[(&str, &str)] = &[
    ("CatmullRom", "Bicubic (CatmullRom)"),
    ("Bilinear", "Bilinear (Triangle)"),
    ("Lanczos3", "Lanczos3"),
    ("Nearest", "Nearest"),
];
const ENGINES: &[(&str, &str)] = &[("FFmpeg", "FFmpeg (High Performance)"), ("MPV", "MPV (libmpv Engine)")];

pub(super) fn specs() -> Vec<Spec> {
    let mut all = database();
    all.extend(video());
    all
}

fn database() -> Vec<Spec> {
    vec![
        opt!(
            "performance.worker_threads",
            Performance,
            "Concurrency & Multiprocessing Architecture",
            "Rayon Worker Threads",
            "",
            "cpu cores parallel",
            Show::Unit("threads"),
            performance.worker_threads
        ),
        opt!(
            "performance.batch_commit_size",
            Performance,
            "Concurrency & Multiprocessing Architecture",
            "LMDB Batch Commit Size",
            "",
            "database transaction",
            Show::Unit("items"),
            performance.batch_commit_size
        ),
        opt!(
            "performance.memory_budget_mb",
            Performance,
            "Memory (RAM) Budget",
            "Automatic (half of the installed RAM)",
            "How much RAM RustView may use for caches.",
            "ram budget limit",
            Show::Custom(|d| match d.performance.memory_budget_mb {
                0 => "Automatic".to_owned(),
                mb => format!("{mb} MB"),
            }),
            performance.memory_budget_mb
        ),
        opt!(
            "performance.thumbnail_db_size",
            Performance,
            "Database Thumbnail Storage & Encoding",
            "Target DB Bounding Size",
            "",
            "resolution pixels",
            Show::Unit("px"),
            performance.thumbnail_db_size
        ),
        opt!(
            "performance.thumbnail_format",
            Performance,
            "Database Thumbnail Storage & Encoding",
            "Storage Format",
            "",
            "encoding",
            Show::Choices(IMAGE_FORMATS),
            performance.thumbnail_format
        ),
        opt!(
            "performance.thumbnail_quality",
            Performance,
            "Database Thumbnail Storage & Encoding",
            "Compression Quality",
            "",
            "",
            Show::Unit("%"),
            performance.thumbnail_quality
        ),
        opt!(
            "performance.scaling_algorithm",
            Performance,
            "Database Thumbnail Storage & Encoding",
            "Scaling Algorithm",
            "",
            "resize filter resampling",
            Show::Choices(SCALING),
            performance.scaling_algorithm
        ),
    ]
}

fn video() -> Vec<Spec> {
    vec![
        opt!(
            "performance.video_engine",
            Performance,
            "Video Thumbnailing & Previews",
            "Video Extraction Engine",
            "",
            "decoder backend",
            Show::Choices(ENGINES),
            performance.video_engine
        ),
        opt!(
            "performance.video_offset_percent",
            Performance,
            "Video Thumbnailing & Previews",
            "Primary Thumbnail Position Offset",
            "",
            "frame time",
            Show::Unit("%"),
            performance.video_offset_percent
        ),
        opt!(
            "performance.short_video_threshold_secs",
            Performance,
            "Video Thumbnailing & Previews",
            "Short Video Threshold (Linear Scan)",
            "",
            "length duration",
            Show::Unit("s"),
            performance.short_video_threshold_secs
        ),
        opt!(
            "performance.generate_video_previews",
            Performance,
            "Video Thumbnailing & Previews",
            "Generate multi-frame previews for hover animation",
            "",
            "frames animate",
            Show::OnOff,
            performance.generate_video_previews
        ),
        opt!(
            "performance.preview_frame_count",
            Performance,
            "Video Thumbnailing & Previews",
            "Preview Frame Count (10%-90% split)",
            "",
            "frames",
            Show::Unit("frames"),
            performance.preview_frame_count
        ),
        opt!(
            "performance.custom_preview_settings",
            Performance,
            "Video Thumbnailing & Previews",
            "Use dedicated compression settings for previews",
            "",
            "",
            Show::OnOff,
            performance.custom_preview_settings
        ),
        opt!(
            "performance.preview_format",
            Performance,
            "Video Thumbnailing & Previews",
            "Preview Storage Format",
            "",
            "encoding",
            Show::Choices(IMAGE_FORMATS),
            performance.preview_format
        ),
        opt!(
            "performance.preview_quality",
            Performance,
            "Video Thumbnailing & Previews",
            "Preview Compression Quality",
            "",
            "",
            Show::Unit("%"),
            performance.preview_quality
        ),
    ]
}
