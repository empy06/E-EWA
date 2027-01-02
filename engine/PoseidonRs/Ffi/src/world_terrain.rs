//! C interface to `poseidon_world::terrain` (`OcclusionPoly` and `Occlusion` buffer math).

use poseidon_core::math::Vector3;
use poseidon_world::terrain::{self, OcclusionPoly, MAX_POLY};

/// Build an [`OcclusionPoly`] from flat `(x, y, z)` vertex array.
///
/// # Safety
/// If `n > 0`, `verts` must point to at least `n * 3` readable `f32` elements.
unsafe fn poly_from_raw(verts: *const f32, n: usize) -> OcclusionPoly {
    if n == 0 || verts.is_null() {
        return OcclusionPoly::new();
    }
    let count = n.min(MAX_POLY);
    // SAFETY: promised by the caller.
    let raw = unsafe { std::slice::from_raw_parts(verts, count * 3) };
    let mut poly = OcclusionPoly::new();
    for chunk in raw.chunks_exact(3) {
        poly.add([chunk[0], chunk[1], chunk[2]]);
    }
    poly
}

/// Write an [`OcclusionPoly`] into flat `(x, y, z)` vertex array and return vertex count.
///
/// # Safety
/// `out_verts` must be writable for `cap * 3` `f32` elements (unless `cap == 0`).
unsafe fn poly_to_raw(poly: &OcclusionPoly, out_verts: *mut f32, cap: usize) -> usize {
    let count = poly.len().min(cap);
    if count == 0 || out_verts.is_null() {
        return count;
    }
    // SAFETY: promised by the caller.
    let dst = unsafe { std::slice::from_raw_parts_mut(out_verts, count * 3) };
    for (i, v) in poly.vertices().iter().take(count).enumerate() {
        dst[i * 3] = v[0];
        dst[i * 3 + 1] = v[1];
        dst[i * 3 + 2] = v[2];
    }
    count
}

/// Clip polygon against a single plane `normal . p + d >= 0`.
///
/// # Safety
/// `src_verts` must hold `src_n * 3` readable floats; `dst_verts` must hold `dst_cap * 3` writable
/// floats; `dst_n` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_poly_clip_plane(
    src_verts: *const f32,
    src_n: usize,
    nx: f32,
    ny: f32,
    nz: f32,
    d: f32,
    dst_verts: *mut f32,
    dst_cap: usize,
    dst_n: *mut usize,
) -> bool {
    // SAFETY: promised by the caller.
    let src = unsafe { poly_from_raw(src_verts, src_n) };
    let mut dst = OcclusionPoly::new();
    let changed = src.clip_plane(&mut dst, [nx, ny, nz], d);
    // SAFETY: promised by the caller.
    let written = unsafe { poly_to_raw(&dst, dst_verts, dst_cap) };
    if !dst_n.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *dst_n = written };
    }
    changed
}

/// Clip polygon in-place against the 6 frustum planes selected by `clip_flags`.
///
/// # Safety
/// `verts` must be readable and writable for `cap * 3` floats; `n` must be readable/writable.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_poly_clip(
    verts: *mut f32,
    n: *mut usize,
    cap: usize,
    c_near: f32,
    c_far: f32,
    clip_flags: u32,
) {
    if n.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let cur_n = unsafe { *n };
    // SAFETY: promised by the caller.
    let mut poly = unsafe { poly_from_raw(verts, cur_n) };
    poly.clip(c_near, c_far, clip_flags);
    // SAFETY: promised by the caller.
    let written = unsafe { poly_to_raw(&poly, verts, cap) };
    // SAFETY: promised by the caller.
    unsafe { *n = written };
}

/// Perspective-divide `(x, y)` by `z` for `n` vertices.
///
/// # Safety
/// `verts` must be readable and writable for `n * 3` floats.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_poly_perspective(verts: *mut f32, n: usize) {
    if n == 0 || verts.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let mut poly = unsafe { poly_from_raw(verts, n) };
    poly.perspective();
    // SAFETY: promised by the caller.
    unsafe { poly_to_raw(&poly, verts, n) };
}

/// Transform `n` vertices by row-major 3x4 affine matrix `m` (`12` floats).
///
/// # Safety
/// `verts` must be readable/writable for `n * 3` floats; `m` must hold 12 readable floats.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_poly_transform(verts: *mut f32, n: usize, m: *const f32) {
    if n == 0 || verts.is_null() || m.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let mat: [f32; 12] = unsafe { std::slice::from_raw_parts(m, 12).try_into().unwrap() };
    // SAFETY: promised by the caller.
    let mut poly = unsafe { poly_from_raw(verts, n) };
    poly.transform(&mat);
    // SAFETY: promised by the caller.
    unsafe { poly_to_raw(&poly, verts, n) };
}

/// Accumulate XY-plane volume and center-of-volume for polygon fan.
///
/// # Safety
/// `verts` must hold `n * 3` readable floats; `volume` and `cov` (3 floats) must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_poly_sum_xy_volume(
    verts: *const f32,
    n: usize,
    volume: *mut f32,
    cov: *mut f32,
) {
    if volume.is_null() || cov.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let poly = unsafe { poly_from_raw(verts, n) };
    // SAFETY: promised by the caller.
    let mut vol = unsafe { *volume };
    // SAFETY: promised by the caller.
    let cov_slice = unsafe { std::slice::from_raw_parts_mut(cov, 3) };
    let mut c = [cov_slice[0], cov_slice[1], cov_slice[2]];
    poly.sum_xy_volume(&mut vol, &mut c);
    // SAFETY: promised by the caller.
    unsafe { *volume = vol };
    cov_slice.copy_from_slice(&c);
}

/// Accumulate cross products of polygon fan edges relative to vertex 0.
///
/// # Safety
/// `verts` must hold `n * 3` readable floats; `sum` must hold 3 readable/writable floats.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_poly_sum_cross_products(
    verts: *const f32,
    n: usize,
    sum: *mut f32,
) {
    if sum.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let poly = unsafe { poly_from_raw(verts, n) };
    // SAFETY: promised by the caller.
    let sum_slice = unsafe { std::slice::from_raw_parts_mut(sum, 3) };
    let mut s = [sum_slice[0], sum_slice[1], sum_slice[2]];
    poly.sum_cross_products(&mut s);
    sum_slice.copy_from_slice(&s);
}

/// Accumulate vertex positions and count.
///
/// # Safety
/// `verts` must hold `n * 3` readable floats; `sum` (3 floats) and `count` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_poly_sum_positions(
    verts: *const f32,
    n: usize,
    sum: *mut f32,
    count: *mut i32,
) {
    if sum.is_null() || count.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let poly = unsafe { poly_from_raw(verts, n) };
    // SAFETY: promised by the caller.
    let sum_slice = unsafe { std::slice::from_raw_parts_mut(sum, 3) };
    let mut s = [sum_slice[0], sum_slice[1], sum_slice[2]];
    // SAFETY: promised by the caller.
    let mut c = unsafe { *count };
    poly.sum_positions(&mut s, &mut c);
    sum_slice.copy_from_slice(&s);
    // SAFETY: promised by the caller.
    unsafe { *count = c };
}

/// Fill occlusion buffer with `OCC_Z_FAR_FILL_BYTE` (`0x80`).
///
/// # Safety
/// `data` must be writable for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_clear(data: *mut i8, len: usize) {
    if len == 0 || data.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let buf = unsafe { std::slice::from_raw_parts_mut(data, len) };
    terrain::occ_clear(buf);
}

/// Render a span `[y_beg, y_beg + height)` inside a column slice of length `buf_len`.
///
/// # Safety
/// `col` must be readable and writable for `buf_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_render_span(
    col: *mut i8,
    buf_len: usize,
    y_beg: usize,
    height: usize,
    z: i8,
) {
    if buf_len == 0 || col.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let slice = unsafe { std::slice::from_raw_parts_mut(col, buf_len) };
    terrain::occ_render_span(slice, y_beg, height, z);
}

/// Rasterize a projected polygon into a column-major occlusion buffer.
///
/// # Safety
/// `data` must be writable for `w * h` bytes; `verts` must hold `n * 3` readable floats.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_render_projected_poly(
    data: *mut i8,
    w: usize,
    h: usize,
    w2: f32,
    h2: f32,
    verts: *const f32,
    n: usize,
) {
    let Some(len) = w.checked_mul(h) else {
        return;
    };
    if len == 0 || data.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let buf = unsafe { std::slice::from_raw_parts_mut(data, len) };
    // SAFETY: promised by the caller.
    let poly = unsafe { poly_from_raw(verts, n) };
    terrain::occ_render_projected_poly(buf, w, h, w2, h2, &poly);
}

/// Rasterize a single projected triangle into a column-major occlusion buffer.
///
/// # Safety
/// `data` must be writable for `w * h` bytes; `vip`, `vlp`, `vrp` must each hold 3 floats.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_render_tri(
    data: *mut i8,
    w: usize,
    h: usize,
    w2: f32,
    h2: f32,
    vip: *const f32,
    vlp: *const f32,
    vrp: *const f32,
) {
    let Some(len) = w.checked_mul(h) else {
        return;
    };
    if len == 0 || data.is_null() || vip.is_null() || vlp.is_null() || vrp.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let buf = unsafe { std::slice::from_raw_parts_mut(data, len) };
    // SAFETY: promised by the caller.
    let a: [f32; 3] = unsafe { std::slice::from_raw_parts(vip, 3).try_into().unwrap() };
    // SAFETY: promised by the caller.
    let b: [f32; 3] = unsafe { std::slice::from_raw_parts(vlp, 3).try_into().unwrap() };
    // SAFETY: promised by the caller.
    let c: [f32; 3] = unsafe { std::slice::from_raw_parts(vrp, 3).try_into().unwrap() };
    terrain::occ_render_tri(buf, w, h, w2, h2, a, b, c);
}

/// Test a `rect_w x rect_h` rectangle starting at `col` with column stride `buf_h`.
///
/// # Safety
/// `col` must point to enough readable bytes for the requested rectangle.
#[no_mangle]
pub unsafe extern "C" fn prs_occ_test_rect(
    col: *const i8,
    buf_h: usize,
    rect_w: usize,
    rect_h: usize,
    max_z: i8,
) -> bool {
    if col.is_null() || rect_w == 0 || rect_h == 0 || buf_h == 0 {
        return false;
    }
    let Some(span) = (rect_w - 1).checked_mul(buf_h).and_then(|v| v.checked_add(rect_h)) else {
        return false;
    };
    // SAFETY: promised by the caller.
    let slice = unsafe { std::slice::from_raw_parts(col, span) };
    terrain::occ_test_rect(slice, buf_h, 0, rect_w, rect_h, max_z)
}

/// Test a projected screen-space bounding box against the occlusion buffer.
///
/// # Safety
/// `data` must hold `w * h` readable bytes.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn prs_occ_test_projected_bbox(
    data: *const i8,
    w: usize,
    h: usize,
    w2: f32,
    h2: f32,
    min_x: f32,
    min_y: f32,
    min_z: f32,
    max_x: f32,
    max_y: f32,
    max_z: f32,
) -> bool {
    let Some(len) = w.checked_mul(h) else {
        return false;
    };
    if len == 0 || data.is_null() {
        return false;
    }
    // SAFETY: promised by the caller.
    let buf = unsafe { std::slice::from_raw_parts(data, len) };
    terrain::occ_test_projected_bbox(
        buf,
        w,
        h,
        w2,
        h2,
        [min_x, min_y, min_z],
        [max_x, max_y, max_z],
    )
}

/// Test a clip-space point against the occlusion buffer.
///
/// # Safety
/// `data` must hold `w * h` readable bytes.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn prs_occ_test_point(
    data: *const i8,
    w: usize,
    h: usize,
    w2: f32,
    h2: f32,
    px: f32,
    py: f32,
    pz: f32,
) -> bool {
    let Some(len) = w.checked_mul(h) else {
        return false;
    };
    if len == 0 || data.is_null() {
        return false;
    }
    // SAFETY: promised by the caller.
    let buf = unsafe { std::slice::from_raw_parts(data, len) };
    terrain::occ_test_point(buf, w, h, w2, h2, [px, py, pz])
}

/// Sample visibility fraction over `[x - size_x, x + size_x] x [y - size_y, y + size_y]`.
///
/// # Safety
/// `data` must hold `w * h` readable bytes.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn prs_occ_sample_coverage(
    data: *const i8,
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    size_x: i32,
    size_y: i32,
    nearest_z: i8,
) -> f32 {
    let Some(len) = w.checked_mul(h) else {
        return 0.0;
    };
    if len == 0 || data.is_null() {
        return 0.0;
    }
    // SAFETY: promised by the caller.
    let buf = unsafe { std::slice::from_raw_parts(data, len) };
    terrain::occ_sample_coverage(buf, w, h, x, y, size_x, size_y, nearest_z)
}

#[no_mangle]
pub extern "C" fn prs_calculate_gradient(gradient: f32) -> i32 {
    terrain::calculate_gradient(gradient)
}

#[no_mangle]
pub extern "C" fn prs_max_gradient(grad_x: f32, grad_z: f32) -> f32 {
    terrain::max_gradient(grad_x, grad_z)
}

#[no_mangle]
pub extern "C" fn prs_sensor_set_visibility(vis: f32) -> u8 {
    terrain::sensor_set_visibility(vis)
}

#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn prs_calculate_bump(
    bump00: f32,
    bump01: f32,
    bump10: f32,
    bump11: f32,
    x_frac: f32,
    z_frac: f32,
    roughness: f32,
    bumpy: f32,
) -> f32 {
    terrain::calculate_bump(bump00, bump01, bump10, bump11, x_frac, z_frac, roughness, bumpy)
}

#[no_mangle]
pub extern "C" fn prs_surface_y_cell(
    y00: f32,
    y01: f32,
    y10: f32,
    y11: f32,
    x_in: f32,
    z_in: f32,
    inv_terrain_grid: f32,
) -> terrain::SurfaceYResult {
    terrain::surface_y_cell(y00, y01, y10, y11, x_in, z_in, inv_terrain_grid)
}

#[no_mangle]
pub extern "C" fn prs_compute_segment_lod(
    seg_x_beg: i32,
    seg_z_beg: i32,
    cam_x: f32,
    cam_z: f32,
    land_grid: f32,
    max_n: i32,
) -> i32 {
    terrain::compute_segment_lod(seg_x_beg, seg_z_beg, cam_x, cam_z, land_grid, max_n)
}

#[no_mangle]
pub extern "C" fn prs_compute_lod_thresholds(land_grid: f32, max_n: i32) -> terrain::LodThresholds {
    terrain::compute_lod_thresholds(land_grid, max_n)
}

#[no_mangle]
pub extern "C" fn prs_compute_lod_stride(lod_level: i32, subdivision_level: i32) -> i32 {
    terrain::compute_lod_stride(lod_level, subdivision_level)
}

#[no_mangle]
pub extern "C" fn prs_compute_effective_subdiv_count(
    subdivision_level: i32,
    lod_level: i32,
) -> i32 {
    terrain::compute_effective_subdiv_count(subdivision_level, lod_level)
}

#[no_mangle]
pub extern "C" fn prs_compute_vertex_count(
    seg_size: i32,
    subdivision_level: i32,
    lod_level: i32,
) -> i32 {
    terrain::compute_vertex_count(seg_size, subdivision_level, lod_level)
}

#[no_mangle]
pub extern "C" fn prs_align_to_segment_beg(coord: i32) -> i32 {
    terrain::align_to_segment_beg(coord)
}

#[no_mangle]
pub extern "C" fn prs_align_to_segment_end(coord: i32) -> i32 {
    terrain::align_to_segment_end(coord)
}

#[no_mangle]
pub extern "C" fn prs_estimate_cache_size(horizont_z: f32, land_grid: f32) -> i32 {
    terrain::estimate_cache_size(horizont_z, land_grid)
}

#[no_mangle]
pub extern "C" fn prs_compute_terrain_normal(
    x_delta: f32,
    z_delta: f32,
    terrain_grid: f32,
    lod_stride: i32,
) -> terrain::LodVec3 {
    terrain::compute_terrain_normal(x_delta, z_delta, terrain_grid, lod_stride)
}

#[no_mangle]
pub extern "C" fn prs_short_to_height_lod(val: i16) -> f32 {
    terrain::short_to_height_lod(val)
}

#[no_mangle]
pub extern "C" fn prs_height_to_short_lod(val: f32) -> i16 {
    terrain::height_to_short_lod(val)
}

#[no_mangle]
pub extern "C" fn prs_interpolate_height(
    x_in: f32,
    z_in: f32,
    y00: f32,
    y01: f32,
    y10: f32,
    y11: f32,
) -> f32 {
    terrain::interpolate_height(x_in, z_in, y00, y01, y10, y11)
}

#[no_mangle]
pub extern "C" fn prs_interpolate_height_derivatives(
    x_in: f32,
    z_in: f32,
    y00: f32,
    y01: f32,
    y10: f32,
    y11: f32,
    inv_terrain_grid: f32,
) -> terrain::HeightDerivatives {
    terrain::interpolate_height_derivatives(x_in, z_in, y00, y01, y10, y11, inv_terrain_grid)
}

/// Convert flat `(x, y, z)` float triples into a `Vec<Vector3>`.
///
/// # Safety
/// If `count > 0`, `positions` must point to at least `count * 3` readable `f32` elements.
unsafe fn road_positions_from_raw(positions: *const f32, count: usize) -> Vec<Vector3> {
    if count == 0 || positions.is_null() {
        return Vec::new();
    }
    // SAFETY: promised by the caller.
    let raw = unsafe { std::slice::from_raw_parts(positions, count * 3) };
    raw.chunks_exact(3).map(|c| Vector3::new(c[0], c[1], c[2])).collect()
}

/// Compute `RoadLink::GetCenter()` over `count` flat `(x, y, z)` positions.
///
/// # Safety
/// If `count > 0`, `positions` must point to at least `count * 3` readable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_road_link_center(
    positions: *const f32,
    count: usize,
) -> terrain::LodVec3 {
    // SAFETY: promised by the caller.
    let pts = unsafe { road_positions_from_raw(positions, count) };
    let c = terrain::road_link_center(&pts);
    terrain::LodVec3 { x: c.x, y: c.y, z: c.z }
}

/// Compute `RoadLink::NearestConnectionDist2(pos)` over `count` flat `(x, y, z)` positions.
///
/// # Safety
/// If `count > 0`, `positions` must point to at least `count * 3` readable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_road_link_nearest_connection_dist2(
    positions: *const f32,
    count: usize,
    pos_x: f32,
    pos_y: f32,
    pos_z: f32,
) -> f32 {
    // SAFETY: promised by the caller.
    let pts = unsafe { road_positions_from_raw(positions, count) };
    terrain::road_link_nearest_connection_dist2(&pts, Vector3::new(pos_x, pos_y, pos_z))
}

#[no_mangle]
pub extern "C" fn prs_road_cost(fx: f32, fy: f32, fz: f32, tx: f32, ty: f32, tz: f32) -> f32 {
    terrain::road_cost(Vector3::new(fx, fy, fz), Vector3::new(tx, ty, tz))
}

#[no_mangle]
pub extern "C" fn prs_road_heur(fx: f32, fy: f32, fz: f32, tx: f32, ty: f32, tz: f32) -> f32 {
    terrain::road_heur(Vector3::new(fx, fy, fz), Vector3::new(tx, ty, tz))
}

/// # Safety
/// If non-null, `some_change` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_avoid_steep_change(val: i32, x: i32, some_change: *mut bool) -> i32 {
    if some_change.is_null() {
        let mut dummy = false;
        return terrain::avoid_steep_change(val, x, &mut dummy);
    }
    // SAFETY: caller promises `some_change` is valid and writable.
    let flag = unsafe { &mut *some_change };
    terrain::avoid_steep_change(val, x, flag)
}

#[no_mangle]
pub extern "C" fn prs_cmp_mountains(v0_y: f32, v1_y: f32) -> i32 {
    terrain::cmp_mountains(v0_y, v1_y)
}

#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn prs_sensor_unimportance(
    visible_size: f32,
    from_x: f32,
    from_y: f32,
    from_z: f32,
    to_x: f32,
    to_y: f32,
    to_z: f32,
) -> f32 {
    terrain::sensor_unimportance(
        visible_size,
        Vector3::new(from_x, from_y, from_z),
        Vector3::new(to_x, to_y, to_z),
    )
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoadListCell {
    pub x: i32,
    pub z: i32,
}

#[no_mangle]
pub extern "C" fn prs_select_road_list_cell(
    x: f32,
    z: f32,
    inv_land_grid: f32,
    land_range_mask: i32,
) -> RoadListCell {
    let (cx, cz) = terrain::select_road_list_cell(x, z, inv_land_grid, land_range_mask);
    RoadListCell { x: cx, z: cz }
}
