//! C interface to `poseidon_ui`.

use std::ffi::{c_char, c_void, CStr};

use poseidon_ui::{
    advance_meter_bar, calculate_main_menu_mods_placement, can_row_adjust_value,
    can_row_invoke_action, can_row_open_binding, can_row_receive_focus, center_ratio_rect,
    compute_wrap_breaks, format_cell, format_marquee, format_truncated, is_gamepad_code,
    is_wrap_whitespace, logical_2d_rect, marquee_offset, meter_bar_geom, normalize_audio_volumes,
    normalize_gamepad_config, parse_rect_kind, progress_fill_rect, progress_percent,
    rect_kind_name, resolve_rect, slot_for_control_idc, utf8_codepoint_bytes, utf8_length,
    MainMenuControlRect, PresentationRect, RectKind, RowKind,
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
