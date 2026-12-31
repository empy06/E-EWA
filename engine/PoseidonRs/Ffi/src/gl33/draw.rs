//! What is drawn, and the state of OpenGL: `poseidon_render::gl::draw`.

use std::ffi::c_void;
use std::ptr::null;

use poseidon_core::math::Vector3;
use poseidon_render::clip_2d::{Rect2d, Vertex2d};
use poseidon_render::color::{Color, PackedColor};
use poseidon_render::gl::buffer::{MeshRange, ShapeBuffer};
use poseidon_render::gl::draw::{self, *};
use poseidon_render::gl::shader::View;
use poseidon_render::gl::texture::TextureId;
use poseidon_render::gl::Backend;
use poseidon_render::matrix::{GfxMatrix, Transform};
use poseidon_render::mesh::{ScreenVertex, Uv};
use poseidon_render::pass::{self, LegacySpec, Material, PassKindHint, Routing};
use poseidon_render::shape::faces::{Faces, Layout};

use super::Size;
use crate::bytes;
use crate::render::elements;

const _: () = assert!(size_of::<DrawItem>() == 144 && size_of::<Counts>() == 24);
const _: () = assert!(size_of::<ScreenVertex>() == 40 && size_of::<Vertex2d>() == 28);
const _: () = assert!(size_of::<RawScene>() == 164 && size_of::<Crop>() == 24);

/// `prs_gl33_host`: an `EngineGL33`. C++ promises that the pointers stay valid as long as the engine
/// passes this, that all of it is used by one thread only, and that nothing else uses the backend
/// while a function of Rust runs, except for the callbacks.
#[repr(C)]
pub struct RawHost {
    backend: *mut Backend,
    engine: *mut c_void,
    draw_calls: *mut i32,
    settings: unsafe extern "C" fn(engine: *mut c_void, result: &mut RawSettings),
    scene: unsafe extern "C" fn(engine: *mut c_void, result: &mut RawScene) -> bool,
    crop: unsafe extern "C" fn(engine: *mut c_void, result: &mut Crop),
    second_texture: unsafe extern "C" fn(engine: *mut c_void, kind: SecondTexture) -> usize,
}

#[repr(C)]
#[derive(Default)]
pub struct RawSettings {
    size: [i32; 2],
    is_multitexturing: bool,
    has_sun: bool,
    shadow_alpha_ref: u8,
    pass_kind_hint: u8,
    sun: Vector3,
    time: f32,
}

#[repr(C)]
#[derive(Default)]
pub struct RawScene {
    view: View,
    has_shadows: bool,
    shadows: ShadowLook,
}

/// No texture has this number.
const NO_TEXTURE: usize = usize::MAX;

fn texture(id: usize) -> Option<TextureId> {
    (id != NO_TEXTURE).then_some(id)
}

#[derive(Clone, Copy)]
struct Engine<'a>(&'a RawHost);

impl Host for Engine<'_> {
    fn backend(&mut self) -> &mut Backend {
        // SAFETY: promised by the caller. Nobody else has a reference: this one ends before the next
        // use of `self`, and so before C++ is called.
        unsafe { &mut *self.0.backend }
    }

    fn settings(&mut self) -> Settings {
        let mut raw = RawSettings::default();
        // SAFETY: promised by the caller.
        unsafe { (self.0.settings)(self.0.engine, &mut raw) };
        Settings {
            size: raw.size,
            is_multitexturing: raw.is_multitexturing,
            shadow_alpha_ref: raw.shadow_alpha_ref,
            pass_kind_hint: PassKindHint::from_u8(raw.pass_kind_hint).unwrap_or_default(),
            sun: raw.has_sun.then_some(raw.sun),
            time: raw.time,
        }
    }

    fn scene(&mut self) -> Option<Scene> {
        let mut raw = RawScene::default();
        // SAFETY: promised by the caller.
        let is_there = unsafe { (self.0.scene)(self.0.engine, &mut raw) };
        let RawScene { view, has_shadows, shadows } = raw;
        is_there.then(|| Scene { view, shadows: has_shadows.then_some(shadows) })
    }

    fn crop(&mut self) -> Crop {
        let mut crop = Crop::default();
        // SAFETY: promised by the caller.
        unsafe { (self.0.crop)(self.0.engine, &mut crop) };
        crop
    }

    fn second_texture(&mut self, kind: SecondTexture) -> Option<TextureId> {
        // SAFETY: promised by the caller.
        texture(unsafe { (self.0.second_texture)(self.0.engine, kind) })
    }

    fn count_draw(&mut self) {
        // SAFETY: promised by the caller.
        let count = unsafe { &mut *self.0.draw_calls };
        *count = count.wrapping_add(1);
    }
}

/// Bits of the routing, the material and the backend.
type RawSpec = [u32; 3];

fn spec([routing, material, backend]: RawSpec) -> LegacySpec {
    LegacySpec {
        routing: Routing::from_bits(routing),
        material: Material::from_bits(material),
        backend: pass::Backend::from_bits(backend),
    }
}

/// `prs_gl33_picture`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawPicture {
    texture: usize,
    spec: u32,
    is_alpha: bool,
}

impl RawPicture {
    fn get(self) -> Picture {
        let Self { texture: id, spec, is_alpha } = self;
        Picture { texture: texture(id), is_alpha, spec }
    }
}

/// `prs_gl33_flat`
#[repr(C)]
pub struct RawFlat {
    picture: RawPicture,
    colors: [PackedColor; 4],
    top_left: Uv,
    top_right: Uv,
    bottom_left: Uv,
}

// State.

#[no_mangle]
pub extern "C" fn prs_gl33_make_white(backend: &mut Backend) {
    backend.make_white();
}

#[no_mangle]
pub extern "C" fn prs_gl33_bind_white(backend: &mut Backend) {
    backend.bind_white();
}

#[no_mangle]
pub extern "C" fn prs_gl33_delete_white(backend: &mut Backend) {
    backend.delete_white();
}

#[no_mangle]
pub extern "C" fn prs_gl33_white(backend: &Backend) -> u32 {
    backend.draw.state.white()
}

#[no_mangle]
pub extern "C" fn prs_gl33_start_state(backend: &mut Backend, window: Size) {
    backend.start_state(window.into());
}

#[no_mangle]
pub extern "C" fn prs_gl33_start_passes(host: &RawHost) {
    start_passes(&mut Engine(host));
}

#[no_mangle]
pub extern "C" fn prs_gl33_delete_samplers(backend: &mut Backend) {
    backend.delete_samplers();
}

#[no_mangle]
pub extern "C" fn prs_gl33_forget_state(backend: &mut Backend) {
    backend.draw.state.forget();
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_flat_color(backend: &mut Backend, is_flat: bool) {
    backend.draw.state.set_flat(is_flat);
}

#[no_mangle]
pub extern "C" fn prs_gl33_is_flat_color(backend: &Backend) -> bool {
    backend.draw.state.is_flat()
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_coverage(backend: &mut Backend, enable: bool) {
    backend.draw.state.wants_coverage = enable;
}

#[no_mangle]
pub extern "C" fn prs_gl33_can_cover(backend: &Backend) -> bool {
    backend.can_cover()
}

#[no_mangle]
pub extern "C" fn prs_gl33_viewport(backend: &Backend, result: &mut [i32; 4]) -> bool {
    let viewport = backend.viewport();
    if let Some(viewport) = viewport {
        *result = viewport;
    }
    viewport.is_some()
}

/// # Safety
/// `name` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_push_debug_group(
    backend: &Backend,
    name: *const u8,
    size: usize,
) {
    // SAFETY: promised by the caller.
    let name = unsafe { bytes(name, size) };
    backend.device.push_debug_group(&String::from_utf8_lossy(name));
}

#[no_mangle]
pub extern "C" fn prs_gl33_pop_debug_group(backend: &Backend) {
    backend.device.gl.pop_debug_group();
}

// Passes.

#[no_mangle]
pub extern "C" fn prs_gl33_is_in_3d(backend: &Backend) -> bool {
    backend.draw.pass.is_in_3d()
}

#[no_mangle]
pub extern "C" fn prs_gl33_begin_screen_pass(host: &RawHost) {
    begin_screen_pass(&mut Engine(host));
}

#[no_mangle]
pub extern "C" fn prs_gl33_end_crop(host: &RawHost) {
    end_crop(&mut Engine(host));
}

#[no_mangle]
pub extern "C" fn prs_gl33_close_debug_group(backend: &mut Backend) {
    backend.close_debug_group();
}

#[no_mangle]
pub extern "C" fn prs_gl33_update_projection(host: &RawHost, projection: &Transform) {
    update_projection(&mut Engine(host), projection);
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_bias(backend: &mut Backend, bias: i32) -> bool {
    set_bias(backend, bias)
}

#[no_mangle]
pub extern "C" fn prs_gl33_bias(backend: &Backend) -> i32 {
    backend.draw.pass.bias()
}

#[no_mangle]
pub extern "C" fn prs_gl33_enable_sun(backend: &mut Backend, enable: bool) {
    backend.enable_sun(enable);
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_fog_color(backend: &mut Backend, color: Color) {
    backend.set_fog_color(color);
}

// Meshes.

#[no_mangle]
pub extern "C" fn prs_gl33_prepare_mesh(
    host: &RawHost,
    world: &Transform,
    flags: &RawSpec,
    color: Option<&Color>,
) {
    prepare_mesh(&mut Engine(host), world, spec(*flags), color.copied());
}

#[no_mangle]
pub extern "C" fn prs_gl33_prepare_section(host: &RawHost, id: usize, flags: &RawSpec) {
    prepare_section(&mut Engine(host), texture(id), spec(*flags));
}

/// `owner` is only written down.
#[no_mangle]
pub extern "C" fn prs_gl33_draw_section(
    host: &RawHost,
    buffer: &ShapeBuffer,
    begin: i32,
    end: i32,
    owner: usize,
) {
    draw_section(&mut Engine(host), buffer, [begin, end], owner);
}

#[no_mangle]
pub extern "C" fn prs_gl33_emit(
    host: &RawHost,
    world: &GfxMatrix,
    range: MeshRange,
    texture0: u32,
    texture1: u32,
) {
    emit(&mut Engine(host), world, range, [texture0, texture1]);
}

#[no_mangle]
pub extern "C" fn prs_gl33_clear_instances(backend: &mut Backend) {
    backend.clear_instances();
}

#[no_mangle]
pub extern "C" fn prs_gl33_add_instance(backend: &mut Backend, world: &Transform) -> bool {
    backend.add_instance(world)
}

#[no_mangle]
pub extern "C" fn prs_gl33_begin_instances(backend: &mut Backend) {
    backend.begin_instances();
}

#[no_mangle]
pub extern "C" fn prs_gl33_end_instances(backend: &mut Backend) -> bool {
    backend.end_instances()
}

// What was drawn.

#[no_mangle]
pub extern "C" fn prs_gl33_draws(backend: &Backend, count: &mut usize) -> *const DrawItem {
    let draws = backend.draw.record.draws();
    *count = draws.len();
    if draws.is_empty() {
        null()
    } else {
        draws.as_ptr()
    }
}

#[no_mangle]
pub extern "C" fn prs_gl33_clear_draws(backend: &mut Backend) {
    backend.draw.record.clear();
}

#[no_mangle]
pub extern "C" fn prs_gl33_take_counts(backend: &mut Backend) -> Counts {
    backend.draw.record.take_counts()
}

// Queues.

#[no_mangle]
pub extern "C" fn prs_gl33_make_queue_buffers(backend: &mut Backend) {
    backend.make_queue_buffers();
}

#[no_mangle]
pub extern "C" fn prs_gl33_delete_queue_buffers(backend: &mut Backend) {
    backend.delete_queue_buffers();
}

#[no_mangle]
pub extern "C" fn prs_gl33_free_queues(backend: &mut Backend) {
    backend.free_queues();
}

#[no_mangle]
pub extern "C" fn prs_gl33_flush_queues(host: &RawHost, keep_empty: bool) {
    flush_queues(&mut Engine(host), keep_empty);
}

#[no_mangle]
pub extern "C" fn prs_gl33_close_queues(host: &RawHost) {
    close_queues(&mut Engine(host));
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_reorder(host: &RawHost, enable: bool) {
    set_reorder(&mut Engine(host), enable);
}

#[no_mangle]
pub extern "C" fn prs_gl33_prepare_triangles(host: &RawHost, picture: RawPicture) {
    prepare_triangles(&mut Engine(host), &picture.get());
}

/// # Safety
/// `vertices` must be null or readable for `count` vertices.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_add_vertices(
    host: &RawHost,
    vertices: *const ScreenVertex,
    count: i32,
) {
    // SAFETY: promised by the caller.
    add_vertices(&mut Engine(host), unsafe { elements(vertices, count) });
}

/// # Safety
/// `corners` must be null or readable for `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_queue_fan(host: &RawHost, corners: *const i16, count: i32) {
    // SAFETY: promised by the caller.
    queue_fan(&mut Engine(host), unsafe { elements(corners, count) });
}

/// Sizes and places are in bytes.
///
/// # Safety
/// `faces` must be null or readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_queue_faces(
    host: &RawHost,
    faces: *const i16,
    size: i32,
    corners: i32,
    face_size: i32,
    begin: i32,
    end: i32,
) {
    let words = |bytes: i32| usize::try_from(bytes).unwrap_or(0) / 2;
    // SAFETY: promised by the caller.
    let faces = unsafe { elements(faces, size / 2) };
    let faces = Faces::new(faces, Layout { corners: words(corners), size: words(face_size) });
    for face in faces.range(words(begin)..words(end)) {
        queue_fan(&mut Engine(host), face.corners);
    }
}

// Pictures and lines.

#[no_mangle]
pub extern "C" fn prs_gl33_draw_2d(
    host: &RawHost,
    flat: &RawFlat,
    rect: &Rect2d,
    clip: &Rect2d,
    window: Size,
) {
    let &RawFlat { picture, colors, top_left, top_right, bottom_left } = flat;
    let flat = Flat { picture: picture.get(), colors, top_left, top_right, bottom_left };
    draw_2d(&mut Engine(host), &flat, rect, clip, window.into());
}

/// # Safety
/// `vertices` must be null or readable for `count` vertices.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_draw_poly(
    host: &RawHost,
    picture: RawPicture,
    vertices: *const Vertex2d,
    count: i32,
    clip: &Rect2d,
    offset: Option<&[f32; 2]>,
) {
    // SAFETY: promised by the caller.
    let vertices = unsafe { elements(vertices, count) };
    draw_poly(&mut Engine(host), &picture.get(), vertices, clip, offset.copied());
}

#[no_mangle]
pub extern "C" fn prs_gl33_draw_line(
    host: &RawHost,
    picture: RawPicture,
    ends: &[LineEnd; 2],
    is_dotted: bool,
    clip: &Rect2d,
) {
    draw_line(&mut Engine(host), &picture.get(), ends, is_dotted, clip);
}

/// `prs_gl33_decal`
#[repr(C)]
pub struct RawDecal {
    center: Vector3,
    rhw: f32,
    extent: [f32; 2],
    color: PackedColor,
    has_alpha_fog: bool,
}

#[no_mangle]
pub extern "C" fn prs_gl33_draw_decal(
    host: &RawHost,
    picture: RawPicture,
    decal: &RawDecal,
    window: Size,
) {
    let &RawDecal { center, rhw, extent, color, has_alpha_fog } = decal;
    let (host, picture) = (&mut Engine(host), picture.get());
    draw_decal(host, &picture, (center, rhw), extent, color, has_alpha_fog, window.into());
}

#[no_mangle]
pub extern "C" fn prs_gl33_draw_point(host: &RawHost, point: &ScreenVertex) {
    draw_point(&mut Engine(host), point);
}

/// # Safety
/// `name` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_draw_test_pattern(host: &RawHost, name: *const u8, size: usize) {
    // SAFETY: promised by the caller.
    draw::draw_test_pattern(&mut Engine(host), unsafe { bytes(name, size) });
}
