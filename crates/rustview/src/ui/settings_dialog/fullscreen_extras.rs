//! The media bar, sound and background settings of Settings > Multiview: filled into the dialog and read back on save.

use crate::ui::SettingsWindow;
use rustview_core::settings::schema::{
    DEFAULT_FULLSCREEN_BACKGROUND_COLOR, DEFAULT_FULLSCREEN_ZOOM_MAX_PERCENT, DEFAULT_FULLSCREEN_ZOOM_MINIMAP_SECS,
    DEFAULT_FULLSCREEN_ZOOM_OUT_PERCENT, DEFAULT_FULLSCREEN_ZOOM_STEP_PERCENT, FullscreenSettings,
    MAX_FULLSCREEN_IDLE_CURSOR_MS, MAX_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX, MAX_FULLSCREEN_ZOOM_MAX_PERCENT,
    MAX_FULLSCREEN_ZOOM_MINIMAP_SECS, MAX_FULLSCREEN_ZOOM_OUT_PERCENT, MAX_FULLSCREEN_ZOOM_STEP_PERCENT,
    MIN_FULLSCREEN_IDLE_CURSOR_MS, MIN_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX, MIN_FULLSCREEN_ZOOM_MAX_PERCENT,
    MIN_FULLSCREEN_ZOOM_MINIMAP_SECS, MIN_FULLSCREEN_ZOOM_OUT_PERCENT, MIN_FULLSCREEN_ZOOM_STEP_PERCENT,
};
use rustview_core::util::cast::{Az, FloatToInt, SaturatingAs};
use rustview_core::util::hex_color;
use slint::Color;

/// Action bar, sound and background of the fullscreen.
pub(super) fn populate(window: &SettingsWindow, fullscreen: &FullscreenSettings) {
    let bar = &fullscreen.media_bar;
    window.set_fullscreen_media_bar_enabled(bar.enabled);
    window.set_fullscreen_media_bar_show_mute(bar.show_mute);
    window.set_fullscreen_media_bar_show_sticky(bar.show_sticky);
    window.set_fullscreen_media_bar_show_duplicate(bar.show_duplicate);
    window.set_fullscreen_media_bar_show_open_as_tab(bar.show_open_as_tab);
    window.set_fullscreen_media_bar_show_open_with(bar.show_open_with);
    window.set_fullscreen_media_bar_show_zoom(bar.show_zoom);
    window.set_fullscreen_media_bar_show_crop(bar.show_crop);
    window.set_fullscreen_media_bar_show_delete(bar.show_delete);
    window.set_fullscreen_media_bar_show_remove(bar.show_remove);
    window.set_fullscreen_media_bar_reveal_distance_px(bar.reveal_distance_px.saturating_as::<i32>());

    let primary = &fullscreen.primary_bar;
    window.set_fullscreen_primary_bar_enabled(primary.enabled);
    window.set_fullscreen_primary_bar_show_send_to_tab(primary.show_send_to_tab);
    window.set_fullscreen_primary_bar_show_close(primary.show_close);
    window.set_fullscreen_primary_bar_show_mute_all(primary.show_mute_all);
    window.set_fullscreen_primary_bar_show_play_pause_all(primary.show_play_pause_all);
    window.set_fullscreen_primary_bar_show_reset_layout(primary.show_reset_layout);
    window.set_fullscreen_primary_bar_show_hide_cursor(primary.show_hide_cursor);
    window.set_fullscreen_primary_bar_show_pin(primary.show_pin);
    window.set_fullscreen_primary_bar_reveal_distance_px(primary.reveal_distance_px.saturating_as::<i32>());
    window.set_fullscreen_hide_idle_cursor(primary.hide_idle_cursor);
    window.set_fullscreen_idle_cursor_secs((primary.idle_cursor_ms.az::<f32>() / 1000.0).round().to_int::<i32>());

    let zoom = &fullscreen.zoom;
    window.set_fullscreen_zoom_step_percent(zoom.step_percent.saturating_as::<i32>());
    window.set_fullscreen_zoom_max_percent(zoom.max_percent.saturating_as::<i32>());
    window.set_fullscreen_zoom_out_percent(zoom.out_percent.saturating_as::<i32>());
    window.set_fullscreen_zoom_minimap_secs(zoom.minimap_secs.saturating_as::<i32>());
    window.set_fullscreen_zoom_smooth(zoom.smooth);
    window.set_fullscreen_zoom_minimap_idx(i32::from(zoom.minimap_position == "bottom_right"));
    window.set_fullscreen_zoom_minimap_always(zoom.minimap_always);
    window.set_fullscreen_zoom_resample_idx(match zoom.resample.as_str() {
        "catmull_rom" => 1,
        "bilinear" => 2,
        "nearest" => 3,
        _ => 0,
    });

    let sound = &fullscreen.sound;
    window.set_fullscreen_sound_auto_control(sound.auto_control);
    window.set_fullscreen_sound_follows_idx(match sound.follows.as_str() {
        "newest" => 1,
        "selected" => 2,
        "nobody" => 3,
        _ => 0,
    });
    window.set_fullscreen_sound_hand_over(sound.hand_over);
    window.set_fullscreen_rating_show_feedback(fullscreen.rating.show_feedback);
    window.set_fullscreen_rating_keys(crate::ui::hotkeys::rating_keys_text().into());
    super::selected_medium::populate(window, fullscreen);
    super::player_bar::populate(window, &fullscreen.player);

    window.set_fullscreen_background_source_idx(match fullscreen.background.source.as_str() {
        "viewer" => 1,
        "custom" => 2,
        _ => 0,
    });
    let [r, g, b] = hex_color::parse_rgb(&fullscreen.background.color)
        .or_else(|| hex_color::parse_rgb(DEFAULT_FULLSCREEN_BACKGROUND_COLOR))
        .unwrap_or([0x11, 0x11, 0x1b]);
    window.set_fullscreen_background_color(Color::from_rgb_u8(r, g, b));
}

pub(super) fn save(window: &SettingsWindow, fullscreen: &mut FullscreenSettings) {
    let bar = &mut fullscreen.media_bar;
    bar.enabled = window.get_fullscreen_media_bar_enabled();
    bar.show_mute = window.get_fullscreen_media_bar_show_mute();
    bar.show_sticky = window.get_fullscreen_media_bar_show_sticky();
    bar.show_duplicate = window.get_fullscreen_media_bar_show_duplicate();
    bar.show_open_as_tab = window.get_fullscreen_media_bar_show_open_as_tab();
    bar.show_open_with = window.get_fullscreen_media_bar_show_open_with();
    bar.show_zoom = window.get_fullscreen_media_bar_show_zoom();
    bar.show_crop = window.get_fullscreen_media_bar_show_crop();
    bar.show_delete = window.get_fullscreen_media_bar_show_delete();
    bar.show_remove = window.get_fullscreen_media_bar_show_remove();
    bar.reveal_distance_px = u32::try_from(window.get_fullscreen_media_bar_reveal_distance_px())
        .unwrap_or(0)
        .clamp(
            MIN_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX,
            MAX_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX,
        );

    let primary = &mut fullscreen.primary_bar;
    primary.enabled = window.get_fullscreen_primary_bar_enabled();
    primary.show_send_to_tab = window.get_fullscreen_primary_bar_show_send_to_tab();
    primary.show_close = window.get_fullscreen_primary_bar_show_close();
    primary.show_mute_all = window.get_fullscreen_primary_bar_show_mute_all();
    primary.show_play_pause_all = window.get_fullscreen_primary_bar_show_play_pause_all();
    primary.show_reset_layout = window.get_fullscreen_primary_bar_show_reset_layout();
    primary.show_hide_cursor = window.get_fullscreen_primary_bar_show_hide_cursor();
    primary.show_pin = window.get_fullscreen_primary_bar_show_pin();
    primary.reveal_distance_px = u32::try_from(window.get_fullscreen_primary_bar_reveal_distance_px())
        .unwrap_or(0)
        .clamp(
            MIN_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX,
            MAX_FULLSCREEN_MEDIA_BAR_REVEAL_DISTANCE_PX,
        );
    primary.hide_idle_cursor = window.get_fullscreen_hide_idle_cursor();
    let secs = u32::try_from(window.get_fullscreen_idle_cursor_secs()).unwrap_or(1);
    primary.idle_cursor_ms = (secs * 1000).clamp(MIN_FULLSCREEN_IDLE_CURSOR_MS, MAX_FULLSCREEN_IDLE_CURSOR_MS);

    let zoom = &mut fullscreen.zoom;
    zoom.step_percent = u32::try_from(window.get_fullscreen_zoom_step_percent())
        .unwrap_or(DEFAULT_FULLSCREEN_ZOOM_STEP_PERCENT)
        .clamp(MIN_FULLSCREEN_ZOOM_STEP_PERCENT, MAX_FULLSCREEN_ZOOM_STEP_PERCENT);
    zoom.max_percent = u32::try_from(window.get_fullscreen_zoom_max_percent())
        .unwrap_or(DEFAULT_FULLSCREEN_ZOOM_MAX_PERCENT)
        .clamp(MIN_FULLSCREEN_ZOOM_MAX_PERCENT, MAX_FULLSCREEN_ZOOM_MAX_PERCENT);
    zoom.out_percent = u32::try_from(window.get_fullscreen_zoom_out_percent())
        .unwrap_or(DEFAULT_FULLSCREEN_ZOOM_OUT_PERCENT)
        .clamp(MIN_FULLSCREEN_ZOOM_OUT_PERCENT, MAX_FULLSCREEN_ZOOM_OUT_PERCENT);
    zoom.minimap_secs = u32::try_from(window.get_fullscreen_zoom_minimap_secs())
        .unwrap_or(DEFAULT_FULLSCREEN_ZOOM_MINIMAP_SECS)
        .clamp(MIN_FULLSCREEN_ZOOM_MINIMAP_SECS, MAX_FULLSCREEN_ZOOM_MINIMAP_SECS);
    zoom.smooth = window.get_fullscreen_zoom_smooth();
    zoom.minimap_position = if window.get_fullscreen_zoom_minimap_idx() == 1 {
        "bottom_right"
    } else {
        "bottom_left"
    }
    .to_string();
    zoom.minimap_always = window.get_fullscreen_zoom_minimap_always();
    zoom.resample = match window.get_fullscreen_zoom_resample_idx() {
        1 => "catmull_rom",
        2 => "bilinear",
        3 => "nearest",
        _ => "lanczos3",
    }
    .to_string();

    let sound = &mut fullscreen.sound;
    sound.auto_control = window.get_fullscreen_sound_auto_control();
    sound.follows = match window.get_fullscreen_sound_follows_idx() {
        1 => "newest",
        2 => "selected",
        3 => "nobody",
        _ => "first",
    }
    .to_string();
    sound.hand_over = window.get_fullscreen_sound_hand_over();
    fullscreen.rating.show_feedback = window.get_fullscreen_rating_show_feedback();
    super::selected_medium::save(window, fullscreen);
    super::player_bar::save(window, &mut fullscreen.player);

    fullscreen.background.source = match window.get_fullscreen_background_source_idx() {
        1 => "viewer",
        2 => "custom",
        _ => "theme",
    }
    .to_string();
    let color = window.get_fullscreen_background_color();
    fullscreen.background.color = hex_color::format_rgb([color.red(), color.green(), color.blue()]);
}
