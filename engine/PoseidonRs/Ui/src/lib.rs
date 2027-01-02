//! UI layout and widget leaf math for the Poseidon engine. See `engine/PoseidonRs/STEP5.md`.
//!
//! Windowing, drawing, and input state stay in C++ until later rounds.

pub mod aspect_ratio;
pub mod config;
pub mod layout;
pub mod scroll_list;
pub mod text;
pub mod widgets;

pub use aspect_ratio::{
    apply_centered_ui_band, build_settings_for_ratio, infer_preset_from_settings,
    lateral_pillarbox_width, matches_preset, ratio_for_clamp, ratio_from_dimensions, resolve_live,
    resolve_policy, resolve_settings, sanitize_ratio, suggest_dimensions, AspectSettings,
    DisplayStyle, LiveControls, PolicyInput, PolicyResult, Preset, UltrawideClamp, K_BASE_LEFT_FOV,
    K_BASE_RATIO, K_BASE_TOP_FOV, K_MODERN_FULL_WIDTH_UI_MAX_RATIO,
    K_MODERN_FULL_WIDTH_UI_TOLERANCE, K_PRESET_TOLERANCE,
};
pub use config::{
    apply_display_startup_overrides, apply_graphics_preset_to_tiers,
    build_display_startup_overrides, clamp_audio_volume, clamp_preferred_view_distance,
    context_controls_prefix, derive_graphics_preset_from_tiers, derive_view_distances,
    effective_view, graphics_fps_cap_for_refresh_rate, graphics_object_lod_tier_to_bias,
    graphics_terrain_grid_for_tier, graphics_vsync_to_interval, has_any_modifier,
    is_display_windowed_size, is_gamepad_code, is_kbm_code, migrate_graphics_config,
    migrate_legacy_display_style, migrate_mouse_sensitivity, normalize_audio_volumes,
    normalize_display_monitor_and_mode, normalize_display_refresh_and_aspect,
    normalize_display_resolution, normalize_gamepad_config, normalize_graphics_config,
    normalize_modifier_list, normalize_mouse_config, pick_graphics_preset_from_ram,
    resolve_view_distances, should_seed_context_defaults, DisplayStartupOverrideRequest,
    DisplayStartupOverrides, GraphicsConfigFields, MouseConfigTuning, ViewDistanceLimits,
    ViewDistances, ASPECT_PRESET_AUTO, DISPLAY_STYLE_COUNT, DISPLAY_STYLE_LEGACY,
    DISPLAY_STYLE_MODERN, DISPLAY_WINDOWED_SIZES, DISPLAY_WINDOW_MODE_BORDERLESS,
    DISPLAY_WINDOW_MODE_FULLSCREEN, DISPLAY_WINDOW_MODE_WINDOWED, GRAPHICS_CONFIG_VERSION,
    GRAPHICS_PRESET_CUSTOM, GRAPHICS_PRESET_HIGH, GRAPHICS_PRESET_LOW, GRAPHICS_PRESET_MEDIUM,
    GRAPHICS_PRESET_ULTRA, GRAPHICS_TIER_EXTREME, GRAPHICS_TIER_HIGH, GRAPHICS_TIER_LOW,
    GRAPHICS_TIER_MEDIUM, GRAPHICS_TIER_OFF, GRAPHICS_TIER_ULTRA, GRAPHICS_VSYNC_ADAPTIVE,
    GRAPHICS_VSYNC_OFF, GRAPHICS_VSYNC_ON, INPUT_DEVICE_KEYBOARD, INPUT_DEVICE_MASK,
    INPUT_DEVICE_MOUSE, INPUT_DEVICE_STICK, INPUT_DEVICE_STICK_AXIS, INPUT_DEVICE_STICK_POV,
    K_CONTEXT_CONTROLS_VERSION, K_DEFAULT_VIEW_DISTANCE, K_MAX_DEADZONE, K_MAX_LOOK_SENS,
    K_MAX_VIEW_DISTANCE, K_MIN_DEADZONE, K_MIN_LOOK_SENS, K_MIN_VIEW_DISTANCE,
    ULTRAWIDE_CLAMP_16X9, ULTRAWIDE_CLAMP_21X9, ULTRAWIDE_CLAMP_COUNT, ULTRAWIDE_CLAMP_OFF,
};
pub use layout::{
    calculate_main_menu_mods_placement, center_ratio_rect, logical_2d_rect, parse_rect_kind,
    physical_viewport_rect, rect_kind_name, resolve_rect, MainMenuControlRect,
    MainMenuModsPlacement, PresentationRect, RectKind, K_RATIO_16X9, K_RATIO_21X9, K_RATIO_4X3,
};
pub use scroll_list::{
    can_row_adjust_value, can_row_invoke_action, can_row_open_binding, can_row_receive_focus,
    format_cell, format_marquee, format_truncated, marquee_offset, slot_for_control_idc,
    utf8_length, RowKind, K_MARQUEE_SEP_LEN, K_PAUSE_MS, K_SCROLL_PERIOD_MS, K_VISIBLE_SLOTS,
};
pub use text::{
    autocomplete_is_part_of_word, autocomplete_typed_word_start, autocomplete_word_filter,
    compute_wrap_breaks, count_printf_conversions, ensure_trailing_slash, format_group_unit_label,
    format_starts_with_placeholder, get_directory_path_len, is_mission_relative_asset_path,
    is_posix_locale_alias_match, is_stringtable_token_char, is_supported_language_alias_match,
    is_wrap_whitespace, normalize_mission_relative_path, parse_codepage, trailing_slash_byte,
    utf8_codepoint_bytes, CODEPAGE_CP1250, CODEPAGE_CP1251, CODEPAGE_CP1252, CODEPAGE_UTF8,
};
pub use widgets::{
    advance_meter_bar, cpp_clamp, meter_bar_geom, progress_fill_rect, progress_percent,
};
