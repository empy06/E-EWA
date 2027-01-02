//! C interface to `poseidon_ui`.

use std::ffi::{c_char, CStr};

use poseidon_ui::{
    advance_meter_bar, calculate_main_menu_mods_placement, center_ratio_rect, logical_2d_rect,
    meter_bar_geom, parse_rect_kind, progress_fill_rect, progress_percent, rect_kind_name,
    resolve_rect, MainMenuControlRect, PresentationRect, RectKind,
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
