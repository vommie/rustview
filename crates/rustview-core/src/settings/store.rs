use super::schema::{
    AppSettings, DEFAULT_COL_FLAGS_WIDTH, DEFAULT_COL_PATH_WIDTH, DEFAULT_FULLSCREEN_FALLBACK_TARGET,
    DEFAULT_GRID_SPACING, DEFAULT_LEFT_SIDEBAR_ACTIVE_PANEL_TAB, DEFAULT_LEFT_SIDEBAR_PANEL_TABS,
    DEFAULT_MEDIA_TYPE_FILTER, DEFAULT_PREVIEW_FORMAT, DEFAULT_SCALING_ALGORITHM, DEFAULT_THUMBNAIL_ASPECT_RATIO,
    DEFAULT_THUMBNAIL_FORMAT, DEFAULT_VIDEO_ENGINE, DEFAULT_VIEWER_BACKGROUND_MODE, DEFAULT_WINDOW_HEIGHT,
    DEFAULT_WINDOW_WIDTH, GridAspectRatio, MAX_BATCH_COMMIT_SIZE, MAX_COL_WIDTH, MAX_CONFIRM_OPEN_FILE_COUNT,
    MAX_GRID_ITEM_BORDER_WIDTH, MAX_GRID_ITEM_CORNER_RADIUS, MAX_GRID_ITEM_PADDING_H, MAX_GRID_ITEM_PADDING_V,
    MAX_GRID_PADDING, MAX_GRID_SPACING, MAX_HOLD_TO_CONFIRM_MS, MAX_MAX_HISTORY_TAGS, MAX_MAXIMIZED_WINDOW_SIZE,
    MAX_MEMORY_BUDGET_MB, MAX_PREVIEW_FRAME_COUNT, MAX_QUALITY, MAX_SHORT_VIDEO_THRESHOLD_SECS, MAX_SIDEBAR_WIDTH,
    MAX_TAB_GRID_COLUMNS, MAX_TAG_HISTORY_HEIGHT, MAX_THUMBNAIL_DB_SIZE, MAX_THUMBNAIL_WIDTH, MAX_TOOLTIP_DELAY_MS,
    MAX_TYPE_AHEAD_MULTIVIEW_DELAY_MS, MAX_TYPE_AHEAD_NEW_SEARCH_GAP_MS, MAX_TYPE_AHEAD_TIMEOUT_MS,
    MAX_VIDEO_OFFSET_PERCENT, MAX_WORKER_THREADS, MIN_BATCH_COMMIT_SIZE, MIN_COL_WIDTH, MIN_CONFIRM_OPEN_FILE_COUNT,
    MIN_GRID_ITEM_BORDER_WIDTH, MIN_GRID_ITEM_CORNER_RADIUS, MIN_GRID_ITEM_PADDING_H, MIN_GRID_ITEM_PADDING_V,
    MIN_GRID_PADDING, MIN_GRID_SPACING, MIN_MAX_HISTORY_TAGS, MIN_MEMORY_BUDGET_MB, MIN_PREVIEW_FRAME_COUNT,
    MIN_QUALITY, MIN_SHORT_VIDEO_THRESHOLD_SECS, MIN_SIDEBAR_WIDTH, MIN_TAB_GRID_COLUMNS, MIN_TAG_HISTORY_HEIGHT,
    MIN_THUMBNAIL_DB_SIZE, MIN_THUMBNAIL_WIDTH, MIN_TOOLTIP_DELAY_MS, MIN_TYPE_AHEAD_TIMEOUT_MS,
    MIN_VIDEO_OFFSET_PERCENT, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, MIN_WORKER_THREADS, ThumbnailBadgeOverflow,
};
use super::schema::{
    DEFAULT_FULLSCREEN_BACKGROUND_COLOR, DEFAULT_FULLSCREEN_BACKGROUND_SOURCE, DEFAULT_FULLSCREEN_SOUND_FOLLOWS,
    DEFAULT_FULLSCREEN_ZOOM_MINIMAP_POSITION, DEFAULT_FULLSCREEN_ZOOM_RESAMPLE, FullscreenSettings,
    MAX_FULLSCREEN_IDLE_CURSOR_MS, MAX_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX, MAX_FULLSCREEN_ZOOM_MAX_PERCENT,
    MAX_FULLSCREEN_ZOOM_MINIMAP_SECS, MAX_FULLSCREEN_ZOOM_OUT_PERCENT, MAX_FULLSCREEN_ZOOM_STEP_PERCENT,
    MIN_FULLSCREEN_IDLE_CURSOR_MS, MIN_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX, MIN_FULLSCREEN_ZOOM_MAX_PERCENT,
    MIN_FULLSCREEN_ZOOM_MINIMAP_SECS, MIN_FULLSCREEN_ZOOM_OUT_PERCENT, MIN_FULLSCREEN_ZOOM_STEP_PERCENT,
};
use super::schema::{
    DEFAULT_FULLSCREEN_PLAYER_BAR_REVEAL, DEFAULT_FULLSCREEN_PLAYER_BAR_STYLE, DEFAULT_FULLSCREEN_PLAYER_NORMALIZE,
    DEFAULT_FULLSCREEN_PLAYER_SEEK, MAX_FULLSCREEN_PLAYER_BAR_HEIGHT_PX, MAX_FULLSCREEN_PLAYER_BAR_OPACITY_PERCENT,
    MIN_FULLSCREEN_PLAYER_BAR_HEIGHT_PX, MIN_FULLSCREEN_PLAYER_BAR_OPACITY_PERCENT,
};
use super::schema::{
    DEFAULT_FULLSCREEN_SELECTION_BRIGHTEN, DEFAULT_FULLSCREEN_SELECTION_CORNER_MARKS, MULTIVIEW_FOCUS_BRIGHTEN_LEVELS,
    MULTIVIEW_FOCUS_CORNER_LEVELS,
};
use super::schema::{MAX_VIEWER_VIDEO_JUMP_SECS, MIN_VIEWER_VIDEO_JUMP_SECS};
use crate::util::hex_color;
use parking_lot::Mutex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub struct SettingsStore {
    file_path: PathBuf,
    /// Held while the file is written: the writers (the UI thread and the background savers) share one temporary file.
    write_lock: Arc<Mutex<()>>,
}

impl SettingsStore {
    pub fn new(config_dir: &Path) -> Self {
        let file_path = config_dir.join("settings.json");
        Self {
            file_path,
            write_lock: Arc::new(Mutex::new(())),
        }
    }

    /// The settings on disk, sanitized, without writing anything (no defaults saved, no backup of an unreadable file):
    /// for headless readers such as `rustview api`, which must never change the app's files. `None` when the file is
    /// missing or unreadable.
    pub fn peek(&self) -> Option<AppSettings> {
        let content = fs::read_to_string(&self.file_path).ok()?;
        match serde_json::from_str::<AppSettings>(&content) {
            Ok(mut settings) => {
                Self::validate_and_sanitize(&mut settings);
                Some(settings)
            }
            Err(e) => {
                tracing::warn!(path = ?self.file_path, error = %e, "[SettingsStore] The settings cannot be read; defaults are used");
                None
            }
        }
    }

    /// Loads settings from disk with tolerant forward/backward compatibility.
    pub fn load(&self) -> AppSettings {
        if self.file_path.exists() {
            match fs::read_to_string(&self.file_path) {
                Ok(content) => match serde_json::from_str::<AppSettings>(&content) {
                    Ok(mut settings) => {
                        Self::validate_and_sanitize(&mut settings);
                        if super::migrate::apply(&mut settings) {
                            super::migrate::back_up(&self.file_path, env!("CARGO_PKG_VERSION"));
                            if let Err(e) = self.save(&settings) {
                                tracing::warn!(error = %e, "[SettingsStore] The migrated settings could not be saved");
                            }
                        }
                        return settings;
                    }
                    Err(e) => {
                        tracing::warn!(
                            path = ?self.file_path,
                            error = %e,
                            "[SettingsStore] Failed to parse settings JSON. Creating backup and restoring defaults"
                        );
                        let backup_path = self.file_path.with_extension("corrupted.bak");
                        let _ = fs::copy(&self.file_path, backup_path);
                    }
                },
                Err(e) => {
                    tracing::warn!(
                        path = ?self.file_path,
                        error = %e,
                        "[SettingsStore] Failed to read settings file"
                    );
                }
            }
        }

        let mut defaults = AppSettings::default();
        Self::validate_and_sanitize(&mut defaults);
        let _ = self.save(&defaults);
        defaults
    }

    pub fn save(&self, settings: &AppSettings) -> Result<(), std::io::Error> {
        self.save_latest(|| settings.clone())
    }

    /// Writes the settings that `latest` returns once the write lock is held, so that a writer which waited for another one
    /// never puts an older state over a newer one.
    pub fn save_latest(&self, latest: impl FnOnce() -> AppSettings) -> Result<(), std::io::Error> {
        let _writing = self.write_lock.lock();
        let settings = latest();
        let settings = &settings;
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let temp_path = self.file_path.with_extension("tmp");
        let json_data = serde_json::to_string_pretty(settings)?;
        fs::write(&temp_path, json_data)?;
        fs::rename(temp_path, &self.file_path)?;

        Ok(())
    }

    fn validate_and_sanitize(settings: &mut AppSettings) {
        settings.image_edit.sanitize();
        settings.debug.sanitize();
        settings.view.log_window.sanitize();

        settings.general.confirm_open_file_count = settings
            .general
            .confirm_open_file_count
            .clamp(MIN_CONFIRM_OPEN_FILE_COUNT, MAX_CONFIRM_OPEN_FILE_COUNT);
        settings.general.hold_to_confirm_ms = settings.general.hold_to_confirm_ms.min(MAX_HOLD_TO_CONFIRM_MS);
        let videos = &mut settings.viewer.videos;
        videos.jump_secs = videos
            .jump_secs
            .clamp(MIN_VIEWER_VIDEO_JUMP_SECS, MAX_VIEWER_VIDEO_JUMP_SECS);
        videos.jump_long_secs = videos
            .jump_long_secs
            .clamp(MIN_VIEWER_VIDEO_JUMP_SECS, MAX_VIEWER_VIDEO_JUMP_SECS);
        videos.ab_repeat.sanitize();

        // Formats: canonical ids in table order, without duplicates or ids no format has
        settings.formats.disabled_formats = settings.formats.format_mask().disabled_ids();
        settings.formats.viewer_disabled_formats = settings.formats.viewer_mask().disabled_ids();

        // Appearance sanitization
        settings.appearance.default_thumbnail_size = settings
            .appearance
            .default_thumbnail_size
            .clamp(MIN_THUMBNAIL_WIDTH, MAX_THUMBNAIL_WIDTH);

        let ratio = GridAspectRatio::from_str_name(&settings.appearance.thumbnail_aspect_ratio);
        settings.appearance.thumbnail_aspect_ratio = if settings.appearance.thumbnail_aspect_ratio.is_empty() {
            DEFAULT_THUMBNAIL_ASPECT_RATIO.to_string()
        } else {
            ratio.as_str().to_string()
        };

        // Unknown overflow names (e.g. from hand-edited files) fall back to the default behavior.
        settings.appearance.thumbnail_badge_overflow =
            ThumbnailBadgeOverflow::from_str_name(&settings.appearance.thumbnail_badge_overflow)
                .as_str()
                .to_string();

        settings.appearance.tooltip_delay_ms = settings
            .appearance
            .tooltip_delay_ms
            .clamp(MIN_TOOLTIP_DELAY_MS, MAX_TOOLTIP_DELAY_MS);

        settings.appearance.type_ahead_timeout_ms = settings
            .appearance
            .type_ahead_timeout_ms
            .clamp(MIN_TYPE_AHEAD_TIMEOUT_MS, MAX_TYPE_AHEAD_TIMEOUT_MS);
        settings.appearance.type_ahead_new_search_gap_ms = settings
            .appearance
            .type_ahead_new_search_gap_ms
            .min(MAX_TYPE_AHEAD_NEW_SEARCH_GAP_MS);
        settings.appearance.type_ahead_multiview_delay_ms = settings
            .appearance
            .type_ahead_multiview_delay_ms
            .min(MAX_TYPE_AHEAD_MULTIVIEW_DELAY_MS);

        // Grid Items Layout sanitization
        settings.appearance.grid_item_padding_horizontal = settings
            .appearance
            .grid_item_padding_horizontal
            .clamp(MIN_GRID_ITEM_PADDING_H, MAX_GRID_ITEM_PADDING_H);

        settings.appearance.grid_item_padding_vertical = settings
            .appearance
            .grid_item_padding_vertical
            .clamp(MIN_GRID_ITEM_PADDING_V, MAX_GRID_ITEM_PADDING_V);

        // Auto-heal: If grid_spacing was corrupted/forced to 48 by the previous MIN_GRID_SPACING typo,
        // restore it cleanly back to the intended default of 12px.
        if settings.appearance.grid_spacing == 48 {
            settings.appearance.grid_spacing = DEFAULT_GRID_SPACING;
        }

        settings.appearance.grid_spacing = settings
            .appearance
            .grid_spacing
            .clamp(MIN_GRID_SPACING, MAX_GRID_SPACING);

        settings.appearance.grid_padding = settings
            .appearance
            .grid_padding
            .clamp(MIN_GRID_PADDING, MAX_GRID_PADDING);

        settings.appearance.grid_item_border_width = settings
            .appearance
            .grid_item_border_width
            .clamp(MIN_GRID_ITEM_BORDER_WIDTH, MAX_GRID_ITEM_BORDER_WIDTH);

        settings.appearance.grid_item_corner_radius = settings
            .appearance
            .grid_item_corner_radius
            .clamp(MIN_GRID_ITEM_CORNER_RADIUS, MAX_GRID_ITEM_CORNER_RADIUS);

        // Tab Grid Settings sanitization
        settings.view.tab_grid_columns = settings
            .view
            .tab_grid_columns
            .clamp(MIN_TAB_GRID_COLUMNS, MAX_TAB_GRID_COLUMNS);

        // Performance sanitization
        if settings.performance.memory_budget_mb != 0 {
            settings.performance.memory_budget_mb = settings
                .performance
                .memory_budget_mb
                .clamp(MIN_MEMORY_BUDGET_MB, MAX_MEMORY_BUDGET_MB);
        }
        settings.performance.worker_threads = settings
            .performance
            .worker_threads
            .clamp(MIN_WORKER_THREADS, MAX_WORKER_THREADS);
        settings.performance.thumbnail_db_size = settings
            .performance
            .thumbnail_db_size
            .clamp(MIN_THUMBNAIL_DB_SIZE, MAX_THUMBNAIL_DB_SIZE);
        settings.performance.thumbnail_quality = settings.performance.thumbnail_quality.clamp(MIN_QUALITY, MAX_QUALITY);
        settings.performance.batch_commit_size = settings
            .performance
            .batch_commit_size
            .clamp(MIN_BATCH_COMMIT_SIZE, MAX_BATCH_COMMIT_SIZE);

        if !settings.performance.thumbnail_format.eq_ignore_ascii_case("jpeg")
            && !settings.performance.thumbnail_format.eq_ignore_ascii_case("webp")
        {
            settings.performance.thumbnail_format = DEFAULT_THUMBNAIL_FORMAT.to_string();
        }

        let algo_lower = settings.performance.scaling_algorithm.to_lowercase();
        if !matches!(
            algo_lower.as_str(),
            "catmullrom" | "bilinear" | "triangle" | "lanczos" | "lanczos3" | "nearest"
        ) {
            settings.performance.scaling_algorithm = DEFAULT_SCALING_ALGORITHM.to_string();
        }

        if !settings.performance.video_engine.eq_ignore_ascii_case("mpv")
            && !settings.performance.video_engine.eq_ignore_ascii_case("ffmpeg")
        {
            settings.performance.video_engine = DEFAULT_VIDEO_ENGINE.to_string();
        }

        settings.performance.video_offset_percent = settings
            .performance
            .video_offset_percent
            .clamp(MIN_VIDEO_OFFSET_PERCENT, MAX_VIDEO_OFFSET_PERCENT);
        settings.performance.short_video_threshold_secs = settings
            .performance
            .short_video_threshold_secs
            .clamp(MIN_SHORT_VIDEO_THRESHOLD_SECS, MAX_SHORT_VIDEO_THRESHOLD_SECS);
        settings.performance.preview_frame_count = settings
            .performance
            .preview_frame_count
            .clamp(MIN_PREVIEW_FRAME_COUNT, MAX_PREVIEW_FRAME_COUNT);

        if !settings.performance.preview_format.eq_ignore_ascii_case("jpeg")
            && !settings.performance.preview_format.eq_ignore_ascii_case("webp")
        {
            settings.performance.preview_format = DEFAULT_PREVIEW_FORMAT.to_string();
        }
        settings.performance.preview_quality = settings.performance.preview_quality.clamp(MIN_QUALITY, MAX_QUALITY);

        // Media Type Filter sanitization
        let m_lower = settings.view.media_type_filter.to_lowercase();
        if !matches!(
            m_lower.as_str(),
            "videos" | "video" | "images" | "image" | "all" | "both" | "videos & images" | "videos and images"
        ) {
            settings.view.media_type_filter = DEFAULT_MEDIA_TYPE_FILTER.to_string();
        }

        // Viewer Sanitization
        let bg_mode_lower = settings.viewer.background_mode.to_lowercase();
        if !matches!(
            bg_mode_lower.as_str(),
            "dark" | "deep black" | "black" | "transparent checkerboard" | "checkerboard"
        ) {
            settings.viewer.background_mode = DEFAULT_VIEWER_BACKGROUND_MODE.to_string();
        }
        if !super::schema::VIEWER_TAB_CLOSE_BUTTON_MODES.contains(&settings.viewer.tabs.close_buttons.as_str()) {
            super::schema::DEFAULT_VIEWER_TAB_CLOSE_BUTTONS.clone_into(&mut settings.viewer.tabs.close_buttons);
        }
        settings.viewer.system.sanitize();

        // Fullscreen Sanitization
        settings.fullscreen.specific_monitor = settings.fullscreen.specific_monitor.trim().to_string();
        let fb_lower = settings.fullscreen.fallback_target.to_lowercase();
        if fb_lower != "same" && fb_lower != "different" {
            settings.fullscreen.fallback_target = DEFAULT_FULLSCREEN_FALLBACK_TARGET.to_string();
        }
        Self::sanitize_fullscreen_extras(&mut settings.fullscreen);

        // Tag Settings Sanitization (including Tag History limits and height)
        settings.tags.max_history_tags = settings
            .tags
            .max_history_tags
            .clamp(MIN_MAX_HISTORY_TAGS, MAX_MAX_HISTORY_TAGS);
        settings.tags.history_tag_ids.truncate(settings.tags.max_history_tags);

        settings.tags.history_height = settings
            .tags
            .history_height
            .clamp(MIN_TAG_HISTORY_HEIGHT, MAX_TAG_HISTORY_HEIGHT);

        // Sanitize all 13 view column widths
        settings.view.col_filename_width = settings.view.col_filename_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        if settings.view.col_path_width == 0.0 {
            settings.view.col_path_width = DEFAULT_COL_PATH_WIDTH;
        } else {
            settings.view.col_path_width = settings.view.col_path_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        }
        settings.view.col_modified_date_width = settings
            .view
            .col_modified_date_width
            .clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        settings.view.col_created_date_width = settings.view.col_created_date_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        settings.view.col_size_width = settings.view.col_size_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        settings.view.col_rating_width = settings.view.col_rating_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        settings.view.col_tags_width = settings.view.col_tags_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        settings.view.col_width_width = settings.view.col_width_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        settings.view.col_height_width = settings.view.col_height_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        settings.view.col_ar_width = settings.view.col_ar_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        settings.view.col_duration_width = settings.view.col_duration_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        settings.view.col_format_width = settings.view.col_format_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        if settings.view.col_flags_width == 0.0 {
            settings.view.col_flags_width = DEFAULT_COL_FLAGS_WIDTH;
        } else {
            settings.view.col_flags_width = settings.view.col_flags_width.clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        }

        // The sort order: known columns once, at most four levels, the first one repeated for older versions.
        let sort_keys = super::sort_keys::sort_keys_of(&settings.view);
        super::sort_keys::store_sort_keys(&mut settings.view, &sort_keys);

        // Every table column exactly once (an older file has no order, a hand-edited one may have anything).
        settings.view.table_column_order = super::table_columns::sanitize(&settings.view.table_column_order);
        settings.view.table_hidden_columns = super::table_columns::sanitize_hidden(&settings.view.table_hidden_columns);

        // Sanitize sidebar widths
        settings.view.sidebar_left_width = settings
            .view
            .sidebar_left_width
            .clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
        settings.view.sidebar_right_width = settings
            .view
            .sidebar_right_width
            .clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);

        // Sanitize Left Sidebar Panel Tabs configuration
        let valid_tabs = DEFAULT_LEFT_SIDEBAR_PANEL_TABS;
        settings
            .view
            .left_sidebar_panel_tabs
            .retain(|t| valid_tabs.contains(&t.as_str()));
        if settings.view.left_sidebar_panel_tabs.is_empty() {
            settings.view.left_sidebar_panel_tabs = valid_tabs.iter().map(std::string::ToString::to_string).collect();
        }
        for &tab in valid_tabs {
            if !settings.view.left_sidebar_panel_tabs.iter().any(|t| t == tab) {
                settings.view.left_sidebar_panel_tabs.push(tab.to_string());
            }
        }
        if !settings
            .view
            .left_sidebar_panel_tabs
            .contains(&settings.view.left_sidebar_active_panel_tab)
        {
            settings.view.left_sidebar_active_panel_tab = DEFAULT_LEFT_SIDEBAR_ACTIVE_PANEL_TAB.to_string();
        }

        // Sanitize window geometry: enforce sane limits while strictly preserving maximization
        if settings.window.width < MIN_WINDOW_WIDTH {
            settings.window.width = DEFAULT_WINDOW_WIDTH;
        }
        if settings.window.height < MIN_WINDOW_HEIGHT {
            settings.window.height = DEFAULT_WINDOW_HEIGHT;
        }
        let (max_w, max_h) = (settings.window.maximized_width, settings.window.maximized_height);
        if !(MIN_WINDOW_WIDTH..=MAX_MAXIMIZED_WINDOW_SIZE).contains(&max_w)
            || !(MIN_WINDOW_HEIGHT..=MAX_MAXIMIZED_WINDOW_SIZE).contains(&max_h)
        {
            settings.window.maximized_width = 0;
            settings.window.maximized_height = 0;
        }
        if let Some(x) = settings.window.x
            && !(0..=10_000).contains(&x)
        {
            settings.window.x = None;
        }
        if let Some(y) = settings.window.y
            && !(0..=10_000).contains(&y)
        {
            settings.window.y = None;
        }
    }

    /// Action bar, sound and background of the fullscreen: a hand-edited file can never leave an unknown mode or color.
    fn sanitize_fullscreen_extras(fullscreen: &mut FullscreenSettings) {
        let bar = &mut fullscreen.media_bar;
        bar.reveal_distance_px = bar.reveal_distance_px.clamp(
            MIN_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX,
            MAX_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX,
        );

        let primary = &mut fullscreen.primary_bar;
        primary.reveal_distance_px = primary.reveal_distance_px.clamp(
            MIN_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX,
            MAX_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX,
        );
        primary.idle_cursor_ms = primary
            .idle_cursor_ms
            .clamp(MIN_FULLSCREEN_IDLE_CURSOR_MS, MAX_FULLSCREEN_IDLE_CURSOR_MS);

        let follows = fullscreen.sound.follows.trim().to_lowercase();
        fullscreen.sound.follows = if matches!(follows.as_str(), "first" | "newest" | "selected" | "nobody") {
            follows
        } else {
            DEFAULT_FULLSCREEN_SOUND_FOLLOWS.to_string()
        };

        let selection = &mut fullscreen.selection;
        selection.brighten = known_level(
            &selection.brighten,
            &MULTIVIEW_FOCUS_BRIGHTEN_LEVELS,
            DEFAULT_FULLSCREEN_SELECTION_BRIGHTEN,
        );
        selection.corner_marks = known_level(
            &selection.corner_marks,
            &MULTIVIEW_FOCUS_CORNER_LEVELS,
            DEFAULT_FULLSCREEN_SELECTION_CORNER_MARKS,
        );

        let source = fullscreen.background.source.trim().to_lowercase();
        fullscreen.background.source = if matches!(source.as_str(), "theme" | "viewer" | "custom") {
            source
        } else {
            DEFAULT_FULLSCREEN_BACKGROUND_SOURCE.to_string()
        };
        fullscreen.background.color = hex_color::parse_rgb(&fullscreen.background.color).map_or_else(
            || DEFAULT_FULLSCREEN_BACKGROUND_COLOR.to_string(),
            hex_color::format_rgb,
        );

        let zoom = &mut fullscreen.zoom;
        zoom.step_percent = zoom
            .step_percent
            .clamp(MIN_FULLSCREEN_ZOOM_STEP_PERCENT, MAX_FULLSCREEN_ZOOM_STEP_PERCENT);
        zoom.max_percent = zoom
            .max_percent
            .clamp(MIN_FULLSCREEN_ZOOM_MAX_PERCENT, MAX_FULLSCREEN_ZOOM_MAX_PERCENT);
        zoom.out_percent = zoom
            .out_percent
            .clamp(MIN_FULLSCREEN_ZOOM_OUT_PERCENT, MAX_FULLSCREEN_ZOOM_OUT_PERCENT);
        zoom.minimap_secs = zoom
            .minimap_secs
            .clamp(MIN_FULLSCREEN_ZOOM_MINIMAP_SECS, MAX_FULLSCREEN_ZOOM_MINIMAP_SECS);
        let corner = zoom.minimap_position.trim().to_lowercase();
        zoom.minimap_position = if matches!(corner.as_str(), "bottom_left" | "bottom_right") {
            corner
        } else {
            DEFAULT_FULLSCREEN_ZOOM_MINIMAP_POSITION.to_string()
        };
        let resample = zoom.resample.trim().to_lowercase();
        zoom.resample = if matches!(resample.as_str(), "lanczos3" | "catmull_rom" | "bilinear" | "nearest") {
            resample
        } else {
            DEFAULT_FULLSCREEN_ZOOM_RESAMPLE.to_string()
        };

        let player = &mut fullscreen.player;
        let style = player.bar_style.trim().to_lowercase();
        player.bar_style = if matches!(style.as_str(), "bar" | "pill") {
            style
        } else {
            DEFAULT_FULLSCREEN_PLAYER_BAR_STYLE.to_string()
        };
        player.bar_opacity_percent = player.bar_opacity_percent.clamp(
            MIN_FULLSCREEN_PLAYER_BAR_OPACITY_PERCENT,
            MAX_FULLSCREEN_PLAYER_BAR_OPACITY_PERCENT,
        );
        player.bar_height_px = player
            .bar_height_px
            .clamp(MIN_FULLSCREEN_PLAYER_BAR_HEIGHT_PX, MAX_FULLSCREEN_PLAYER_BAR_HEIGHT_PX);
        let reveal = player.reveal.trim().to_lowercase();
        player.reveal = if matches!(reveal.as_str(), "bottom" | "anywhere") {
            reveal
        } else {
            DEFAULT_FULLSCREEN_PLAYER_BAR_REVEAL.to_string()
        };
        let seek = player.seek.trim().to_lowercase();
        player.seek = if matches!(seek.as_str(), "exact" | "osc" | "keyframes" | "mpv") {
            seek
        } else {
            DEFAULT_FULLSCREEN_PLAYER_SEEK.to_string()
        };
        let normalize = player.normalize.trim().to_lowercase();
        player.normalize = if matches!(
            normalize.as_str(),
            "off" | "loudness" | "dynamic" | "speech" | "compressor"
        ) {
            normalize
        } else {
            DEFAULT_FULLSCREEN_PLAYER_NORMALIZE.to_string()
        };
    }
}

/// `value` when it names one of `levels` (trimmed, any case), else `default`.
fn known_level<T>(value: &str, levels: &[(&str, T)], default: &str) -> String {
    let value = value.trim().to_lowercase();
    if levels.iter().any(|(name, _)| *name == value) {
        value
    } else {
        default.to_string()
    }
}

#[cfg(test)]
mod selection_tests {
    use super::*;

    #[test]
    fn unknown_selection_levels_fall_back_to_the_default_and_known_ones_are_normalized() {
        assert_eq!(
            known_level(" Strong ", &MULTIVIEW_FOCUS_BRIGHTEN_LEVELS, "medium"),
            "strong"
        );
        assert_eq!(
            known_level("blinding", &MULTIVIEW_FOCUS_BRIGHTEN_LEVELS, "medium"),
            "medium"
        );
        assert_eq!(known_level("long", &MULTIVIEW_FOCUS_CORNER_LEVELS, "medium"), "long");
        assert_eq!(
            known_level("off", &MULTIVIEW_FOCUS_CORNER_LEVELS, "medium"),
            "medium",
            "the marks cannot be switched off"
        );
    }
}

#[cfg(test)]
mod added_settings_tests {
    use super::*;
    use crate::settings::schema::DEFAULT_HOLD_TO_CONFIRM_MS;

    #[test]
    fn a_file_without_the_hold_duration_gets_the_default_and_a_long_one_is_capped() {
        let old: AppSettings = serde_json::from_str(r#"{"general": {"confirm_open_file_count": 7}}"#).unwrap();
        assert_eq!(old.general.hold_to_confirm_ms, DEFAULT_HOLD_TO_CONFIRM_MS);
        assert_eq!(old.general.confirm_open_file_count, 7);

        let mut long: AppSettings = serde_json::from_str(r#"{"general": {"hold_to_confirm_ms": 60000}}"#).unwrap();
        SettingsStore::validate_and_sanitize(&mut long);
        assert_eq!(long.general.hold_to_confirm_ms, MAX_HOLD_TO_CONFIRM_MS);

        let mut off: AppSettings = serde_json::from_str(r#"{"general": {"hold_to_confirm_ms": 0}}"#).unwrap();
        SettingsStore::validate_and_sanitize(&mut off);
        assert_eq!(off.general.hold_to_confirm_ms, 0, "0 = a click is enough");
    }

    #[test]
    fn the_video_control_bar_settings_are_additive_and_kept_in_range() {
        let old: AppSettings = serde_json::from_str(r#"{"fullscreen": {"zoom": {"step_percent": 20}}}"#).unwrap();
        assert_eq!(
            old.fullscreen.player,
            crate::settings::schema::FullscreenPlayerSettings::default()
        );
        assert_eq!(old.fullscreen.zoom.step_percent, 20);
        assert_eq!(old.fullscreen.player.bar_style, "bar");
        assert_eq!(old.fullscreen.player.bar_opacity_percent, 70);
        assert_eq!(old.fullscreen.player.bar_height_px, 30);
        assert_eq!(old.fullscreen.player.reveal, "bottom");
        assert!(old.fullscreen.player.fade);
        assert!(!old.fullscreen.player.show_ms);
        assert_eq!(old.fullscreen.player.seek, "exact");

        let mut odd: AppSettings = serde_json::from_str(
            r#"{"fullscreen": {"player": {"bar_style": " PILL ", "bar_opacity_percent": 3, "bar_height_px": 500, "reveal": "nowhere", "seek": "Keyframes"}}}"#,
        )
        .unwrap();
        SettingsStore::validate_and_sanitize(&mut odd);
        let player = &odd.fullscreen.player;
        assert_eq!(player.bar_style, "pill");
        assert_eq!(player.bar_opacity_percent, MIN_FULLSCREEN_PLAYER_BAR_OPACITY_PERCENT);
        assert_eq!(player.bar_height_px, MAX_FULLSCREEN_PLAYER_BAR_HEIGHT_PX);
        assert_eq!(player.reveal, "bottom");
        assert_eq!(player.seek, "keyframes");
        let mut unknown: AppSettings = serde_json::from_str(r#"{"fullscreen": {"player": {"seek": "warp"}}}"#).unwrap();
        SettingsStore::validate_and_sanitize(&mut unknown);
        assert_eq!(unknown.fullscreen.player.seek, "exact");
        // Added in 0.6.12: an old file has no normalization (off), an unknown one is off, a known one stays.
        assert_eq!(unknown.fullscreen.player.normalize, "off");
        let mut loud: AppSettings =
            serde_json::from_str(r#"{"fullscreen": {"player": {"normalize": " Speech "}}}"#).unwrap();
        SettingsStore::validate_and_sanitize(&mut loud);
        assert_eq!(loud.fullscreen.player.normalize, "speech");
        let mut odd: AppSettings = serde_json::from_str(r#"{"fullscreen": {"player": {"normalize": "max"}}}"#).unwrap();
        SettingsStore::validate_and_sanitize(&mut odd);
        assert_eq!(odd.fullscreen.player.normalize, "off");
    }

    #[test]
    fn the_jump_lengths_of_the_video_keys_are_additive_and_kept_in_range() {
        let old: AppSettings = serde_json::from_str(r#"{"viewer": {"videos": {"open_in_tab": false}}}"#).unwrap();
        assert_eq!(old.viewer.videos.jump_secs, 5);
        assert_eq!(old.viewer.videos.jump_long_secs, 60);
        assert!(!old.viewer.videos.open_in_tab);
        let mut odd: AppSettings =
            serde_json::from_str(r#"{"viewer": {"videos": {"jump_secs": 0, "jump_long_secs": 99999}}}"#).unwrap();
        SettingsStore::validate_and_sanitize(&mut odd);
        assert_eq!(odd.viewer.videos.jump_secs, MIN_VIEWER_VIDEO_JUMP_SECS);
        assert_eq!(odd.viewer.videos.jump_long_secs, MAX_VIEWER_VIDEO_JUMP_SECS);
    }

    #[test]
    fn hotkeys_are_additive_and_a_hand_edited_entry_never_breaks_loading() {
        let old: AppSettings = serde_json::from_str(r#"{"view": {"is_table_view": true}}"#).unwrap();
        assert!(old.hotkeys.is_empty());
        assert_eq!(
            old.view.hotkeys_page,
            crate::settings::schema::HotkeysPageState::default()
        );
        assert!(old.view.is_table_view);

        let edited: AppSettings = serde_json::from_str(
            r#"{"hotkeys": {"tab.save": ["F9"], "tab.undo": "Ctrl+Z", "x": 3},
                "view": {"hotkeys_page": {"filter": "f2", "only_changed": true, "collapsed_areas": ["player"]}}}"#,
        )
        .unwrap();
        assert_eq!(edited.hotkeys.len(), 3, "kept as values; the app repairs them");
        assert_eq!(edited.view.hotkeys_page.filter, "f2");
        assert_eq!(edited.view.hotkeys_page.collapsed_areas, vec!["player".to_owned()]);
    }
}
