//! Light, and the arrays of a `TLVertexTable` as a whole. The arrays belong to C++; every function
//! borrows them until it returns.

use std::ffi::c_void;

use poseidon_core::math::{Matrix4, Vector3};
use poseidon_render::color::{Color, PackedColor};
use poseidon_render::detail::{texture_levels, Appearance, DetailSettings, TextureSize};
use poseidon_render::light::table::*;
use poseidon_render::light::{Lamp, Material, PreparedLamp, Sun, TextureMaterial};
use poseidon_render::mesh::{Frustum, ScreenVertex};
use poseidon_render::transform::*;

use super::mesh::{elements_mut, RawVertices};
use super::shadow::elements;

const _: () = assert!(size_of::<Material>() == 88 && size_of::<TextureMaterial>() == 84);
const _: () = assert!(size_of::<Lamp>() == 64 && size_of::<Sun>() == 240);
const _: () = assert!(size_of::<SunLight>() == 44 && size_of::<Screen>() == 12);
const _: () = assert!(size_of::<TextureSize>() == 20 && size_of::<Appearance>() == 16);

#[no_mangle]
pub extern "C" fn prs_sun_new(
    latitude: f32,
    time_in_year: f32,
    time_of_day: f32,
    result: &mut Sun,
) {
    *result = Sun::new(latitude, time_in_year, time_of_day);
}

#[no_mangle]
pub extern "C" fn prs_material_of_kind(color: Color, kind: i32, result: &mut Material) {
    *result = Material::of_kind(color, kind);
}

#[no_mangle]
pub extern "C" fn prs_material_is_like(a: &Material, b: &Material) -> bool {
    a.is_like(b)
}

#[no_mangle]
pub extern "C" fn prs_material_combine(
    texture: &TextureMaterial,
    material: &Material,
    eye: Color,
) -> Material {
    texture.combine(material, eye)
}

#[no_mangle]
pub extern "C" fn prs_lamp_flare(lamp: &Lamp, camera: Vector3, direction: Vector3) -> f32 {
    lamp.flare_intensity(camera, direction)
}

/// `lamp` is in the space of the model, and its colours are those of the material.
#[no_mangle]
pub extern "C" fn prs_lamp_light(lamp: &Lamp, position: Vector3, normal: Vector3) -> Color {
    PreparedLamp(*lamp).light(position, normal)
}

/// The arrays of a `TLVertexTable`, and of the mesh that it is made from.
#[repr(C)]
pub struct RawLitTable {
    vertices: *mut ScreenVertex,
    points: *const Vector3,
    count: i32,
    source: RawVertices,
    inv_scale: [f32; 2],
}

impl RawLitTable {
    /// # Safety
    /// The arrays must be null or belong to the caller for `'a`, and `vertices` must be writable.
    unsafe fn get<'a>(&self) -> (&'a mut [ScreenVertex], Source<'a>, View<'a>) {
        // SAFETY: promised by the caller.
        let (vertices, points, source) = unsafe {
            let points = elements(self.points, self.count);
            (elements_mut(self.vertices, self.count), points, self.source.get())
        };
        let source = Source {
            positions: source.positions,
            normals: source.normals,
            flags: source.flags,
            uvs: source.uvs,
        };
        (vertices, source, View { points, inv_scale: self.inv_scale })
    }
}

/// `at` gets the square of a distance.
#[repr(C)]
pub struct RawFog {
    constant: f32,
    at: unsafe extern "C" fn(context: *const c_void, distance2: f32) -> i32,
    context: *const c_void,
}

impl RawFog {
    /// Runs `work` with it.
    ///
    /// # Safety
    /// `at` must accept `context` and leave the arrays alone that `work` uses.
    unsafe fn with<R>(&self, work: impl FnOnce(Fog) -> R) -> R {
        // SAFETY: promised by the caller.
        let at = |distance2| unsafe { (self.at)(self.context, distance2) };
        work(Fog { constant: self.constant, at: &at })
    }
}

#[repr(C)]
pub struct RawLighting {
    sun: SunLight,
    night: f32,
    lamps: *const Lamp,
    lamp_count: i32,
}

impl RawLighting {
    /// # Safety
    /// `lamps` must be null or readable for `lamp_count` elements that stay unchanged for `'a`.
    unsafe fn get<'a>(&self, view: View<'a>, fog: Fog<'a>) -> Lighting<'a> {
        // SAFETY: promised by the caller.
        let lamps = unsafe { elements(self.lamps, self.lamp_count) };
        Lighting { sun: self.sun, night: self.night, lamps, view, fog }
    }
}

/// # Safety
/// The arrays of `table` and `lighting` must be readable, its vertices writable, and `fog.at` must
/// accept its context and leave these arrays alone; so for all functions with them.
#[no_mangle]
pub unsafe extern "C" fn prs_light_material(
    table: &RawLitTable,
    lighting: &RawLighting,
    fog: &RawFog,
    material: &Material,
    world_to_model: &Matrix4,
    alpha: f32,
) {
    // SAFETY: promised by the caller.
    unsafe {
        let (vertices, source, view) = table.get();
        fog.with(|fog| {
            let lighting = lighting.get(view, fog);
            light_material(vertices, &source, &lighting, material, world_to_model, alpha);
        });
    }
}

/// # Safety
/// As for `prs_light_material`; `palette` must be readable for 256 colours.
#[no_mangle]
pub unsafe extern "C" fn prs_light_ground(
    table: &RawLitTable,
    lighting: &RawLighting,
    fog: &RawFog,
    palette: *const PackedColor,
    eye: Color,
    spec: u32,
) {
    // SAFETY: promised by the caller.
    unsafe {
        let (vertices, source, view) = table.get();
        let palette = elements(palette, 256);
        fog.with(|fog| {
            light_ground(vertices, &source, &lighting.get(view, fog), palette, eye, spec);
        });
    }
}

/// # Safety
/// As for `prs_light_material`.
#[no_mangle]
pub unsafe extern "C" fn prs_light_sky(
    table: &RawLitTable,
    sun_direction: Vector3,
    around: Color,
    sky: Color,
    eye: Color,
) {
    // SAFETY: promised by the caller.
    let (vertices, source, _) = unsafe { table.get() };
    light_sky(vertices, &source, sun_direction, [around, sky, eye]);
}

/// # Safety
/// As for `prs_light_material`.
#[no_mangle]
pub unsafe extern "C" fn prs_light_stars(
    table: &RawLitTable,
    sun_direction: Vector3,
    world_to_model: &Matrix4,
    clear: f32,
    visible: f32,
    screen: &Screen,
    eye: Color,
) {
    // SAFETY: promised by the caller.
    let (vertices, source, _) = unsafe { table.get() };
    let sky = [clear, visible];
    light_stars(vertices, &source, sun_direction, world_to_model, sky, screen, eye);
}

/// # Safety
/// As for `prs_light_material`.
#[no_mangle]
pub unsafe extern "C" fn prs_light_lines(
    table: &RawLitTable,
    screen: &Screen,
    color: Color,
    eye: Color,
) {
    // SAFETY: promised by the caller.
    let (vertices, source, view) = unsafe { table.get() };
    light_lines(vertices, &source, &view, screen, color, eye);
}

/// # Safety
/// As for `prs_light_material`.
#[no_mangle]
pub unsafe extern "C" fn prs_light_clouds(
    table: &RawLitTable,
    sun: &SunLight,
    fog: &RawFog,
    brightness: f32,
    alpha: f32,
    eye: Color,
    spec: u32,
) {
    let clouds = [brightness, alpha];
    // SAFETY: promised by the caller.
    unsafe {
        let (vertices, source, view) = table.get();
        fog.with(|fog| {
            light_clouds(vertices, &source, sun, &view, &fog.of_draw(spec), clouds, eye);
        });
    }
}

/// # Safety
/// As for `prs_light_material`.
#[no_mangle]
pub unsafe extern "C" fn prs_light_shadow(table: &RawLitTable, fog: &RawFog, darkness: i32) {
    // SAFETY: promised by the caller.
    unsafe {
        let (vertices, source, view) = table.get();
        fog.with(|fog| light_shadow(vertices, &source, &view, &fog, darkness));
    }
}

/// # Safety
/// As for `prs_light_material`.
#[no_mangle]
pub unsafe extern "C" fn prs_light_beams(
    table: &RawLitTable,
    fog: &RawFog,
    night: f32,
    color: Color,
) {
    // SAFETY: promised by the caller.
    unsafe {
        let (vertices, source, view) = table.get();
        fog.with(|fog| light_beams(vertices, &source, &view, &fog, night, color));
    }
}

/// `clear` may be null. Returns how many vertices belong to none of the `objects`.
///
/// # Safety
/// As for `prs_light_material`.
#[no_mangle]
pub unsafe extern "C" fn prs_light_sky_objects(
    table: &RawLitTable,
    objects: &SkyObjects,
    clear: Option<&f32>,
    eye: Color,
) -> i32 {
    // SAFETY: promised by the caller.
    let (vertices, source, _) = unsafe { table.get() };
    light_sky_objects(vertices, &source, objects, clear.copied(), eye) as i32
}

/// # Safety
/// `points` must be null or writable and `source` null or readable for `count` points, and they
/// must not overlap.
#[no_mangle]
pub unsafe extern "C" fn prs_transform_points(
    points: *mut Vector3,
    source: *const Vector3,
    count: i32,
    to_view: &Matrix4,
) {
    // SAFETY: promised by the caller.
    let (points, source) = unsafe { (elements_mut(points, count), elements(source, count)) };
    transform_points(points, source, to_view);
}

/// # Safety
/// As for `prs_transform_points`; `flags` must be null or readable for `flag_count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_transform_decals(
    points: *mut Vector3,
    source: *const Vector3,
    count: i32,
    flags: *const u32,
    flag_count: i32,
    any: u32,
    all: u32,
    to_view: &Matrix4,
    camera_scale: &Matrix4,
) {
    // SAFETY: promised by the caller.
    let (points, source, flags) = unsafe {
        (elements_mut(points, count), elements(source, count), elements(flags, flag_count))
    };
    transform_decals(points, source, flags, [any, all], to_view, camera_scale);
}

/// Returns the planes that at least one point is outside of; `all` gets those of all points.
///
/// # Safety
/// `points` must be null or readable and `flags` null or writable for their numbers of elements.
#[no_mangle]
pub unsafe extern "C" fn prs_check_clipping(
    points: *const Vector3,
    point_count: i32,
    flags: *mut u32,
    flag_count: i32,
    frustum: &Frustum,
    mask: u32,
    all: &mut u32,
) -> u32 {
    // SAFETY: promised by the caller.
    let (points, flags) =
        unsafe { (elements(points, point_count), elements_mut(flags, flag_count)) };
    let (any, of_all) = check_clipping(points, flags, frustum, mask);
    *all = of_all;
    any
}

#[no_mangle]
pub extern "C" fn prs_bias_projection(projection: &Matrix4, add: f32, factor: f32) -> Matrix4 {
    bias_projection(projection, add, factor)
}

/// With `flags`, which may be null, vertices out of view are left as they are.
///
/// # Safety
/// `vertices` must be null or writable and the other arrays null or readable for `count` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_project_points(
    vertices: *mut ScreenVertex,
    points: *const Vector3,
    flags: *const u32,
    count: i32,
    projection: &Matrix4,
    limits: &ScreenLimits,
) {
    // SAFETY: promised by the caller.
    let (vertices, points, flags) = unsafe {
        let flags = (!flags.is_null()).then(|| elements(flags, count));
        (elements_mut(vertices, count), elements(points, count), flags)
    };
    project_points(vertices, points, flags, projection, limits);
}

/// Returns the level to use; `top` gets the most detailed one that may be loaded.
#[no_mangle]
pub extern "C" fn prs_texture_levels(
    texture: &TextureSize,
    seen: &Appearance,
    settings: &DetailSettings,
    spec: u32,
    top: &mut i32,
) -> i32 {
    let (level, limit) = texture_levels(texture, seen, settings, spec);
    *top = limit;
    level
}
