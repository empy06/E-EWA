use poseidon_render::shadow::{self, *};

const _: () = assert!(size_of::<Vec3>() == 12 && size_of::<Mat4>() == 64);
const _: () = assert!(size_of::<Tri>() == 36 && size_of::<OrthoFit>() == 88);
const _: () = assert!(size_of::<CascadeBuildParams>() == 116);
const _: () = assert!(size_of::<CascadeSet>() == 296);

/// The elements at `data`, or none if it is null or `count` is not above 0.
///
/// # Safety
/// `data` must be null or readable for `count` elements that stay unchanged for `'a`.
pub(super) unsafe fn elements<'a, T>(data: *const T, count: i32) -> &'a [T] {
    match usize::try_from(count) {
        // SAFETY: promised by the caller.
        Ok(count) if !data.is_null() => unsafe { std::slice::from_raw_parts(data, count) },
        _ => &[],
    }
}

#[no_mangle]
pub extern "C" fn prs_shadow_light_view(sun_dir: Vec3, up: Vec3) -> Mat4 {
    light_view(sun_dir, up)
}

/// # Safety
/// `points` must be null or readable for `count` points.
#[no_mangle]
pub unsafe extern "C" fn prs_shadow_fit_ortho(
    light_view: &Mat4,
    points: *const Vec3,
    count: i32,
) -> OrthoFit {
    // SAFETY: promised by the caller.
    fit_ortho(light_view, unsafe { elements(points, count) })
}

#[no_mangle]
pub extern "C" fn prs_shadow_snap(fit: &OrthoFit, resolution: i32) -> OrthoFit {
    snap_to_texel_grid(fit, resolution)
}

#[no_mangle]
pub extern "C" fn prs_shadow_bias(normal: Vec3, light_dir: Vec3, texel_world_size: f32) -> Bias {
    shadow_bias(normal, light_dir, texel_world_size)
}

/// # Safety
/// `depth` must be readable for `depth_size` numbers, or `depth_size` be 0.
#[no_mangle]
pub unsafe extern "C" fn prs_shadow_sample(
    depth: *const f32,
    depth_size: usize,
    width: i32,
    height: i32,
    light_vp: &Mat4,
    p: Vec3,
    depth_bias: f32,
    pcf_radius: i32,
) -> f32 {
    let depth = match depth_size {
        0 => &[],
        // SAFETY: promised by the caller.
        _ => unsafe { std::slice::from_raw_parts(depth, depth_size) },
    };
    sample_shadow(&DepthMap { width, height, depth }, light_vp, p, depth_bias, pcf_radius)
}

/// # Safety
/// `tris` must be null or readable for `count` triangles, and `depth` writable for `resolution`
/// squared numbers, which are the map so far.
#[no_mangle]
pub unsafe extern "C" fn prs_shadow_raster(
    tris: *const Tri,
    count: i32,
    light_vp: &Mat4,
    resolution: i32,
    depth: *mut f32,
) {
    let size = usize::try_from(resolution).unwrap_or(0);
    if size == 0 {
        return;
    }
    // SAFETY: promised by the caller.
    let (tris, depth) =
        unsafe { (elements(tris, count), std::slice::from_raw_parts_mut(depth, size * size)) };
    raster_depth_into(tris, light_vp, resolution, depth);
}

#[no_mangle]
pub extern "C" fn prs_shadow_cascades(params: &CascadeBuildParams, tiered: bool) -> CascadeSet {
    if tiered {
        shadow::build_shadow_cascades_tiered(params)
    } else {
        shadow::build_shadow_cascades(params)
    }
}
