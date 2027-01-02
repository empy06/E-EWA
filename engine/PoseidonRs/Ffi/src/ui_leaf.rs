//! C interface to `poseidon_ui`.

use std::ffi::{c_char, c_void, CStr};

use poseidon_ui::{
    advance_meter_bar, apply_centered_ui_band, apply_display_startup_overrides,
    apply_graphics_preset_to_tiers, autocomplete_is_part_of_word, autocomplete_typed_word_start,
    autocomplete_word_filter, build_display_startup_overrides, build_settings_for_ratio,
    calculate_main_menu_mods_placement, can_row_adjust_value, can_row_invoke_action,
    can_row_open_binding, can_row_receive_focus, center_ratio_rect, clamp_preferred_view_distance,
    compute_wrap_breaks, context_controls_prefix, count_printf_conversions,
    derive_graphics_preset_from_tiers, derive_view_distances, effective_view,
    ensure_trailing_slash, format_cell, format_group_unit_label, format_marquee,
    format_starts_with_placeholder, format_truncated, get_directory_path_len,
    graphics_fps_cap_for_refresh_rate, graphics_object_lod_tier_to_bias,
    graphics_terrain_grid_for_tier, graphics_vsync_to_interval, has_any_modifier,
    infer_preset_from_settings, is_display_windowed_size, is_gamepad_code, is_kbm_code,
    is_mission_relative_asset_path, is_posix_locale_alias_match, is_stringtable_token_char,
    is_supported_language_alias_match, is_wrap_whitespace, lateral_pillarbox_width,
    logical_2d_rect, marquee_offset, matches_preset, meter_bar_geom, migrate_graphics_config,
    migrate_legacy_display_style, migrate_mouse_sensitivity, normalize_audio_volumes,
    normalize_display_monitor_and_mode, normalize_display_refresh_and_aspect,
    normalize_display_resolution, normalize_gamepad_config, normalize_graphics_config,
    normalize_mission_relative_path, normalize_modifier_list, normalize_mouse_config,
    parse_codepage, parse_rect_kind, pick_graphics_preset_from_ram, progress_fill_rect,
    progress_percent, ratio_for_clamp, ratio_from_dimensions, rect_kind_name, resolve_live,
    resolve_policy, resolve_rect, resolve_settings, resolve_view_distances, sanitize_ratio,
    should_seed_context_defaults, slot_for_control_idc, suggest_dimensions, trailing_slash_byte,
    utf8_codepoint_bytes, utf8_length, AspectSettings, DisplayStartupOverrideRequest,
    DisplayStartupOverrides, DisplayStyle, GraphicsConfigFields, LiveControls, MainMenuControlRect,
    MouseConfigTuning, PolicyInput, PolicyResult, PresentationRect, Preset, RectKind, RowKind,
    UltrawideClamp, ViewDistanceLimits, ViewDistances,
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseidonMainMenuControlRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub visible: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseidonMainMenuModsPlacement {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub right_align: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseidonPresentationRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl From<PoseidonMainMenuControlRect> for MainMenuControlRect {
    fn from(r: PoseidonMainMenuControlRect) -> Self {
        Self { x: r.x, y: r.y, w: r.w, h: r.h, visible: r.visible }
    }
}

impl From<PresentationRect> for PoseidonPresentationRect {
    fn from(r: PresentationRect) -> Self {
        Self { x: r.x, y: r.y, w: r.w, h: r.h }
    }
}

const NAME_PHYSICAL_VIEWPORT: &[u8] = b"PhysicalViewport\0";
const NAME_LOGICAL_2D_VIEWPORT: &[u8] = b"Logical2DViewport\0";
const NAME_SAFE_4X3: &[u8] = b"Safe4x3\0";
const NAME_SAFE_16X9: &[u8] = b"Safe16x9\0";
const NAME_SAFE_21X9: &[u8] = b"Safe21x9\0";
const NAME_HUD_SAFE_16X9: &[u8] = b"HudSafe16x9\0";
const NAME_HUD_SAFE_21X9: &[u8] = b"HudSafe21x9\0";
const NAME_TITLE_SAFE_16X9: &[u8] = b"TitleSafe16x9\0";

/// # Safety
/// `quit` must be readable (or null). `foreground` must be readable for `foreground_count`
/// elements when `foreground_count > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_calculate_main_menu_mods_placement(
    quit: *const PoseidonMainMenuControlRect,
    foreground: *const PoseidonMainMenuControlRect,
    foreground_count: usize,
) -> PoseidonMainMenuModsPlacement {
    if quit.is_null() {
        return PoseidonMainMenuModsPlacement::default();
    }
    // SAFETY: caller promises `quit` is valid when non-null.
    let q = MainMenuControlRect::from(unsafe { *quit });
    let fg: Vec<MainMenuControlRect> = if foreground.is_null() || foreground_count == 0 {
        Vec::new()
    } else {
        // SAFETY: caller promises `foreground` holds `foreground_count` readable elements.
        let slice = unsafe { std::slice::from_raw_parts(foreground, foreground_count) };
        slice.iter().copied().map(MainMenuControlRect::from).collect()
    };
    let res = calculate_main_menu_mods_placement(&q, &fg);
    PoseidonMainMenuModsPlacement {
        x: res.x,
        y: res.y,
        w: res.w,
        h: res.h,
        right_align: res.right_align,
    }
}

#[no_mangle]
pub extern "C" fn prs_ui_logical_2d_rect(
    top_left_x: f32,
    top_left_y: f32,
    bottom_right_x: f32,
    bottom_right_y: f32,
) -> PoseidonPresentationRect {
    logical_2d_rect(top_left_x, top_left_y, bottom_right_x, bottom_right_y).into()
}

#[no_mangle]
pub extern "C" fn prs_ui_center_ratio_rect(
    target_ratio: f32,
    viewport_width: i32,
    viewport_height: i32,
) -> PoseidonPresentationRect {
    center_ratio_rect(target_ratio, viewport_width, viewport_height).into()
}

#[no_mangle]
pub extern "C" fn prs_ui_resolve_rect(
    kind: i32,
    viewport_width: i32,
    viewport_height: i32,
    top_left_x: f32,
    top_left_y: f32,
    bottom_right_x: f32,
    bottom_right_y: f32,
) -> PoseidonPresentationRect {
    let k = RectKind::from_i32(kind).unwrap_or(RectKind::PhysicalViewport);
    resolve_rect(
        k,
        viewport_width,
        viewport_height,
        top_left_x,
        top_left_y,
        bottom_right_x,
        bottom_right_y,
    )
    .into()
}

#[no_mangle]
pub extern "C" fn prs_ui_rect_kind_name(kind: i32) -> *const c_char {
    let k = RectKind::from_i32(kind).unwrap_or(RectKind::PhysicalViewport);
    let bytes = match k {
        RectKind::PhysicalViewport => NAME_PHYSICAL_VIEWPORT,
        RectKind::Logical2DViewport => NAME_LOGICAL_2D_VIEWPORT,
        RectKind::Safe4x3 => NAME_SAFE_4X3,
        RectKind::Safe16x9 => NAME_SAFE_16X9,
        RectKind::Safe21x9 => NAME_SAFE_21X9,
        RectKind::HudSafe16x9 => NAME_HUD_SAFE_16X9,
        RectKind::HudSafe21x9 => NAME_HUD_SAFE_21X9,
        RectKind::TitleSafe16x9 => NAME_TITLE_SAFE_16X9,
    };
    debug_assert_eq!(&bytes[..bytes.len() - 1], rect_kind_name(k).as_bytes());
    bytes.as_ptr().cast::<c_char>()
}

/// # Safety
/// `name` must be a valid NUL-terminated C string (or null); `out_kind` must be writable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_parse_rect_kind(name: *const c_char, out_kind: *mut i32) -> bool {
    if name.is_null() {
        return false;
    }
    // SAFETY: caller promises `name` is a valid NUL-terminated C string.
    let bytes = unsafe { CStr::from_ptr(name) }.to_bytes();
    let Ok(s) = std::str::from_utf8(bytes) else {
        return false;
    };
    if let Some(kind) = parse_rect_kind(s) {
        if !out_kind.is_null() {
            // SAFETY: caller promises `out_kind` is writable when non-null.
            unsafe { *out_kind = kind as i32 };
        }
        true
    } else {
        false
    }
}

#[no_mangle]
pub extern "C" fn prs_ui_progress_fill_rect(
    track_x: f32,
    track_y: f32,
    track_w: f32,
    track_h: f32,
    fraction01: f32,
) -> PoseidonPresentationRect {
    let (x, y, w, h) = progress_fill_rect(track_x, track_y, track_w, track_h, fraction01);
    PoseidonPresentationRect { x, y, w, h }
}

#[no_mangle]
pub extern "C" fn prs_ui_progress_percent(fraction01: f32) -> i32 {
    progress_percent(fraction01)
}

/// # Safety
/// `level` and `peak` must be writable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_advance_meter_bar(target01: f32, level: *mut f32, peak: *mut f32) {
    if level.is_null() || peak.is_null() {
        return;
    }
    // SAFETY: caller promises `level` and `peak` are valid readable/writable floats.
    let (lvl, pk) = unsafe { (*level, *peak) };
    let (new_lvl, new_pk) = advance_meter_bar(target01, lvl, pk);
    // SAFETY: caller promises `level` and `peak` are valid writable floats.
    unsafe {
        *level = new_lvl;
        *peak = new_pk;
    }
}

/// # Safety
/// `out_fill_w` and `out_peak_x` must be writable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_meter_bar_geom(
    track_x: f32,
    track_w: f32,
    peak_w: f32,
    level01: f32,
    peak01: f32,
    out_fill_w: *mut f32,
    out_peak_x: *mut f32,
) {
    let (fill_w, peak_x) = meter_bar_geom(track_x, track_w, peak_w, level01, peak01);
    if !out_fill_w.is_null() {
        // SAFETY: caller promises `out_fill_w` is writable when non-null.
        unsafe { *out_fill_w = fill_w };
    }
    if !out_peak_x.is_null() {
        // SAFETY: caller promises `out_peak_x` is writable when non-null.
        unsafe { *out_peak_x = peak_x };
    }
}

pub type PoseidonWrapMeasureFn =
    Option<unsafe extern "C" fn(text: *const c_char, len: usize, user_data: *mut c_void) -> f32>;

pub type PoseidonWrapPushBreakFn =
    Option<unsafe extern "C" fn(offset: i32, user_data: *mut c_void)>;

/// # Safety
/// `text` must be readable for `len` bytes when `len > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_ui_utf8_codepoint_bytes(text: *const c_char, len: usize) -> i32 {
    if text.is_null() || len == 0 {
        return 0;
    }
    // SAFETY: caller promises `text` holds `len` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), len) };
    utf8_codepoint_bytes(slice) as i32
}

/// # Safety
/// `text` must be readable for `byte_count` bytes when `byte_count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_ui_is_wrap_whitespace(text: *const c_char, byte_count: i32) -> bool {
    if text.is_null() || byte_count <= 0 {
        return false;
    }
    // SAFETY: caller promises `text` holds `byte_count` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), byte_count as usize) };
    is_wrap_whitespace(slice)
}

/// # Safety
/// `text` must be readable for `len` bytes when `len > 0`. `measure` and `push_break`
/// must be safe to call with `user_data`.
#[no_mangle]
pub unsafe extern "C" fn prs_ui_compute_wrap_breaks(
    text: *const c_char,
    len: usize,
    line_width: f32,
    measure: PoseidonWrapMeasureFn,
    push_break: PoseidonWrapPushBreakFn,
    user_data: *mut c_void,
) {
    if text.is_null() || len == 0 {
        return;
    }
    let Some(measure_fn) = measure else {
        return;
    };
    // SAFETY: caller promises `text` holds `len` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), len) };
    let breaks = compute_wrap_breaks(slice, line_width, |ch| {
        // SAFETY: `ch` is a subslice of `slice`, and caller vouches for `measure_fn`.
        unsafe { measure_fn(ch.as_ptr().cast::<c_char>(), ch.len(), user_data) }
    });
    if let Some(push_fn) = push_break {
        for off in breaks {
            // SAFETY: caller vouches for `push_fn` and `user_data`.
            unsafe { push_fn(off as i32, user_data) };
        }
    }
}

#[no_mangle]
pub extern "C" fn prs_ui_slot_for_control_idc(idc: i32) -> i32 {
    slot_for_control_idc(idc)
}

#[no_mangle]
pub extern "C" fn prs_ui_can_row_receive_focus(kind: i32) -> bool {
    RowKind::from_i32(kind).is_some_and(can_row_receive_focus)
}

#[no_mangle]
pub extern "C" fn prs_ui_can_row_adjust_value(kind: i32, disabled: bool) -> bool {
    RowKind::from_i32(kind).is_some_and(|k| can_row_adjust_value(k, disabled))
}

#[no_mangle]
pub extern "C" fn prs_ui_can_row_invoke_action(kind: i32, disabled: bool) -> bool {
    RowKind::from_i32(kind).is_some_and(|k| can_row_invoke_action(k, disabled))
}

#[no_mangle]
pub extern "C" fn prs_ui_can_row_open_binding(kind: i32, disabled: bool) -> bool {
    RowKind::from_i32(kind).is_some_and(|k| can_row_open_binding(k, disabled))
}

/// # Safety
/// `s` must be a valid NUL-terminated C string (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_utf8_length(s: *const c_char) -> i32 {
    if s.is_null() {
        return 0;
    }
    // SAFETY: caller promises `s` is NUL-terminated.
    let bytes = unsafe { CStr::from_ptr(s) }.to_bytes();
    utf8_length(bytes)
}

#[no_mangle]
pub extern "C" fn prs_ui_marquee_offset(elapsed_ms: u32, val_len: i32, inner_chars: i32) -> i32 {
    marquee_offset(elapsed_ms, val_len, inner_chars)
}

/// # Safety
/// `val` must be NUL-terminated (or null); `out` must be writable for `outsz` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_ui_format_truncated(
    val: *const c_char,
    inner_chars: i32,
    out: *mut c_char,
    outsz: usize,
) -> usize {
    if out.is_null() || outsz == 0 {
        return 0;
    }
    let src = if val.is_null() {
        &[][..]
    } else {
        // SAFETY: caller promises `val` is NUL-terminated.
        unsafe { CStr::from_ptr(val) }.to_bytes()
    };
    // SAFETY: caller promises `out` holds `outsz` writable bytes.
    let dst = unsafe { std::slice::from_raw_parts_mut(out.cast::<u8>(), outsz) };
    format_truncated(src, inner_chars, dst)
}

/// # Safety
/// `val` must be NUL-terminated (or null); `out` must be writable for `outsz` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_ui_format_marquee(
    val: *const c_char,
    offset: i32,
    inner_chars: i32,
    out: *mut c_char,
    outsz: usize,
) -> usize {
    if out.is_null() || outsz == 0 {
        return 0;
    }
    let src = if val.is_null() {
        &[][..]
    } else {
        // SAFETY: caller promises `val` is NUL-terminated.
        unsafe { CStr::from_ptr(val) }.to_bytes()
    };
    // SAFETY: caller promises `out` holds `outsz` writable bytes.
    let dst = unsafe { std::slice::from_raw_parts_mut(out.cast::<u8>(), outsz) };
    format_marquee(src, offset, inner_chars, dst)
}

/// # Safety
/// `val` must be NUL-terminated (or null); `out` must be writable for `outsz` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_ui_format_cell(
    val: *const c_char,
    inner_chars: i32,
    marquee: bool,
    elapsed_ms: u32,
    out: *mut c_char,
    outsz: usize,
) -> usize {
    if out.is_null() || outsz == 0 {
        return 0;
    }
    let src = if val.is_null() {
        &[][..]
    } else {
        // SAFETY: caller promises `val` is NUL-terminated.
        unsafe { CStr::from_ptr(val) }.to_bytes()
    };
    // SAFETY: caller promises `out` holds `outsz` writable bytes.
    let dst = unsafe { std::slice::from_raw_parts_mut(out.cast::<u8>(), outsz) };
    format_cell(src, inner_chars, marquee, elapsed_ms, dst)
}

#[no_mangle]
pub extern "C" fn prs_ui_is_gamepad_code(packed_code: i32) -> bool {
    is_gamepad_code(packed_code)
}

/// # Safety
/// All three float pointers must be valid for read/write (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_normalize_gamepad_config(
    deadzone_stick: *mut f32,
    deadzone_trigger: *mut f32,
    look_sensitivity: *mut f32,
) -> bool {
    if deadzone_stick.is_null() || deadzone_trigger.is_null() || look_sensitivity.is_null() {
        return false;
    }
    // SAFETY: caller promises all three pointers are valid for read/write.
    unsafe {
        normalize_gamepad_config(
            &mut *deadzone_stick,
            &mut *deadzone_trigger,
            &mut *look_sensitivity,
        )
    }
}

/// # Safety
/// All three int pointers must be valid for read/write (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_normalize_audio_volumes(
    music: *mut i32,
    effects: *mut i32,
    speech: *mut i32,
) -> bool {
    if music.is_null() || effects.is_null() || speech.is_null() {
        return false;
    }
    // SAFETY: caller promises all three pointers are valid for read/write.
    unsafe { normalize_audio_volumes(&mut *music, &mut *effects, &mut *speech) }
}

// --- AspectRatio ---

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseidonAspectSettings {
    pub left_fov: f32,
    pub top_fov: f32,
    pub ui_top_left_x: f32,
    pub ui_top_left_y: f32,
    pub ui_bottom_right_x: f32,
    pub ui_bottom_right_y: f32,
    pub world_left: f32,
    pub world_top: f32,
    pub world_right: f32,
    pub world_bottom: f32,
}

impl From<AspectSettings> for PoseidonAspectSettings {
    fn from(s: AspectSettings) -> Self {
        Self {
            left_fov: s.left_fov,
            top_fov: s.top_fov,
            ui_top_left_x: s.ui_top_left_x,
            ui_top_left_y: s.ui_top_left_y,
            ui_bottom_right_x: s.ui_bottom_right_x,
            ui_bottom_right_y: s.ui_bottom_right_y,
            world_left: s.world_left,
            world_top: s.world_top,
            world_right: s.world_right,
            world_bottom: s.world_bottom,
        }
    }
}

impl From<PoseidonAspectSettings> for AspectSettings {
    fn from(s: PoseidonAspectSettings) -> Self {
        Self {
            left_fov: s.left_fov,
            top_fov: s.top_fov,
            ui_top_left_x: s.ui_top_left_x,
            ui_top_left_y: s.ui_top_left_y,
            ui_bottom_right_x: s.ui_bottom_right_x,
            ui_bottom_right_y: s.ui_bottom_right_y,
            world_left: s.world_left,
            world_top: s.world_top,
            world_right: s.world_right,
            world_bottom: s.world_bottom,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoseidonAspectPolicyInput {
    pub viewport_width: i32,
    pub viewport_height: i32,
    pub style: i32,
    pub ultrawide_clamp: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseidonAspectPolicyResult {
    pub viewport_ratio: f32,
    pub effective_ratio: f32,
    pub settings: PoseidonAspectSettings,
}

impl From<PolicyResult> for PoseidonAspectPolicyResult {
    fn from(r: PolicyResult) -> Self {
        Self {
            viewport_ratio: r.viewport_ratio,
            effective_ratio: r.effective_ratio,
            settings: r.settings.into(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseidonAspectLiveControls {
    pub override_enabled: bool,
    pub style: i32,
    pub clamp: i32,
    pub pillarbox: bool,
    pub hud_clamp: bool,
    pub manual_rect: bool,
    pub rect_l: f32,
    pub rect_t: f32,
    pub rect_r: f32,
    pub rect_b: f32,
}

#[no_mangle]
pub extern "C" fn prs_ui_aspect_sanitize_ratio(ratio: f32) -> f32 {
    sanitize_ratio(ratio)
}

#[no_mangle]
pub extern "C" fn prs_ui_aspect_ratio_from_dimensions(width: i32, height: i32) -> f32 {
    ratio_from_dimensions(width, height)
}

#[no_mangle]
pub extern "C" fn prs_ui_aspect_ratio_for_clamp(clamp: i32) -> f32 {
    let c = UltrawideClamp::from_i32(clamp).unwrap_or(UltrawideClamp::ClampOff);
    ratio_for_clamp(c)
}

/// # Safety
/// `settings` must be valid for read/write (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_aspect_apply_centered_ui_band(
    settings: *mut PoseidonAspectSettings,
    target_ratio: f32,
    viewport_width: i32,
    viewport_height: i32,
) {
    if settings.is_null() {
        return;
    }
    // SAFETY: caller promises `settings` is valid for read/write.
    let mut s = AspectSettings::from(unsafe { *settings });
    apply_centered_ui_band(&mut s, target_ratio, viewport_width, viewport_height);
    // SAFETY: caller promises `settings` is valid for write.
    unsafe { *settings = s.into() };
}

/// # Safety
/// `out_width` and `out_height` must be valid for write (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_aspect_suggest_dimensions(
    ratio: f32,
    out_width: *mut i32,
    out_height: *mut i32,
) {
    let (w, h) = suggest_dimensions(ratio);
    if !out_width.is_null() {
        // SAFETY: caller promises `out_width` is writable when non-null.
        unsafe { *out_width = w };
    }
    if !out_height.is_null() {
        // SAFETY: caller promises `out_height` is writable when non-null.
        unsafe { *out_height = h };
    }
}

#[no_mangle]
pub extern "C" fn prs_ui_aspect_build_settings_for_ratio(ratio: f32) -> PoseidonAspectSettings {
    build_settings_for_ratio(ratio).into()
}

/// # Safety
/// `input` must be readable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_aspect_resolve_policy(
    input: *const PoseidonAspectPolicyInput,
) -> PoseidonAspectPolicyResult {
    if input.is_null() {
        return PoseidonAspectPolicyResult::default();
    }
    // SAFETY: caller promises `input` is valid when non-null.
    let inp = unsafe { *input };
    let pi = PolicyInput {
        viewport_width: inp.viewport_width,
        viewport_height: inp.viewport_height,
        style: DisplayStyle::from_i32(inp.style).unwrap_or(DisplayStyle::Modern),
        ultrawide_clamp: UltrawideClamp::from_i32(inp.ultrawide_clamp)
            .unwrap_or(UltrawideClamp::ClampOff),
    };
    resolve_policy(&pi).into()
}

#[no_mangle]
pub extern "C" fn prs_ui_aspect_resolve_settings(
    preset: i32,
    width: i32,
    height: i32,
    custom_ratio: f32,
) -> PoseidonAspectSettings {
    let p = Preset::from_i32(preset).unwrap_or(Preset::Auto);
    resolve_settings(p, width, height, custom_ratio).into()
}

/// # Safety
/// `settings` must be readable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_aspect_infer_preset(
    settings: *const PoseidonAspectSettings,
) -> i32 {
    if settings.is_null() {
        return Preset::Auto as i32;
    }
    // SAFETY: caller promises `settings` is valid when non-null.
    let s = AspectSettings::from(unsafe { *settings });
    infer_preset_from_settings(&s) as i32
}

#[no_mangle]
pub extern "C" fn prs_ui_aspect_matches_preset(ratio: f32, preset: i32, tolerance: f32) -> bool {
    let p = Preset::from_i32(preset).unwrap_or(Preset::Auto);
    matches_preset(ratio, p, tolerance)
}

#[no_mangle]
pub extern "C" fn prs_ui_aspect_lateral_pillarbox_width(
    viewport_width: i32,
    viewport_height: i32,
) -> f32 {
    lateral_pillarbox_width(viewport_width, viewport_height)
}

/// # Safety
/// `controls` must be readable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_aspect_resolve_live(
    controls: *const PoseidonAspectLiveControls,
    viewport_width: i32,
    viewport_height: i32,
) -> PoseidonAspectSettings {
    if controls.is_null() {
        return AspectSettings::default().into();
    }
    // SAFETY: caller promises `controls` is valid when non-null.
    let c = unsafe { *controls };
    let lc = LiveControls {
        override_enabled: c.override_enabled,
        style: DisplayStyle::from_i32(c.style).unwrap_or(DisplayStyle::Modern),
        clamp: UltrawideClamp::from_i32(c.clamp).unwrap_or(UltrawideClamp::ClampOff),
        pillarbox: c.pillarbox,
        hud_clamp: c.hud_clamp,
        manual_rect: c.manual_rect,
        rect_l: c.rect_l,
        rect_t: c.rect_t,
        rect_r: c.rect_r,
        rect_b: c.rect_b,
    };
    resolve_live(&lc, viewport_width, viewport_height).into()
}

// --- ViewDistanceResolver ---

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseidonViewDistances {
    pub view: f32,
    pub objects: f32,
    pub shadows: f32,
}

impl From<ViewDistances> for PoseidonViewDistances {
    fn from(d: ViewDistances) -> Self {
        Self { view: d.view, objects: d.objects, shadows: d.shadows }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseidonViewDistanceLimits {
    pub min_view: f32,
    pub max_view: f32,
    pub min_object: f32,
    pub object_cap: f32,
    pub min_shadow: f32,
    pub shadow_cap: f32,
    pub object_ratio: f32,
    pub shadow_ratio: f32,
}

impl From<PoseidonViewDistanceLimits> for ViewDistanceLimits {
    fn from(l: PoseidonViewDistanceLimits) -> Self {
        Self {
            min_view: l.min_view,
            max_view: l.max_view,
            min_object: l.min_object,
            object_cap: l.object_cap,
            min_shadow: l.min_shadow,
            shadow_cap: l.shadow_cap,
            object_ratio: l.object_ratio,
            shadow_ratio: l.shadow_ratio,
        }
    }
}

/// # Safety
/// `limits` must be readable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_view_distance_effective_view(
    preferred_view: f32,
    respect_mission: bool,
    has_mission_view: bool,
    mission_view: f32,
    limits: *const PoseidonViewDistanceLimits,
) -> f32 {
    let lim = if limits.is_null() {
        ViewDistanceLimits::default()
    } else {
        // SAFETY: caller promises `limits` is valid when non-null.
        ViewDistanceLimits::from(unsafe { *limits })
    };
    let mv = has_mission_view.then_some(mission_view);
    effective_view(preferred_view, respect_mission, mv, &lim)
}

/// # Safety
/// `limits` must be readable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_view_distance_derive(
    view: f32,
    limits: *const PoseidonViewDistanceLimits,
) -> PoseidonViewDistances {
    let lim = if limits.is_null() {
        ViewDistanceLimits::default()
    } else {
        // SAFETY: caller promises `limits` is valid when non-null.
        ViewDistanceLimits::from(unsafe { *limits })
    };
    derive_view_distances(view, &lim).into()
}

/// # Safety
/// `limits` must be readable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_view_distance_resolve(
    preferred_view: f32,
    respect_mission: bool,
    has_mission_view: bool,
    mission_view: f32,
    limits: *const PoseidonViewDistanceLimits,
) -> PoseidonViewDistances {
    let lim = if limits.is_null() {
        ViewDistanceLimits::default()
    } else {
        // SAFETY: caller promises `limits` is valid when non-null.
        ViewDistanceLimits::from(unsafe { *limits })
    };
    let mv = has_mission_view.then_some(mission_view);
    resolve_view_distances(preferred_view, respect_mission, mv, &lim).into()
}

// --- MouseConfig ---

#[no_mangle]
pub extern "C" fn prs_ui_mouse_migrate_sensitivity(
    legacy_sens: f32,
    legacy_base_scale: f32,
    new_base_scale: f32,
) -> f32 {
    migrate_mouse_sensitivity(legacy_sens, legacy_base_scale, new_base_scale)
}

/// # Safety
/// `cfg` must be valid for read/write (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_mouse_normalize(cfg: *mut MouseConfigTuning) -> bool {
    if cfg.is_null() {
        return false;
    }
    // SAFETY: caller promises `cfg` is valid for read/write.
    unsafe { normalize_mouse_config(&mut *cfg) }
}

// --- GraphicsConfig ---

#[no_mangle]
pub extern "C" fn prs_ui_graphics_fps_cap_for_refresh_rate(refresh_hz: i32) -> i32 {
    graphics_fps_cap_for_refresh_rate(refresh_hz)
}

/// # Safety
/// `version`, `gamma`, and `fps_cap` must be valid for read/write (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_graphics_migrate(
    version: *mut i32,
    gamma: *mut f32,
    fps_cap: *mut i32,
    refresh_hz: i32,
) -> bool {
    if version.is_null() || gamma.is_null() || fps_cap.is_null() {
        return false;
    }
    // SAFETY: caller promises all three pointers are valid for read/write.
    unsafe { migrate_graphics_config(&mut *version, &mut *gamma, &mut *fps_cap, refresh_hz) }
}

#[no_mangle]
pub extern "C" fn prs_ui_graphics_pick_preset_from_ram(ram_mb: i32) -> i32 {
    pick_graphics_preset_from_ram(ram_mb)
}

/// # Safety
/// All four tier pointers must be valid for write (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_graphics_apply_preset_to_tiers(
    preset: i32,
    terrain_detail: *mut i32,
    object_lod: *mut i32,
    shadow_quality: *mut i32,
    particles_quality: *mut i32,
) {
    if terrain_detail.is_null()
        || object_lod.is_null()
        || shadow_quality.is_null()
        || particles_quality.is_null()
    {
        return;
    }
    // SAFETY: caller promises all four pointers are valid for write.
    unsafe {
        apply_graphics_preset_to_tiers(
            preset,
            &mut *terrain_detail,
            &mut *object_lod,
            &mut *shadow_quality,
            &mut *particles_quality,
        );
    }
}

#[no_mangle]
pub extern "C" fn prs_ui_graphics_derive_preset_from_tiers(
    terrain_detail: i32,
    object_lod: i32,
    shadow_quality: i32,
    particles_quality: i32,
) -> i32 {
    derive_graphics_preset_from_tiers(terrain_detail, object_lod, shadow_quality, particles_quality)
}

/// # Safety
/// `cfg` must be valid for read/write (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_graphics_normalize(cfg: *mut GraphicsConfigFields) -> bool {
    if cfg.is_null() {
        return false;
    }
    // SAFETY: caller promises `cfg` is valid for read/write.
    unsafe { normalize_graphics_config(&mut *cfg) }
}

// --- DisplayConfig ---

#[no_mangle]
pub extern "C" fn prs_ui_display_migrate_legacy_style(
    has_legacy_aspect_policy: bool,
    legacy_preset: i32,
) -> i32 {
    migrate_legacy_display_style(has_legacy_aspect_policy, legacy_preset)
}

#[no_mangle]
pub extern "C" fn prs_ui_display_is_windowed_size(w: i32, h: i32) -> bool {
    is_display_windowed_size(w, h)
}

/// # Safety
/// `monitor` and `window_mode` must be valid for read/write (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_display_normalize_monitor_and_mode(
    monitor: *mut i32,
    monitor_count: i32,
    window_mode: *mut i32,
) -> bool {
    if monitor.is_null() || window_mode.is_null() {
        return false;
    }
    // SAFETY: caller promises both pointers are valid for read/write.
    let (m, wm, changed) =
        unsafe { normalize_display_monitor_and_mode(*monitor, monitor_count, *window_mode) };
    // SAFETY: caller promises both pointers are valid for write.
    unsafe {
        *monitor = m;
        *window_mode = wm;
    }
    changed
}

/// # Safety
/// `res_w` and `res_h` must be valid for read/write (or null).
/// `widths` and `heights` must be readable for `count` elements when `count > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_display_normalize_resolution(
    window_mode: i32,
    res_w: *mut i32,
    res_h: *mut i32,
    widths: *const i32,
    heights: *const i32,
    count: usize,
) -> bool {
    if res_w.is_null() || res_h.is_null() {
        return false;
    }
    let listed: Vec<(i32, i32)> = if widths.is_null() || heights.is_null() || count == 0 {
        Vec::new()
    } else {
        // SAFETY: caller promises both arrays hold `count` readable elements.
        let ws = unsafe { std::slice::from_raw_parts(widths, count) };
        // SAFETY: caller promises both arrays hold `count` readable elements.
        let hs = unsafe { std::slice::from_raw_parts(heights, count) };
        ws.iter().copied().zip(hs.iter().copied()).collect()
    };
    // SAFETY: caller promises `res_w` and `res_h` are valid for read/write.
    let (w, h, changed) =
        unsafe { normalize_display_resolution(window_mode, *res_w, *res_h, &listed) };
    // SAFETY: caller promises `res_w` and `res_h` are valid for write.
    unsafe {
        *res_w = w;
        *res_h = h;
    }
    changed
}

/// # Safety
/// `refresh_rate`, `display_style`, and `ultrawide_clamp` must be valid for read/write (or null).
/// `rates` must be readable for `rate_count` elements when `rate_count > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_display_normalize_refresh_and_aspect(
    refresh_rate: *mut i32,
    rates: *const i32,
    rate_count: usize,
    display_style: *mut i32,
    ultrawide_clamp: *mut i32,
) -> bool {
    if refresh_rate.is_null() || display_style.is_null() || ultrawide_clamp.is_null() {
        return false;
    }
    let listed: &[i32] = if rates.is_null() || rate_count == 0 {
        &[]
    } else {
        // SAFETY: caller promises `rates` holds `rate_count` readable elements.
        unsafe { std::slice::from_raw_parts(rates, rate_count) }
    };
    // SAFETY: caller promises all three scalar pointers are valid for read/write.
    let (rr, ds, uw, changed) = unsafe {
        normalize_display_refresh_and_aspect(
            *refresh_rate,
            listed,
            *display_style,
            *ultrawide_clamp,
        )
    };
    // SAFETY: caller promises all three scalar pointers are valid for write.
    unsafe {
        *refresh_rate = rr;
        *display_style = ds;
        *ultrawide_clamp = uw;
    }
    changed
}

// --- DisplayStartupOverrides ---

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoseidonDisplayStartupOverrides {
    pub has_window_mode: bool,
    pub window_mode: i32,
    pub has_resolution_width: bool,
    pub resolution_width: i32,
    pub has_resolution_height: bool,
    pub resolution_height: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoseidonDisplayStartupOverrideRequest {
    pub window_flag_explicit: bool,
    pub has_window_mode: bool,
    pub window_mode: i32,
    pub has_resolution_width: bool,
    pub resolution_width: i32,
    pub has_resolution_height: bool,
    pub resolution_height: i32,
    pub default_window_width: i32,
    pub default_window_height: i32,
}

/// # Safety
/// `request` must be readable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_display_build_startup_overrides(
    request: *const PoseidonDisplayStartupOverrideRequest,
) -> PoseidonDisplayStartupOverrides {
    if request.is_null() {
        return PoseidonDisplayStartupOverrides::default();
    }
    // SAFETY: caller promises `request` is valid when non-null.
    let r = unsafe { *request };
    let req = DisplayStartupOverrideRequest {
        window_flag_explicit: r.window_flag_explicit,
        window_mode: r.has_window_mode.then_some(r.window_mode),
        resolution_width: r.has_resolution_width.then_some(r.resolution_width),
        resolution_height: r.has_resolution_height.then_some(r.resolution_height),
        default_window_width: r.default_window_width,
        default_window_height: r.default_window_height,
    };
    let o = build_display_startup_overrides(&req);
    PoseidonDisplayStartupOverrides {
        has_window_mode: o.window_mode.is_some(),
        window_mode: o.window_mode.unwrap_or(0),
        has_resolution_width: o.resolution_width.is_some(),
        resolution_width: o.resolution_width.unwrap_or(0),
        has_resolution_height: o.resolution_height.is_some(),
        resolution_height: o.resolution_height.unwrap_or(0),
    }
}

/// # Safety
/// `window_mode`, `resolution_width`, `resolution_height` must be valid for read/write (or null).
/// `overrides` must be readable (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_display_apply_startup_overrides(
    window_mode: *mut i32,
    resolution_width: *mut i32,
    resolution_height: *mut i32,
    overrides: *const PoseidonDisplayStartupOverrides,
) -> bool {
    if window_mode.is_null()
        || resolution_width.is_null()
        || resolution_height.is_null()
        || overrides.is_null()
    {
        return false;
    }
    // SAFETY: caller promises `overrides` is valid when non-null.
    let o_raw = unsafe { *overrides };
    let o = DisplayStartupOverrides {
        window_mode: o_raw.has_window_mode.then_some(o_raw.window_mode),
        resolution_width: o_raw.has_resolution_width.then_some(o_raw.resolution_width),
        resolution_height: o_raw.has_resolution_height.then_some(o_raw.resolution_height),
    };
    // SAFETY: caller promises all three output pointers are valid for read/write.
    unsafe {
        apply_display_startup_overrides(
            &mut *window_mode,
            &mut *resolution_width,
            &mut *resolution_height,
            &o,
        )
    }
}

// --- GameSettingsConfig ---

#[no_mangle]
pub extern "C" fn prs_ui_game_settings_clamp_preferred_view_distance(distance: f32) -> f32 {
    clamp_preferred_view_distance(distance)
}

// --- ControlsConfig & ContextControlsConfig ---

#[no_mangle]
pub extern "C" fn prs_ui_controls_is_kbm_code(
    packed_code: i32,
    device_mask: i32,
    device_keyboard: i32,
    device_mouse: i32,
) -> bool {
    is_kbm_code(packed_code, device_mask, device_keyboard, device_mouse)
}

/// Normalizes a caller-owned modifier array to `target_len.min(cap)`, padding
/// new slots with `-1` and returning the resulting length.
///
/// # Safety
/// `mods` must be writable for `cap` elements when non-null.
#[no_mangle]
pub unsafe extern "C" fn prs_ui_controls_normalize_modifier_list(
    mods: *mut i32,
    current_len: usize,
    target_len: usize,
    cap: usize,
) -> usize {
    if mods.is_null() {
        return 0;
    }
    let init_len = current_len.min(cap);
    let final_target = target_len.min(cap);
    // SAFETY: caller promises `mods` holds `cap` readable/writable elements.
    let mut vec = unsafe { std::slice::from_raw_parts(mods, init_len) }.to_vec();
    normalize_modifier_list(&mut vec, final_target);
    // SAFETY: caller promises `mods` holds `cap` writable elements and `vec.len() <= cap`.
    unsafe {
        std::ptr::copy_nonoverlapping(vec.as_ptr(), mods, vec.len());
    }
    vec.len()
}

/// # Safety
/// `mods` must be readable for `len` elements when `len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_controls_has_any_modifier(mods: *const i32, len: usize) -> bool {
    if mods.is_null() || len == 0 {
        return false;
    }
    // SAFETY: caller promises `mods` holds `len` readable elements.
    let slice = unsafe { std::slice::from_raw_parts(mods, len) };
    has_any_modifier(slice)
}

#[no_mangle]
pub extern "C" fn prs_ui_context_controls_prefix(ctx: i32) -> *const c_char {
    context_controls_prefix(ctx).as_ptr().cast::<c_char>()
}

#[no_mangle]
pub extern "C" fn prs_ui_context_controls_should_seed_defaults(version: i32) -> bool {
    should_seed_context_defaults(version)
}

// --- GraphicsApply ---

#[no_mangle]
pub extern "C" fn prs_ui_graphics_terrain_grid_for_tier(tier: i32) -> f32 {
    graphics_terrain_grid_for_tier(tier)
}

#[no_mangle]
pub extern "C" fn prs_ui_graphics_object_lod_tier_to_bias(tier: i32) -> f32 {
    graphics_object_lod_tier_to_bias(tier)
}

#[no_mangle]
pub extern "C" fn prs_ui_graphics_vsync_to_interval(mode: i32) -> i32 {
    graphics_vsync_to_interval(mode)
}

// --- AutoComplete ---

#[no_mangle]
pub extern "C" fn prs_ui_autocomplete_is_part_of_word(byte: u8) -> bool {
    autocomplete_is_part_of_word(byte)
}

#[no_mangle]
pub extern "C" fn prs_ui_autocomplete_word_filter(first_byte: u8) -> bool {
    autocomplete_word_filter(first_byte)
}

/// # Safety
/// `bytes` must be readable for `len` bytes when `len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_autocomplete_typed_word_start(
    bytes: *const c_char,
    len: usize,
    caret: i32,
) -> usize {
    if bytes.is_null() || len == 0 {
        return 0;
    }
    // SAFETY: caller promises `bytes` holds `len` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(bytes.cast::<u8>(), len) };
    autocomplete_typed_word_start(slice, caret)
}

// --- MissionHtmlLocalization ---

/// # Safety
/// `format` must be readable for `len` bytes when `len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_count_printf_conversions(format: *const c_char, len: usize) -> i32 {
    if format.is_null() || len == 0 {
        return 0;
    }
    // SAFETY: caller promises `format` holds `len` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(format.cast::<u8>(), len) };
    count_printf_conversions(slice)
}

/// # Safety
/// `format` must be readable for `len` bytes when `len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_format_starts_with_placeholder(
    format: *const c_char,
    len: usize,
) -> bool {
    if format.is_null() || len == 0 {
        return false;
    }
    // SAFETY: caller promises `format` holds `len` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(format.cast::<u8>(), len) };
    format_starts_with_placeholder(slice)
}

/// # Safety
/// `filename` must be readable for `len` bytes when `len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_get_directory_path_len(filename: *const c_char, len: usize) -> usize {
    if filename.is_null() || len == 0 {
        return 0;
    }
    // SAFETY: caller promises `filename` holds `len` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(filename.cast::<u8>(), len) };
    get_directory_path_len(slice)
}

/// # Safety
/// `path` must be readable for `len` bytes when `len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_trailing_slash_byte(path: *const c_char, len: usize) -> u8 {
    if path.is_null() || len == 0 {
        return 0;
    }
    // SAFETY: caller promises `path` holds `len` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(path.cast::<u8>(), len) };
    trailing_slash_byte(slice)
}

#[no_mangle]
pub extern "C" fn prs_is_stringtable_token_char(ch: u8) -> bool {
    is_stringtable_token_char(ch)
}

// --- InGameUIGroupUnitLabel ---

/// # Safety
/// `output` must be writable for `output_size` bytes when `output_size > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_format_group_unit_label(
    output: *mut c_char,
    output_size: usize,
    id: i32,
    leader: i32,
    show_debug_leader_suffix: bool,
) -> usize {
    let formatted = format_group_unit_label(id, leader, show_debug_leader_suffix);
    let bytes = formatted.as_bytes();
    if output.is_null() || output_size == 0 {
        return 0;
    }
    let n = bytes.len().min(output_size - 1);
    // SAFETY: caller promises `output` holds `output_size` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), output.cast::<u8>(), n);
        *output.add(n) = 0;
    }
    n
}

// --- LanguageRegistry ---

/// # Safety
/// `s` must be readable for `len` bytes when `len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_parse_codepage(s: *const c_char, len: usize, fallback: i32) -> i32 {
    if s.is_null() || len == 0 {
        return fallback;
    }
    // SAFETY: caller promises `s` holds `len` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(s.cast::<u8>(), len) };
    parse_codepage(slice, fallback)
}

// --- MissionLanguageDetector ---

/// # Safety
/// `root` must be readable for `root_len` bytes when `root_len > 0` (or null).
/// `out` must be writable for `out_cap` bytes when `out_cap > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_ensure_trailing_slash(
    root: *const c_char,
    root_len: usize,
    out: *mut c_char,
    out_cap: usize,
) -> usize {
    if out.is_null() || out_cap == 0 {
        return 0;
    }
    let src = if root.is_null() || root_len == 0 {
        &[][..]
    } else {
        // SAFETY: caller promises `root` holds `root_len` readable bytes.
        unsafe { std::slice::from_raw_parts(root.cast::<u8>(), root_len) }
    };
    let result = ensure_trailing_slash(src);
    let n = result.len().min(out_cap - 1);
    // SAFETY: caller promises `out` holds `out_cap` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(result.as_ptr(), out.cast::<u8>(), n);
        *out.add(n) = 0;
    }
    n
}

/// # Safety
/// `rel_path` must be readable for `len` bytes when `len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_is_mission_relative_asset_path(
    rel_path: *const c_char,
    len: usize,
) -> bool {
    if rel_path.is_null() || len == 0 {
        return false;
    }
    // SAFETY: caller promises `rel_path` holds `len` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(rel_path.cast::<u8>(), len) };
    is_mission_relative_asset_path(slice)
}

/// # Safety
/// `path` must be readable for `path_len` bytes when `path_len > 0` (or null).
/// `out` must be writable for `out_cap` bytes when `out_cap > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_normalize_mission_relative_path(
    path: *const c_char,
    path_len: usize,
    out: *mut c_char,
    out_cap: usize,
) -> usize {
    if out.is_null() || out_cap == 0 {
        return 0;
    }
    let src = if path.is_null() || path_len == 0 {
        &[][..]
    } else {
        // SAFETY: caller promises `path` holds `path_len` readable bytes.
        unsafe { std::slice::from_raw_parts(path.cast::<u8>(), path_len) }
    };
    let result = normalize_mission_relative_path(src);
    let n = result.len().min(out_cap - 1);
    // SAFETY: caller promises `out` holds `out_cap` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(result.as_ptr(), out.cast::<u8>(), n);
        *out.add(n) = 0;
    }
    n
}

// --- SupportedLanguages ---

/// # Safety
/// `language` must be readable for `language_len` bytes when `language_len > 0` (or null).
/// `alias` must be readable for `alias_len` bytes when `alias_len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_is_supported_language_alias_match(
    language: *const c_char,
    language_len: usize,
    alias: *const c_char,
    alias_len: usize,
) -> bool {
    let lang = if language.is_null() || language_len == 0 {
        &[][..]
    } else {
        // SAFETY: caller promises `language` holds `language_len` readable bytes.
        unsafe { std::slice::from_raw_parts(language.cast::<u8>(), language_len) }
    };
    let al = if alias.is_null() || alias_len == 0 {
        &[][..]
    } else {
        // SAFETY: caller promises `alias` holds `alias_len` readable bytes.
        unsafe { std::slice::from_raw_parts(alias.cast::<u8>(), alias_len) }
    };
    is_supported_language_alias_match(lang, al)
}

/// # Safety
/// `loc` must be readable for `loc_len` bytes when `loc_len > 0` (or null).
/// `alias` must be readable for `alias_len` bytes when `alias_len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_ui_is_posix_locale_alias_match(
    loc: *const c_char,
    loc_len: usize,
    alias: *const c_char,
    alias_len: usize,
) -> bool {
    let l = if loc.is_null() || loc_len == 0 {
        &[][..]
    } else {
        // SAFETY: caller promises `loc` holds `loc_len` readable bytes.
        unsafe { std::slice::from_raw_parts(loc.cast::<u8>(), loc_len) }
    };
    let al = if alias.is_null() || alias_len == 0 {
        &[][..]
    } else {
        // SAFETY: caller promises `alias` holds `alias_len` readable bytes.
        unsafe { std::slice::from_raw_parts(alias.cast::<u8>(), alias_len) }
    };
    is_posix_locale_alias_match(l, al)
}
