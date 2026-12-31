use std::ffi::{c_char, c_void};
use std::slice;

use poseidon_render::frame::*;
use poseidon_render::matrix::GfxMatrix;
use poseidon_render::pass::RenderPassDescriptor;

use super::pass::{DescriptorBytes, UNKNOWN_VALUE};

/// A `Draw` or `SceneDraw` of C++, whose enumerations could hold any number.
#[repr(C)]
pub struct RawDraw {
    descriptor: DescriptorBytes,
    world: GfxMatrix,
    vao: u32,
    buffers: [RawBuffer; 2],
    index_begin: i32,
    index_count: i32,
    textures: [u32; 4],
}

#[repr(C)]
struct RawBuffer {
    id: u32,
    usage: u8,
}

const _: () = {
    assert!(size_of::<RawDraw>() == 124 && size_of::<Draw>() == 124);
    assert!(align_of::<RawDraw>() == align_of::<Draw>());
    assert!(size_of::<DescriptorBytes>() == size_of::<RenderPassDescriptor>());
    assert!(size_of::<[RawBuffer; 2]>() + 4 == size_of::<MeshHandle>());
    assert!(size_of::<CameraView>() == 168);
};

/// Some draws, in a `std::vector` of C++.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawDraws {
    data: *const RawDraw,
    count: usize,
}

impl RawDraws {
    /// # Safety
    /// If `count` is not 0, `data` must point to that many draws, which nobody changes during `'a`.
    unsafe fn get<'a>(self) -> &'a [RawDraw] {
        if self.count == 0 {
            return &[];
        }
        // SAFETY: promised by the caller; every bit pattern is a RawDraw.
        unsafe { slice::from_raw_parts(self.data, self.count) }
    }
}

impl From<&[RawDraw]> for RawDraws {
    fn from(draws: &[RawDraw]) -> Self {
        Self { data: draws.as_ptr(), count: draws.len() }
    }
}

/// The number of the first draw that has an unknown value, if there is one.
fn checked(draws: &[RawDraw]) -> Result<&[Draw], usize> {
    let is_known = |draw: &RawDraw| {
        RenderPassDescriptor::from_bytes(draw.descriptor).is_some()
            && draw.buffers.iter().all(|buffer| BufferUsage::from_u8(buffer.usage).is_some())
    };
    match draws.iter().position(|draw| !is_known(draw)) {
        Some(number) => Err(number),
        // SAFETY: both have the same layout, and all fields that do not allow every bit pattern
        // have just been checked.
        None => Ok(unsafe { slice::from_raw_parts(draws.as_ptr().cast(), draws.len()) }),
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawPass {
    kind: u8,
    clear: bool,
    draws: RawDraws,
}

#[repr(C)]
pub struct RawScene {
    shadows_enabled: bool,
    in_first_person_view: bool,
    hud_enabled: bool,
    current_debug_error_count: u32,
    last_observed_debug_error_count: u32,
    shadow: RawDraws,
    sky: RawDraws,
    world_opaque: RawDraws,
    world_cutout: RawDraws,
    surface_overlay: RawDraws,
    water: RawDraws,
    world_transparent: RawDraws,
    cockpit: RawDraws,
    hud: RawDraws,
}

const MAX_PASSES: usize = 9;

/// The part of a frame that `prs_frame_build` works out. C++ copies the rest from the scene.
#[repr(C)]
pub struct RawPlan {
    new_debug_errors: u32,
    pass_count: u32,
    passes: [RawPass; MAX_PASSES],
}

/// # Safety
/// The draws of `scene` must be readable; those of the result are the same.
#[no_mangle]
pub unsafe extern "C" fn prs_frame_build(scene: &RawScene) -> RawPlan {
    // SAFETY: promised by the caller.
    let draws = |draws: RawDraws| unsafe { draws.get() };
    let frame = build_frame(&SceneInputs {
        flags: SceneFlags {
            shadows_enabled: scene.shadows_enabled,
            in_first_person_view: scene.in_first_person_view,
            hud_enabled: scene.hud_enabled,
        },
        current_debug_error_count: scene.current_debug_error_count,
        last_observed_debug_error_count: scene.last_observed_debug_error_count,
        shadow_draws: draws(scene.shadow),
        sky_draws: draws(scene.sky),
        world_opaque_draws: draws(scene.world_opaque),
        world_cutout_draws: draws(scene.world_cutout),
        surface_overlay_draws: draws(scene.surface_overlay),
        water_draws: draws(scene.water),
        world_transparent_draws: draws(scene.world_transparent),
        cockpit_draws: draws(scene.cockpit),
        hud_draws: draws(scene.hud),
        ..Default::default()
    });
    let none = RawPass { kind: 0, clear: false, draws: (&[] as &[RawDraw]).into() };
    let mut passes = [none; MAX_PASSES];
    for (raw, pass) in passes.iter_mut().zip(&frame.passes) {
        *raw = RawPass { kind: pass.kind as u8, clear: pass.clear, draws: pass.draws.into() };
    }
    RawPlan {
        new_debug_errors: frame.new_debug_errors,
        pass_count: frame.passes.len() as u32,
        passes,
    }
}

#[repr(C)]
pub struct RawFrame {
    camera: CameraView,
    new_debug_errors: u32,
    last_debug_message: *const u8,
    last_debug_message_size: usize,
    passes: *const RawPass,
    pass_count: usize,
}

/// Gets the violations one by one: a rule, which is never freed, and a text with its size, which is
/// only valid during the call.
type Report = extern "C" fn(context: *mut c_void, *const c_char, *const u8, usize);

fn report(violations: impl IntoIterator<Item = Violation>, to: Report, context: *mut c_void) {
    for Violation { rule, detail } in violations {
        to(context, rule.as_ptr(), detail.as_ptr(), detail.len());
    }
}

/// # Safety
/// The passes, their draws and the message of `frame` must be readable.
#[no_mangle]
pub unsafe extern "C" fn prs_frame_validate(frame: &RawFrame, to: Report, context: *mut c_void) {
    let passes = match frame.pass_count {
        0 => &[],
        // SAFETY: promised by the caller.
        count => unsafe { slice::from_raw_parts(frame.passes, count) },
    };
    let last_debug_message = match frame.last_debug_message_size {
        0 => &[],
        // SAFETY: promised by the caller.
        size => unsafe { slice::from_raw_parts(frame.last_debug_message, size) },
    };
    let mut known = Vec::with_capacity(passes.len());
    for (i, raw) in passes.iter().enumerate() {
        // SAFETY: promised by the caller.
        let draws = checked(unsafe { raw.draws.get() });
        let (Some(kind), Ok(draws)) = (FramePassKind::from_u8(raw.kind), draws) else {
            let place = draws.map_or_else(|n| format!(".draw[{n}]"), |_| String::new());
            let detail = format!("pass[{i}]{place}: {}", UNKNOWN_VALUE.to_string_lossy()).into();
            return report([Violation { rule: c"I-06", detail }], to, context);
        };
        known.push(Pass { kind, clear: raw.clear, draws });
    }
    let frame = Frame {
        camera: frame.camera,
        passes: known,
        new_debug_errors: frame.new_debug_errors,
        last_debug_message,
        ..Default::default()
    };
    report(validate_frame(&frame), to, context);
}

#[no_mangle]
pub extern "C" fn prs_frame_detect_black(
    had_3d_content: bool,
    center_pixel: &[u8; 3],
    threshold: i32,
    to: Report,
    context: *mut c_void,
) {
    report(detect_black_frame(had_3d_content, *center_pixel, threshold), to, context);
}

#[no_mangle]
pub extern "C" fn prs_frame_detect_missing_meshes(
    draws: u32,
    without_mesh: u32,
    to: Report,
    context: *mut c_void,
) {
    report(detect_missing_mesh_handles(draws, without_mesh), to, context);
}

/// The viewports are x, y, width and height.
#[no_mangle]
pub extern "C" fn prs_frame_detect_viewport_mismatch(
    expected: &[i32; 4],
    live: &[i32; 4],
    tolerance: i32,
    to: Report,
    context: *mut c_void,
) {
    let viewport = |&[x, y, width, height]: &[i32; 4]| Viewport { x, y, width, height };
    report(detect_viewport_mismatch(viewport(expected), viewport(live), tolerance), to, context);
}

#[no_mangle]
pub extern "C" fn prs_frame_detect_bind_divergence(
    unit: i32,
    cached: u32,
    live: u32,
    to: Report,
    context: *mut c_void,
) {
    report(detect_bind_cache_divergence(unit, cached, live), to, context);
}

#[cfg(test)]
mod tests {
    use std::ffi::CStr;

    use super::*;

    extern "C" fn collect(to: *mut c_void, rule: *const c_char, detail: *const u8, size: usize) {
        // SAFETY: the test passes a Vec, and `report` a text and its size.
        let (all, rule, detail) = unsafe {
            (
                &mut *to.cast::<Vec<String>>(),
                CStr::from_ptr(rule),
                slice::from_raw_parts(detail, size),
            )
        };
        all.push(format!("{} {}", rule.to_string_lossy(), String::from_utf8_lossy(detail)));
    }

    #[test]
    fn unknown_values_are_reported() {
        // SAFETY: a RawDraw has only numbers.
        let mut draws: [RawDraw; 2] = unsafe { std::mem::zeroed() };
        draws[1].buffers[0].usage = 9;
        let mut pass = RawPass { kind: 3, clear: true, draws: draws.as_slice().into() };
        let validate = |pass: &RawPass| {
            let frame = RawFrame {
                camera: CameraView::default(),
                new_debug_errors: 0,
                last_debug_message: std::ptr::null(),
                last_debug_message_size: 0,
                passes: pass,
                pass_count: 1,
            };
            let mut all = Vec::<String>::new();
            // SAFETY: the pass and its draws live until the end of the test.
            unsafe { prs_frame_validate(&frame, collect, std::ptr::from_mut(&mut all).cast()) };
            all
        };
        assert_eq!(validate(&pass), ["I-06 pass[0].draw[1]: unknown value"]);
        pass.draws.count = 1;
        pass.kind = 77;
        assert_eq!(validate(&pass), ["I-06 pass[0]: unknown value"]);
    }
}
