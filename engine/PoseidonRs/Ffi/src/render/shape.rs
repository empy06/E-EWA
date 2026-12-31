//! Shapes: their faces, vertices and levels of detail. As for tables, the arrays belong to C++.

use std::ffi::{c_char, c_void};

use poseidon_core::math::{Matrix3, Matrix4, Plane, Vector3};
use poseidon_render::color::Color;
use poseidon_render::mesh::{Frustum, NewVertex, ScreenVertex, Table, Uv, Vertex};
use poseidon_render::shape::clip::{self, Clipper};
use poseidon_render::shape::faces::{Faces, FacesMut, Layout, NewFaces, Texture};
use poseidon_render::shape::ground::{self, lay_on_ground, Grid, VerticesMut};
use poseidon_render::shape::levels::{self, Levels, SpecialLevels};
use poseidon_render::shape::order::VertexArrays;
use poseidon_render::shape::rules::{Occlusion, OcclusionProperties};
use poseidon_render::shape::sections::{find_sections, rows, split_section, Selection};
use poseidon_render::shape::{body, load, merge, order, phases, rules, shadow, surface};

use super::mesh::{elements_mut, RawVertices};
use super::shadow::elements;

const _: () = assert!(size_of::<body::Mass>() == 56 && size_of::<Color>() == 16);

/// The faces of a `FaceArray`. All sizes are in bytes.
#[repr(C)]
pub struct RawFaces {
    data: *mut i16,
    size: i32,
    /// Where the corners of a face start, and its size without them.
    corners: i32,
    face_size: i32,
}

impl RawFaces {
    fn layout(&self) -> Layout {
        let words = |bytes: i32| usize::try_from(bytes).unwrap_or(0) / 2;
        Layout { corners: words(self.corners), size: words(self.face_size) }
    }

    /// # Safety
    /// `data` must be null or aligned for `i16` and readable for `size` bytes, which stay
    /// unchanged for `'a`.
    pub(super) unsafe fn get<'a>(&self) -> Faces<'a> {
        // SAFETY: promised by the caller.
        Faces::new(unsafe { elements(self.data, self.size / 2) }, self.layout())
    }

    /// # Safety
    /// `data` must be null or aligned for `i16` and belong to the caller for `size` bytes during
    /// `'a`.
    pub(super) unsafe fn get_mut<'a>(&self) -> FacesMut<'a> {
        // SAFETY: promised by the caller.
        FacesMut::new(unsafe { elements_mut(self.data, self.size / 2) }, self.layout())
    }
}

type ColorOf = unsafe extern "C" fn(texture: Texture) -> Color;
type Logical = unsafe extern "C" fn(texture: Texture, uv: Uv) -> Uv;

/// # Safety
/// `faces` must be readable, `points` be null or readable for `point_count` points, and `color_of`
/// must accept the textures of the faces.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_colors(
    faces: &RawFaces,
    points: *const Vector3,
    point_count: i32,
    color_of: ColorOf,
    result: &mut [u32; 2],
) {
    // SAFETY: promised by the caller.
    let (faces, points) = unsafe { (faces.get(), elements(points, point_count)) };
    // SAFETY: promised by the caller.
    let color_of = |texture| unsafe { color_of(texture) };
    *result = surface::average_colors(faces, points, color_of).map(|color| color.0);
}

/// # Safety
/// `faces` must be writable, `textures` and `uvs` be null or readable for their numbers of
/// elements, and `logical` must accept the textures of the faces.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_clamp(
    faces: &RawFaces,
    textures: *const Texture,
    texture_count: i32,
    uvs: *const Uv,
    uv_count: i32,
    logical: Logical,
) -> bool {
    // SAFETY: promised by the caller.
    let (mut faces, textures, uvs) =
        unsafe { (faces.get_mut(), elements(textures, texture_count), elements(uvs, uv_count)) };
    // SAFETY: promised by the caller.
    let logical = |texture, uv| unsafe { logical(texture, uv) };
    surface::clamp_textures(&mut faces, textures, uvs, logical)
}

/// # Safety
/// `faces` and the positions and texture coordinates of `vertices` must be readable, `textures`
/// be null or readable and `areas` be null or writable for `texture_count` elements, and `logical`
/// must accept the textures of the faces.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_areas(
    faces: &RawFaces,
    vertices: &RawVertices,
    textures: *const Texture,
    areas: *mut f32,
    texture_count: i32,
    logical: Logical,
) -> bool {
    // SAFETY: promised by the caller.
    let (faces, vertices) = unsafe { (faces.get(), vertices.get()) };
    // SAFETY: promised by the caller.
    let (textures, areas) =
        unsafe { (elements(textures, texture_count), elements_mut(areas, texture_count)) };
    // SAFETY: promised by the caller.
    let logical = |texture, uv| unsafe { logical(texture, uv) };
    let (points, uvs) = (vertices.positions, vertices.uvs);
    surface::areas_per_texture(faces, points, uvs, textures, areas, logical)
}

/// # Safety
/// `faces` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_change_flags(faces: &RawFaces, keep: u32, add: u32) {
    // SAFETY: promised by the caller.
    surface::change_flags(&mut unsafe { faces.get_mut() }, keep, add);
}

/// # Safety
/// `faces` must be readable, `points` be null or readable for `point_count` points, and `planes`
/// be null or writable for `plane_count` planes.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_planes(
    faces: &RawFaces,
    points: *const Vector3,
    point_count: i32,
    planes: *mut Plane,
    plane_count: i32,
    full: bool,
) {
    // SAFETY: promised by the caller.
    let (faces, points, planes) =
        unsafe { (faces.get(), elements(points, point_count), elements_mut(planes, plane_count)) };
    surface::update_planes(faces, points, planes, full);
}

/// # Safety
/// `faces` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_sort(faces: &RawFaces) {
    // SAFETY: promised by the caller.
    order::sort_faces(&mut unsafe { faces.get_mut() });
}

/// Returns how many faces there are.
///
/// # Safety
/// `faces` must be writable, and `numbers` be null or readable for `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_renumber(
    faces: &RawFaces,
    numbers: *const i32,
    count: i32,
) -> i32 {
    // SAFETY: promised by the caller.
    let (mut faces, numbers) = unsafe { (faces.get_mut(), elements(numbers, count)) };
    merge::renumber(&mut faces, numbers);
    faces.as_faces().iter().count() as i32
}

/// The arrays of the vertices of a shape, all of the same length.
#[repr(C)]
pub struct RawVertexArrays {
    positions: *mut Vector3,
    normals: *mut Vector3,
    flags: *mut u32,
    uvs: *mut Uv,
    points: *mut i16,
    count: i32,
}

/// # Safety
/// The arrays of `vertices` must be null or writable, `faces` writable, and `point_to_vertex` be
/// null or writable for `point_count` numbers. None of them may overlap.
#[no_mangle]
pub unsafe extern "C" fn prs_shape_sort_vertices(
    vertices: &RawVertexArrays,
    point_to_vertex: *mut i16,
    point_count: i32,
    faces: &RawFaces,
) {
    let count = vertices.count;
    // SAFETY: promised by the caller.
    let arrays = unsafe {
        VertexArrays {
            positions: elements_mut(vertices.positions, count),
            normals: elements_mut(vertices.normals, count),
            flags: elements_mut(vertices.flags, count),
            uvs: elements_mut(vertices.uvs, count),
            points: elements_mut(vertices.points, count),
        }
    };
    // SAFETY: promised by the caller.
    let (point_to_vertex, mut faces) =
        unsafe { (elements_mut(point_to_vertex, point_count), faces.get_mut()) };
    order::sort_vertices(arrays, point_to_vertex, &mut faces);
}

/// The faces of a named selection.
#[repr(C)]
pub struct RawSelection {
    faces: *mut i16,
    count: i32,
    needs_sections: bool,
}

impl RawSelection {
    /// # Safety
    /// `faces` must be null or belong to the caller for `count` numbers during `'a`.
    unsafe fn get<'a>(&self) -> Selection<'a> {
        // SAFETY: promised by the caller.
        let faces = unsafe { elements_mut(self.faces, self.count) };
        Selection { faces, needs_sections: self.needs_sections }
    }
}

/// A section; its place is in bytes.
#[repr(C)]
pub struct RawSection {
    texture: Texture,
    special: u32,
    material: i32,
    start: i32,
    end: i32,
}

/// Offsets are ints in C++.
fn bytes(words: usize) -> i32 {
    (words * 2) as i32
}

/// Returns false if the faces and selections were left as they are.
///
/// # Safety
/// `faces` must be writable, `flags` be null or readable for `flag_count` numbers, and
/// `selections` be null or readable for `selection_count` elements, whose faces are writable. `add`
/// must accept `context`; Rust has finished with all arrays when it is called.
#[no_mangle]
pub unsafe extern "C" fn prs_shape_find_sections(
    faces: &RawFaces,
    flags: *const u32,
    flag_count: i32,
    selections: *const RawSelection,
    selection_count: i32,
    add: unsafe extern "C" fn(context: *mut c_void, section: &RawSection),
    context: *mut c_void,
) -> bool {
    let found = {
        // SAFETY: promised by the caller.
        let (mut faces, flags, selections) = unsafe {
            let flags = (!flags.is_null()).then(|| elements(flags, flag_count));
            let selections = elements(selections, selection_count).iter();
            let selections: Vec<_> = selections.map(|selection| selection.get()).collect();
            (faces.get_mut(), flags, selections)
        };
        let mut selections = selections;
        find_sections(&mut faces, flags, &mut selections)
    };
    for section in &found.sections {
        let section = RawSection {
            texture: section.look.texture,
            special: section.look.special,
            material: section.look.material,
            start: bytes(section.faces.start),
            end: bytes(section.faces.end),
        };
        // SAFETY: promised by the caller.
        unsafe { add(context, &section) };
    }
    found.reordered
}

/// Calls `add` with the start and the end of every part.
///
/// # Safety
/// `faces` must be readable, and `selections` be null or readable for `selection_count` elements,
/// whose faces are readable. `add` must accept `context` and leave these arrays alone.
#[no_mangle]
pub unsafe extern "C" fn prs_shape_split_section(
    faces: &RawFaces,
    start: i32,
    end: i32,
    selections: *const RawSelection,
    selection_count: i32,
    add: unsafe extern "C" fn(context: *mut c_void, start: i32, end: i32),
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let (faces, selections) =
        unsafe { (faces.get(), elements(selections, selection_count).iter()) };
    let selections = selections.filter(|selection| selection.needs_sections);
    // SAFETY: promised by the caller.
    let selections =
        selections.map(|selection| unsafe { elements(selection.faces, selection.count) });
    let words = |bytes: i32| usize::try_from(bytes).unwrap_or(0) / 2;
    for part in split_section(faces, words(start)..words(end), selections) {
        // SAFETY: promised by the caller.
        unsafe { add(context, bytes(part.start), bytes(part.end)) };
    }
}

/// `numbers` gets the new number of every vertex of `other`; `add` is called for those that are
/// new, in order.
///
/// # Safety
/// The arrays of both must be readable, `numbers` writable for as many numbers as `other` has
/// vertices, and `add` must accept `context`. Rust has finished with the arrays when `add` is
/// called.
#[no_mangle]
pub unsafe extern "C" fn prs_shape_merge_vertices(
    own: &RawVertices,
    other: &RawVertices,
    to_own: &Matrix4,
    numbers: *mut i32,
    add: unsafe extern "C" fn(context: *mut c_void, vertex: &Vertex),
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let merged = unsafe { merge::merge_vertices(own.get(), other.get(), to_own) };
    // SAFETY: promised by the caller; there is a number for every vertex.
    let numbers = unsafe { elements_mut(numbers, merged.numbers.len() as i32) };
    numbers.copy_from_slice(&merged.numbers);
    for vertex in &merged.new {
        // SAFETY: promised by the caller.
        unsafe { add(context, vertex) };
    }
}

/// Where to insert a phase.
///
/// # Safety
/// `times` must be null or readable for `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_phases_place(times: *const f32, count: i32, time: f32) -> i32 {
    // SAFETY: promised by the caller.
    phases::insert_at(unsafe { elements(times, count) }, time) as i32
}

/// # Safety
/// `times` must be null or readable for `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_phases_mix(
    times: *const f32,
    count: i32,
    time: f32,
    base: f32,
    from: &mut i32,
    to: &mut i32,
) -> f32 {
    // SAFETY: promised by the caller.
    let mix = phases::mix(unsafe { elements(times, count) }, time, base);
    (*from, *to) = (mix.from as i32, mix.to as i32);
    mix.t
}

/// # Safety
/// `points` must be null or writable, and `from` and `to` be null or readable, for `count` points.
#[no_mangle]
pub unsafe extern "C" fn prs_phases_show(
    points: *mut Vector3,
    from: *const Vector3,
    to: *const Vector3,
    count: i32,
    t: f32,
) {
    // SAFETY: promised by the caller.
    let (points, from, to) =
        unsafe { (elements_mut(points, count), elements(from, count), elements(to, count)) };
    phases::show(points, from, to, t);
}

/// The levels of a `LODShape`.
#[repr(C)]
pub struct RawLevels {
    resolutions: *const f32,
    shapes: *const usize,
    count: i32,
    decals: u32,
}

impl RawLevels {
    /// # Safety
    /// Both arrays must be null or readable for `count` elements that stay unchanged for `'a`.
    unsafe fn get<'a>(&self) -> Levels<'a> {
        // SAFETY: promised by the caller.
        let (resolutions, shapes) =
            unsafe { (elements(self.resolutions, self.count), elements(self.shapes, self.count)) };
        Levels { resolutions, shapes, decals: self.decals }
    }
}

fn number(level: Option<usize>) -> i32 {
    level.and_then(|level| i32::try_from(level).ok()).unwrap_or(-1)
}

/// # Safety
/// The arrays of `levels` must be readable; so for all functions with them.
#[no_mangle]
pub unsafe extern "C" fn prs_levels_find(levels: &RawLevels, resolution: f32) -> i32 {
    // SAFETY: promised by the caller.
    number(unsafe { levels.get() }.find(resolution))
}

/// # Safety
/// As for `prs_levels_find`.
#[no_mangle]
pub unsafe extern "C" fn prs_levels_find_by_square(levels: &RawLevels, resolution2: f32) -> i32 {
    // SAFETY: promised by the caller.
    unsafe { levels.get() }.find_by_square(resolution2) as i32
}

/// # Safety
/// As for `prs_levels_find`.
#[no_mangle]
pub unsafe extern "C" fn prs_levels_find_special(levels: &RawLevels, special: f32) -> i32 {
    // SAFETY: promised by the caller.
    number(unsafe { levels.get() }.find_special(special))
}

/// # Safety
/// As for `prs_levels_find`.
#[no_mangle]
pub unsafe extern "C" fn prs_levels_is_special(
    levels: &RawLevels,
    level: i32,
    special: f32,
) -> bool {
    // SAFETY: promised by the caller.
    unsafe { levels.get() }.is_special(level, special)
}

type AskLevel = unsafe extern "C" fn(context: *const c_void, level: i32) -> bool;

/// # Safety
/// As for `prs_levels_find`; `has_property` must accept `context` and leave the arrays alone.
#[no_mangle]
pub unsafe extern "C" fn prs_levels_nearest_without(
    levels: &RawLevels,
    level: i32,
    has_property: AskLevel,
    context: *const c_void,
) -> i32 {
    // SAFETY: promised by the caller.
    let has_property = |level| unsafe { has_property(context, level as i32) };
    let level = usize::try_from(level).unwrap_or(0);
    // SAFETY: promised by the caller.
    number(unsafe { levels.get() }.nearest_without(level, has_property))
}

/// How many levels can be dropped. `is_needed` may be null.
///
/// # Safety
/// `resolutions` must be null or readable for `count` numbers, and `is_needed` must accept
/// `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_levels_too_fine(
    resolutions: *const f32,
    count: i32,
    sphere: f32,
    limit: f32,
    is_needed: Option<AskLevel>,
    context: *const c_void,
) -> i32 {
    // SAFETY: promised by the caller.
    let resolutions = unsafe { elements(resolutions, count) };
    let is_needed = |level| {
        // SAFETY: promised by the caller.
        is_needed.is_some_and(|is_needed| unsafe { is_needed(context, level as i32) })
    };
    levels::too_fine(resolutions, sphere, limit, is_needed) as i32
}

/// # Safety
/// `resolutions` must be null or readable for `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_levels_special(
    resolutions: *const f32,
    count: i32,
    result: &mut SpecialLevels,
) {
    // SAFETY: promised by the caller.
    *result = levels::special_levels(unsafe { elements(resolutions, count) });
}

#[no_mangle]
pub extern "C" fn prs_levels_fill_in(
    levels: &mut SpecialLevels,
    use_for_view: bool,
    use_for_fire: bool,
) {
    levels::fill_in_geometry(levels, use_for_view, use_for_fire);
}

/// The name of a special level, or null.
#[no_mangle]
pub extern "C" fn prs_level_name(resolution: f32) -> *const c_char {
    levels::name(resolution).map_or(std::ptr::null(), |name| name.as_ptr().cast())
}

/// # Safety
/// `points` must be null or readable for `count` points.
#[no_mangle]
pub unsafe extern "C" fn prs_points_distance2(points: *const Vector3, count: i32, max: f32) -> f32 {
    // SAFETY: promised by the caller.
    body::largest_distance2(unsafe { elements(points, count) }, max)
}

/// # Safety
/// `points` must be null or writable for `count` points.
#[no_mangle]
pub unsafe extern "C" fn prs_points_move_origin(
    points: *mut Vector3,
    count: i32,
    origin: Vector3,
    max: f32,
) -> f32 {
    // SAFETY: promised by the caller.
    body::move_origin(unsafe { elements_mut(points, count) }, origin, max)
}

/// # Safety
/// `points` must be null or writable for `count` points.
#[no_mangle]
pub unsafe extern "C" fn prs_points_transform(
    points: *mut Vector3,
    count: i32,
    center: Vector3,
    transform: &Matrix4,
) {
    // SAFETY: promised by the caller.
    body::transform_points(unsafe { elements_mut(points, count) }, center, transform);
}

/// # Safety
/// `boxes` must be null or readable for `count` boxes.
#[no_mangle]
pub unsafe extern "C" fn prs_box_around(
    boxes: *const [Vector3; 2],
    count: i32,
    result: &mut [Vector3; 2],
) {
    // SAFETY: promised by the caller.
    *result = body::box_around(unsafe { elements(boxes, count) }.iter().copied());
}

#[no_mangle]
pub extern "C" fn prs_box_move_to_center(corners: &[Vector3; 2], is_on_ground: bool) -> Vector3 {
    body::move_to_center(*corners, is_on_ground)
}

/// # Safety
/// `points` must be null or readable for `point_count` points, and `vertices` and `masses` for
/// `vertex_count` and `mass_count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_shape_mass(
    points: *const Vector3,
    point_count: i32,
    vertices: *const i16,
    vertex_count: i32,
    masses: *const f32,
    mass_count: i32,
    result: &mut body::Mass,
) {
    // SAFETY: promised by the caller.
    let (points, vertices, masses) = unsafe {
        (
            elements(points, point_count),
            elements(vertices, vertex_count),
            elements(masses, mass_count),
        )
    };
    *result = body::mass(points, vertices, masses);
}

#[no_mangle]
pub extern "C" fn prs_proxy_frame(corners: &[Vector3; 3]) -> Matrix4 {
    body::proxy_frame(*corners)
}

#[no_mangle]
pub extern "C" fn prs_armor(armor: f32, inverse: &mut f32, logarithm: &mut f32) {
    (*inverse, *logarithm) = rules::armor(armor);
}

#[no_mangle]
pub extern "C" fn prs_view_density(alpha: u8, factor: f32) -> f32 {
    rules::view_density(alpha, factor)
}

/// The number of a `MapType`, or -1.
///
/// # Safety
/// `name` must be null or readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_map_type(name: *const u8, size: i32) -> i32 {
    // SAFETY: promised by the caller.
    number(rules::map_type(unsafe { elements(name, size) }))
}

#[no_mangle]
pub extern "C" fn prs_needs_animation(any: u32, all: u32) -> bool {
    rules::needs_animation(any, all)
}

/// The arguments of `rules::occlusion`; `own_can_occlude` counts only if there is one.
#[repr(C)]
pub struct RawOcclusion {
    sphere: f32,
    faces: i32,
    view_faces: i32,
    has_can_occlude: bool,
    own_can_occlude: bool,
    has_can_be_occluded: bool,
}

#[no_mangle]
pub extern "C" fn prs_occlusion(
    shape: &RawOcclusion,
    can_occlude: &mut bool,
    can_be_occluded: &mut bool,
) {
    let before = Occlusion { can_occlude: *can_occlude, can_be_occluded: *can_be_occluded };
    let properties = OcclusionProperties {
        can_occlude: shape.has_can_occlude.then_some(shape.own_can_occlude),
        has_can_be_occluded: shape.has_can_be_occluded,
    };
    let result = rules::occlusion(before, shape.sphere, shape.faces, shape.view_faces, properties);
    (*can_occlude, *can_be_occluded) = (result.can_occlude, result.can_be_occluded);
}

/// The arrays of a `TLVertexTable`, of which some may be changed.
#[repr(C)]
pub struct RawScreen {
    points: *mut Vector3,
    vertices: *const ScreenVertex,
    flags: *mut u32,
    count: i32,
}

/// Offsets of faces, in bytes.
#[repr(C)]
pub struct RawRange {
    start: i32,
    end: i32,
}

/// Takes new faces, all at once, and new vertices.
#[repr(C)]
pub struct RawShapeTarget<V> {
    context: *mut c_void,
    add_vertex: unsafe extern "C" fn(context: *mut c_void, vertex: &V),
    set_faces: unsafe extern "C" fn(context: *mut c_void, faces: *const i16, size: i32, count: i32),
}

impl<V> RawShapeTarget<V> {
    /// # Safety
    /// Both functions must accept `context`.
    unsafe fn take(&self, faces: &NewFaces, vertices: &[V]) {
        for vertex in vertices {
            // SAFETY: promised by the caller.
            unsafe { (self.add_vertex)(self.context, vertex) };
        }
        let words = faces.words();
        // SAFETY: promised by the caller.
        unsafe {
            (self.set_faces)(self.context, words.as_ptr(), bytes(words.len()), faces.count() as i32)
        };
    }
}

/// Lets `cut` clip the faces of every section, and gives the sections their new places.
///
/// # Safety
/// `faces` must be readable, the arrays of `screen` be null or readable, with points and flags
/// that can be written, and `sections` null or writable for `section_count` elements, until a
/// function of `target` is called. These must accept its context.
unsafe fn cut_sections(
    faces: &RawFaces,
    screen: &RawScreen,
    frustum: &Frustum,
    sections: *mut RawRange,
    section_count: i32,
    target: &RawShapeTarget<NewVertex>,
    mut cut: impl FnMut(&mut Clipper, Faces, std::ops::Range<usize>),
) {
    let (clipped, new) = {
        // SAFETY: promised by the caller. Nothing refers to the arrays after this block.
        let (faces, table, flags, sections) = unsafe {
            let points = elements_mut(screen.points, screen.count);
            let vertices = elements(screen.vertices, screen.count);
            let flags = elements_mut(screen.flags, screen.count);
            let sections = elements_mut(sections, section_count);
            (faces.get(), Table { points, vertices }, flags, sections)
        };
        let clipped = NewFaces::with_capacity(faces.len(), faces.layout());
        let mut clipper = Clipper::new(table, flags, *frustum, clipped);
        let words = |bytes: i32| usize::try_from(bytes).unwrap_or(0) / 2;
        for section in sections {
            let start = bytes(clipper.faces().words().len());
            cut(&mut clipper, faces, words(section.start)..words(section.end));
            *section = RawRange { start, end: bytes(clipper.faces().words().len()) };
        }
        clipper.finish()
    };
    // SAFETY: promised by the caller.
    unsafe { target.take(&clipped, &new) };
}

/// # Safety
/// As for `cut_sections`.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_clip(
    faces: &RawFaces,
    screen: &RawScreen,
    frustum: &Frustum,
    sections: *mut RawRange,
    section_count: i32,
    planes: u32,
    cull: bool,
    target: &RawShapeTarget<NewVertex>,
) {
    let cut = |clipper: &mut Clipper, faces: Faces, section| {
        clipper.clip(faces, section, planes, cull);
    };
    // SAFETY: promised by the caller.
    unsafe { cut_sections(faces, screen, frustum, sections, section_count, target, cut) };
}

type Surface = unsafe extern "C" fn(context: *const c_void, x: f32, z: f32) -> f32;

/// The landscape that faces are laid on, and where.
#[repr(C)]
pub struct RawGround<'a> {
    grid: Grid,
    y: f32,
    to_world: &'a Matrix4,
    surface: Surface,
    context: *const c_void,
}

impl RawGround<'_> {
    /// # Safety
    /// `surface` must accept `context` and leave all arrays alone that Rust borrows.
    unsafe fn surface(&self) -> impl Fn(f32, f32) -> f32 + '_ {
        // SAFETY: promised by the caller.
        |x, z| unsafe { (self.surface)(self.context, x, z) }
    }
}

/// # Safety
/// As for `cut_sections` and `RawGround::surface`.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_clip_to_ground(
    faces: &RawFaces,
    screen: &RawScreen,
    frustum: &Frustum,
    sections: *mut RawRange,
    section_count: i32,
    ground: &RawGround,
    to_view: &Matrix4,
    normals: &Matrix3,
    target: &RawShapeTarget<NewVertex>,
) {
    let &RawGround { grid, y, to_world: &to_world, .. } = ground;
    // SAFETY: promised by the caller.
    let surface = unsafe { ground.surface() };
    let ground = clip::Ground { grid, to_world, to_view: *to_view, normals: *normals, y };
    let cut = |clipper: &mut Clipper, faces: Faces, section| {
        clipper.clip_to_ground(faces, section, &ground, &surface);
    };
    // SAFETY: promised by the caller.
    unsafe { cut_sections(faces, screen, frustum, sections, section_count, target, cut) };
}

/// The points of the vertices are not used.
///
/// # Safety
/// `faces` must be readable and the arrays of `vertices` be writable until a function of `target`
/// is called; these must accept its context. As for `RawGround::surface`.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_lay_on_ground(
    faces: &RawFaces,
    vertices: &RawVertexArrays,
    ground: &RawGround,
    keep_height: f32,
    target: &RawShapeTarget<Vertex>,
) {
    let count = vertices.count;
    let (new_faces, new) = {
        // SAFETY: promised by the caller. Nothing refers to the arrays after this block.
        let (faces, arrays) = unsafe {
            let arrays = VerticesMut {
                positions: elements_mut(vertices.positions, count),
                normals: elements(vertices.normals, count),
                flags: elements_mut(vertices.flags, count),
                uvs: elements(vertices.uvs, count),
            };
            (faces.get(), arrays)
        };
        // SAFETY: promised by the caller.
        let surface = unsafe { ground.surface() };
        let &RawGround { grid, y, to_world: &to_world, .. } = ground;
        lay_on_ground(faces, arrays, &ground::Ground { grid, to_world, y, keep_height }, surface)
    };
    // SAFETY: promised by the caller.
    unsafe { target.take(&new_faces, &new) };
}

/// # Safety
/// `faces` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_darken(faces: &RawFaces) {
    // SAFETY: promised by the caller.
    shadow::darken_faces(&mut unsafe { faces.get_mut() });
}

/// # Safety
/// `originals` must be readable, `faces` writable and `points` null or readable for `point_count`
/// points, until `set_faces` is called. That one, if there is any, must accept `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_choose_lit(
    originals: &RawFaces,
    points: *const Vector3,
    point_count: i32,
    faces: &RawFaces,
    light: Vector3,
    set_faces: Option<unsafe extern "C" fn(*mut c_void, *const i16, size: i32, count: i32)>,
    context: *mut c_void,
) {
    let mut lit = {
        // SAFETY: promised by the caller. Nothing refers to the arrays after this block.
        let (originals, points, mut faces) =
            unsafe { (originals.get(), elements(points, point_count), faces.get_mut()) };
        let size = faces.as_faces().len();
        let mut lit = set_faces.map(|_| NewFaces::with_capacity(size, originals.layout()));
        shadow::choose_faces(originals, points, &mut faces, light, lit.as_mut());
        lit
    };
    if let (Some(set_faces), Some(lit)) = (set_faces, lit.take()) {
        let words = lit.words();
        // SAFETY: promised by the caller.
        unsafe { set_faces(context, words.as_ptr(), bytes(words.len()), lit.count() as i32) };
    }
}

/// # Safety
/// `points` must be null or readable and `shadow` null or writable for `count` points, and `cast`
/// must accept `context` and leave these arrays alone.
#[no_mangle]
pub unsafe extern "C" fn prs_points_cast(
    points: *const Vector3,
    shadow: *mut Vector3,
    count: i32,
    to_world: &Matrix4,
    from_world: &Matrix4,
    height: f32,
    cast: unsafe extern "C" fn(context: *mut c_void, point: &Vector3, shadow: &mut Vector3),
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let (points, shadow) = unsafe { (elements(points, count), elements_mut(shadow, count)) };
    // DIVERGENCE: without a place on the ground, that of C++ has random numbers, which nobody
    // looks at.
    let cast = |point| {
        let mut place = Vector3::ZERO;
        // SAFETY: promised by the caller.
        unsafe { cast(context, &point, &mut place) };
        place
    };
    shadow::cast_points(points, shadow, to_world, from_world, height, cast);
}

/// # Safety
/// `faces` must be readable.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_bias(faces: &RawFaces, step: &mut f32) -> f32 {
    // SAFETY: promised by the caller.
    let bias = shadow::bias(unsafe { faces.get() });
    *step = bias.1;
    bias.0
}

/// Calls `add` with the offsets of every row of faces that look alike.
///
/// # Safety
/// `faces` must be readable until `add` is called, which must accept `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_faces_rows(
    faces: &RawFaces,
    add: unsafe extern "C" fn(context: *mut c_void, start: i32, end: i32),
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let rows = rows(unsafe { faces.get() });
    for row in rows {
        // SAFETY: promised by the caller.
        unsafe { add(context, bytes(row.faces.start), bytes(row.faces.end)) };
    }
}

/// # Safety
/// `points` must be null or writable for `count` points.
#[no_mangle]
pub unsafe extern "C" fn prs_points_turn_around(points: *mut Vector3, count: i32) {
    // SAFETY: promised by the caller.
    body::turn_around(unsafe { elements_mut(points, count) });
}

/// Returns false, without results, if the flags of the face are not valid.
#[no_mangle]
pub extern "C" fn prs_file_face_flags(flags: u32, special: &mut u32, material: &mut u32) -> bool {
    let found = load::face_flags(flags);
    if let Some(found) = found {
        (*special, *material) = found;
    }
    found.is_some()
}

#[no_mangle]
pub extern "C" fn prs_file_vertex_flags(point: u32, material: u32) -> u32 {
    load::vertex_flags(point, material)
}
