use std::slice;

use poseidon_render::window::*;

/// The fields of a `WindowPlacement` of C++, in its order.
#[repr(C)]
pub struct RawPlacement {
    mode: i32,
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    refresh: i32,
}

/// `WindowPlacement::kCentered`.
const CENTERED: i32 = i32::MIN;

/// The sizes are width, height and refresh rate.
///
/// # Safety
/// `mode` must point to `mode_size` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_window_place(
    mode: *const u8,
    mode_size: usize,
    wanted: &[i32; 3],
    desktop: &[i32; 3],
) -> RawPlacement {
    // SAFETY: promised by the caller.
    let mode = unsafe { slice::from_raw_parts(mode, mode_size) };
    let display = |&[width, height, refresh]: &[i32; 3]| DisplayMode { width, height, refresh };
    let placement = resolve_window_placement(mode, display(wanted), display(desktop));
    let (x, y) = placement.position.unwrap_or((CENTERED, CENTERED));
    let DisplayMode { width, height, refresh } = placement.display;
    RawPlacement { mode: placement.mode as i32, width, height, x, y, refresh }
}
