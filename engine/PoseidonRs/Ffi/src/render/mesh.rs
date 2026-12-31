//! Tables of vertices and polygons. The arrays belong to C++; every function borrows them until it
//! returns or, where it says so, until it calls back.

use std::ffi::c_void;

use poseidon_core::math::{Matrix4, Plane, Vector3};
use poseidon_render::mesh::*;

use super::shadow::elements;

const _: () = assert!(size_of::<Vector3>() == 12 && size_of::<Matrix4>() == 48);
const _: () = assert!(size_of::<Plane>() == 16 && size_of::<Frustum>() == 28);
const _: () = assert!(size_of::<ScreenVertex>() == 40 && size_of::<NewVertex>() == 40);
const _: () = assert!(size_of::<Vertex>() == 36 && size_of::<Cut>() == 48);

/// The arrays of a `VertexTable`; what is not needed may be null.
#[repr(C)]
pub struct RawVertices {
    positions: *const Vector3,
    normals: *const Vector3,
    flags: *const u32,
    uvs: *const Uv,
    count: i32,
}

impl RawVertices {
    /// # Safety
    /// Every array must be null or readable for `count` elements that stay unchanged for `'a`.
    pub(super) unsafe fn get<'a>(&self) -> Vertices<'a> {
        // SAFETY: promised by the caller.
        unsafe {
            Vertices {
                positions: elements(self.positions, self.count),
                normals: elements(self.normals, self.count),
                flags: elements(self.flags, self.count),
                uvs: elements(self.uvs, self.count),
            }
        }
    }
}

/// # Safety
/// `flags` must be null or readable for `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_vertices_hints(
    flags: *const u32,
    count: i32,
    any: &mut u32,
    all: &mut u32,
) {
    // SAFETY: promised by the caller.
    (*any, *all) = hints(unsafe { elements(flags, count) });
}

/// # Safety
/// `points` must be null or readable for `count` points.
#[no_mangle]
pub unsafe extern "C" fn prs_vertices_min_max(
    points: *const Vector3,
    count: i32,
    result: &mut [Vector3; 2],
) {
    // SAFETY: promised by the caller.
    *result = min_max(unsafe { elements(points, count) });
}

/// # Safety
/// `points` must be null or readable for `count` points.
#[no_mangle]
pub unsafe extern "C" fn prs_vertices_radius(
    points: *const Vector3,
    count: i32,
    center: Vector3,
) -> f32 {
    // SAFETY: promised by the caller.
    radius(unsafe { elements(points, count) }, center)
}

/// # Safety
/// The arrays of `vertices` must be readable, and `points` be null or readable for `point_count`
/// numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_vertices_find(
    vertices: &RawVertices,
    vertex: &Vertex,
    points: *const i16,
    point_count: i32,
    point: i32,
    position_precision: f32,
    normal_precision: f32,
) -> i32 {
    // SAFETY: promised by the caller.
    let (vertices, points) =
        unsafe { (vertices.get(), (!points.is_null()).then(|| elements(points, point_count))) };
    let found = vertices.find(vertex, points, point, position_precision, normal_precision);
    found.and_then(|found| i32::try_from(found).ok()).unwrap_or(-1)
}

/// # Safety
/// The arrays of `vertices` must be readable, and `candidates` be null or readable for
/// `candidate_count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_vertices_find_candidate(
    vertices: &RawVertices,
    candidates: *const i32,
    candidate_count: i32,
    uv: Uv,
    flags: u32,
) -> i32 {
    // SAFETY: promised by the caller.
    let (vertices, candidates) = unsafe { (vertices.get(), elements(candidates, candidate_count)) };
    vertices.find_candidate(candidates, uv, flags).unwrap_or(-1)
}

#[repr(C)]
pub struct RawPolygon {
    corners: *const i16,
    count: i32,
    points: *const Vector3,
    point_count: i32,
}

impl RawPolygon {
    /// # Safety
    /// `corners` must be null or readable for `count` numbers, and `points` for `point_count`
    /// points, which stay unchanged for `'a`.
    unsafe fn get<'a>(&self) -> Polygon<'a> {
        // SAFETY: promised by the caller.
        unsafe {
            Polygon {
                corners: elements(self.corners, self.count),
                points: elements(self.points, self.point_count),
            }
        }
    }
}

/// # Safety
/// The arrays of `polygon` must be readable; so for all functions with one.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_normal(polygon: &RawPolygon) -> Vector3 {
    // SAFETY: promised by the caller.
    unsafe { polygon.get() }.normal()
}

/// # Safety
/// As for `prs_polygon_normal`.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_plane(polygon: &RawPolygon) -> Plane {
    // SAFETY: promised by the caller.
    unsafe { polygon.get() }.plane()
}

/// # Safety
/// As for `prs_polygon_normal`.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_plane_distance(polygon: &RawPolygon, normal: Vector3) -> f32 {
    // SAFETY: promised by the caller.
    unsafe { polygon.get() }.plane_distance(normal)
}

/// # Safety
/// As for `prs_polygon_normal`.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_double_area(polygon: &RawPolygon) -> f32 {
    // SAFETY: promised by the caller.
    unsafe { polygon.get() }.double_area()
}

/// # Safety
/// As for `prs_polygon_normal`.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_area(polygon: &RawPolygon) -> f32 {
    // SAFETY: promised by the caller.
    unsafe { polygon.get() }.area()
}

/// # Safety
/// As for `prs_polygon_normal`.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_area_from_top(polygon: &RawPolygon) -> f32 {
    // SAFETY: promised by the caller.
    unsafe { polygon.get() }.area_from_top()
}

/// # Safety
/// `corners` must be null or readable for `count` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_double_uv_area(corners: *const Uv, count: i32) -> f32 {
    // SAFETY: promised by the caller.
    double_uv_area(unsafe { elements(corners, count) })
}

#[no_mangle]
pub extern "C" fn prs_polygon_is_back(a: Vector3, b: Vector3, c: Vector3) -> bool {
    is_back_face([a, b, c])
}

/// # Safety
/// As for `prs_polygon_normal`.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_is_inside(polygon: &RawPolygon, position: Vector3) -> bool {
    // SAFETY: promised by the caller.
    unsafe { polygon.get() }.is_inside_from_top(position)
}

/// # Safety
/// As for `prs_polygon_normal`.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_height(
    polygon: &RawPolygon,
    normal: Vector3,
    position: Vector3,
    result: &mut Height,
) -> bool {
    // SAFETY: promised by the caller.
    let height = unsafe { polygon.get() }.height_at(normal, position);
    if let Some(height) = height {
        *result = height;
    }
    height.is_some()
}

/// # Safety
/// As for `prs_polygon_normal`.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_distance2(polygon: &RawPolygon, position: Vector3) -> f32 {
    // SAFETY: promised by the caller.
    unsafe { polygon.get() }.distance2_from_top(position)
}

/// Returns false if there is no animation.
#[no_mangle]
pub extern "C" fn prs_animation_frame(phase: f32, count: i32, frame: &mut i32) -> bool {
    let result = animation_frame(phase, count);
    *frame = result.unwrap_or(0);
    result.is_some()
}

/// The arrays of a `TLVertexTable`.
#[repr(C)]
pub struct RawTable {
    points: *const Vector3,
    vertices: *const ScreenVertex,
    count: i32,
}

/// The corners of a polygon of a table and the flags of their vertices.
#[repr(C)]
pub struct RawCorners {
    corners: *const i16,
    flags: *const u32,
    count: i32,
}

impl RawCorners {
    /// # Safety
    /// Both arrays must be null or readable for `count` numbers.
    unsafe fn get(&self) -> Vec<Corner> {
        // SAFETY: promised by the caller.
        let (corners, flags) =
            unsafe { (elements(self.corners, self.count), elements(self.flags, self.count)) };
        let corner = |(&index, &flags): (&i16, &u32)| Corner { index: index.into(), flags };
        corners.iter().zip(flags).map(corner).collect()
    }
}

/// Where a polygon goes.
#[repr(C)]
pub struct RawResult {
    count: i32,
    corners: [i16; MAX_CORNERS],
}

impl RawResult {
    fn set(&mut self, corners: impl ExactSizeIterator<Item = i16>) {
        self.count = corners.len().min(MAX_CORNERS) as i32;
        self.corners.iter_mut().zip(corners).for_each(|(to, corner)| *to = corner);
    }

    /// Numbers of vertices are short in C++, so those above 32767 become negative there, too.
    fn set_corners(&mut self, corners: &[Corner]) {
        self.set(corners.iter().map(|corner| corner.index as i16));
    }
}

type AddVertex = unsafe extern "C" fn(context: *mut c_void, vertex: &NewVertex);

/// Lets `work` cut a polygon and gives the new vertices to `add`.
///
/// # Safety
/// The arrays of both must be readable until `add` is called for the first time, and `add` must
/// accept `context`.
unsafe fn cut_table<R>(
    table: &RawTable,
    corners: &RawCorners,
    add: AddVertex,
    context: *mut c_void,
    work: impl FnOnce(&mut Cutter, &[Corner]) -> R,
) -> R {
    let (result, new) = {
        // SAFETY: promised by the caller. Nothing refers to the arrays after this block.
        let (table, corners) = unsafe {
            let points = elements(table.points, table.count);
            let vertices = elements(table.vertices, table.count);
            (Table { points, vertices }, corners.get())
        };
        let mut cutter = Cutter::new(table);
        (work(&mut cutter, &corners), cutter.into_new())
    };
    for vertex in &new {
        // SAFETY: promised by the caller.
        unsafe { add(context, vertex) };
    }
    result
}

/// Returns false, without a result, if there is nothing to do.
///
/// # Safety
/// The arrays of `table` and `corners` must be readable until `add` is called for the first time,
/// and `add` must accept `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_clip(
    table: &RawTable,
    corners: &RawCorners,
    frustum: &Frustum,
    planes: u32,
    by_position: bool,
    add: AddVertex,
    context: *mut c_void,
    result: &mut RawResult,
) -> bool {
    let clip = |cutter: &mut Cutter, corners: &[Corner]| match by_position {
        true => Some(cutter.check_clip(corners, frustum, planes)),
        false => cutter.clip(corners, frustum, planes),
    };
    // SAFETY: promised by the caller.
    let clipped = unsafe { cut_table(table, corners, add, context, clip) };
    if let Some(clipped) = &clipped {
        result.set_corners(clipped);
    }
    clipped.is_some()
}

/// # Safety
/// As for `prs_polygon_clip`.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_split(
    table: &RawTable,
    corners: &RawCorners,
    plane: &Plane,
    add: AddVertex,
    context: *mut c_void,
    inside: &mut RawResult,
    outside: &mut RawResult,
) {
    let split = |cutter: &mut Cutter, corners: &[Corner]| cutter.split(corners, plane);
    // SAFETY: promised by the caller.
    let parts = unsafe { cut_table(table, corners, add, context, split) };
    inside.set_corners(&parts[0]);
    outside.set_corners(&parts[1]);
}

/// # Safety
/// The arrays of `corners` must be readable, `points` be null or writable for `point_count` points,
/// and `surface` must accept `context` and leave these arrays alone.
#[no_mangle]
pub unsafe extern "C" fn prs_polygon_fit(
    corners: &RawCorners,
    points: *mut Vector3,
    point_count: i32,
    to_world: &Matrix4,
    to_view: &Matrix4,
    y: f32,
    surface: unsafe extern "C" fn(context: *const c_void, x: f32, z: f32) -> f32,
    context: *const c_void,
) {
    // SAFETY: promised by the caller.
    let (corners, points) = unsafe { (corners.get(), elements_mut(points, point_count)) };
    // SAFETY: promised by the caller.
    let surface = |x, z| unsafe { surface(context, x, z) };
    fit_to_landscape(&corners, points, to_world, to_view, y, surface);
}

/// The elements at `data`, or none if it is null or `count` is not above 0.
///
/// # Safety
/// `data` must be null or belong to the caller for `count` elements during `'a`.
pub(super) unsafe fn elements_mut<'a, T>(data: *mut T, count: i32) -> &'a mut [T] {
    match usize::try_from(count) {
        // SAFETY: promised by the caller.
        Ok(count) if !data.is_null() => unsafe { std::slice::from_raw_parts_mut(data, count) },
        _ => &mut [],
    }
}

/// The parts of a polygon of a shape. Its corners cannot make more cuts than it has corners.
#[repr(C)]
pub struct RawParts {
    inside: RawResult,
    outside: RawResult,
    cut_count: i32,
    cuts: [Cut; MAX_CORNERS],
}

impl RawParts {
    fn set(&mut self, parts: &Parts) {
        self.inside.set(parts.inside.iter().copied());
        self.outside.set(parts.outside.iter().copied());
        self.cut_count = parts.cuts.len().min(MAX_CORNERS) as i32;
        self.cuts.iter_mut().zip(&parts.cuts).for_each(|(to, cut)| *to = *cut);
    }
}

/// The first corners, as many as a polygon can have.
///
/// # Safety
/// `corners` must be null or readable for `count` numbers, which stay unchanged for `'a`.
unsafe fn shape_corners<'a>(corners: *const i16, count: i32) -> &'a [i16] {
    // SAFETY: promised by the caller.
    unsafe { elements(corners, count.min(MAX_CORNERS as i32)) }
}

/// # Safety
/// `corners` must be null or readable for `count` numbers, and so must the arrays of `vertices`.
#[no_mangle]
pub unsafe extern "C" fn prs_shape_split(
    corners: *const i16,
    count: i32,
    vertices: &RawVertices,
    to_world: &Matrix4,
    plane: &Plane,
    result: &mut RawParts,
) {
    // SAFETY: promised by the caller.
    let (corners, vertices) = unsafe { (shape_corners(corners, count), vertices.get()) };
    result.set(&split(corners, vertices, to_world, plane));
}

/// # Safety
/// As for `prs_shape_split`.
#[no_mangle]
pub unsafe extern "C" fn prs_shape_split_uv(
    corners: *const i16,
    count: i32,
    vertices: &RawVertices,
    line: &[f32; 3],
    result: &mut RawParts,
) {
    // SAFETY: promised by the caller.
    let (corners, vertices) = unsafe { (shape_corners(corners, count), vertices.get()) };
    result.set(&split_uv(corners, vertices, *line));
}

/// Returns how often a face did not fit into the list of a point.
///
/// # Safety
/// `ends` must be null or readable for `face_count` numbers, `points` readable and `result`
/// writable for `corner_count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_neighbours(
    ends: *const i32,
    face_count: i32,
    points: *const i16,
    corner_count: i32,
    point_count: i32,
    result: *mut i16,
) -> u32 {
    // SAFETY: promised by the caller.
    let (faces, result) = unsafe {
        let (ends, numbers) = (elements(ends, face_count), elements(points, corner_count));
        (Faces { ends, numbers }, elements_mut(result, corner_count))
    };
    let Neighbours { faces, too_complex } =
        neighbours(faces, usize::try_from(point_count).unwrap_or(0));
    result.iter_mut().zip(faces).for_each(|(to, face)| *to = face);
    too_complex
}

/// Replaces the numbers of faces by their positions in `component`.
///
/// # Safety
/// `component` must be null or readable for `component_count` numbers, and `faces` null or writable
/// for `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_in_component(
    component: *const i16,
    component_count: i32,
    faces: *mut i16,
    count: i32,
) {
    // SAFETY: promised by the caller.
    let (component, faces) =
        unsafe { (elements(component, component_count), elements_mut(faces, count)) };
    let result = component_neighbours(faces, component);
    faces.iter_mut().zip(result).for_each(|(to, face)| *to = face);
}
