//! Buffers, render targets and shadow maps: `poseidon_render::gl::buffer`.

use poseidon_core::math::Vector3;
use poseidon_render::color::PackedColor;
use poseidon_render::gl::buffer::{
    AlphaBatch, Casters, FrameTarget, MeshRange, QueueBuffers, ShapeBuffer,
};
use poseidon_render::gl::Backend;
use poseidon_render::mesh::{Uv, Vertices};
use poseidon_render::shape::faces::{Faces, Layout};

/// `count` things with `each` elements.
///
/// # Safety
/// `data` must be null or readable for that many elements that stay unchanged for `'a`.
unsafe fn elements<'a, T>(data: *const T, count: i32, each: usize) -> &'a [T] {
    match usize::try_from(count) {
        // SAFETY: promised by the caller.
        Ok(count) if !data.is_null() => unsafe { std::slice::from_raw_parts(data, count * each) },
        _ => &[],
    }
}

/// Like `elements`, but to write to.
///
/// # Safety
/// `data` must be null or belong to the caller for `size` elements during `'a`.
unsafe fn elements_mut<'a, T>(data: *mut T, size: usize) -> &'a mut [T] {
    if data.is_null() {
        &mut []
    } else {
        // SAFETY: promised by the caller.
        unsafe { std::slice::from_raw_parts_mut(data, size) }
    }
}

/// What a buffer is made of. Sizes and places are in bytes.
#[repr(C)]
pub struct RawShape {
    positions: *const Vector3,
    normals: *const Vector3,
    uvs: *const Uv,
    vertex_count: i32,
    faces: *const i16,
    faces_size: i32,
    /// Where the corners of a face start, and its size without them.
    corners: i32,
    face_size: i32,
    sections: *const [i32; 2],
    section_count: i32,
}

fn words(bytes: i32) -> usize {
    usize::try_from(bytes).unwrap_or(0) / 2
}

impl RawShape {
    /// # Safety
    /// The arrays must be null or readable for `vertex_count` elements that stay unchanged for `'a`.
    unsafe fn vertices<'a>(&self) -> Vertices<'a> {
        // SAFETY: promised by the caller.
        unsafe {
            Vertices {
                positions: elements(self.positions, self.vertex_count, 1),
                normals: elements(self.normals, self.vertex_count, 1),
                uvs: elements(self.uvs, self.vertex_count, 1),
                ..Default::default()
            }
        }
    }
}

/// # Safety
/// The arrays of `shape` must be null or readable for their sizes.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_new_shape_buffer(
    backend: &mut Backend,
    shape: &RawShape,
    dynamic: bool,
) -> Option<Box<ShapeBuffer>> {
    // SAFETY: promised by the caller.
    let (vertices, faces, sections) = unsafe {
        (
            shape.vertices(),
            elements(shape.faces, shape.faces_size / 2, 1),
            elements(shape.sections, shape.section_count, 1),
        )
    };
    let layout = Layout { corners: words(shape.corners), size: words(shape.face_size) };
    let faces = Faces::new(faces, layout);
    let sections = sections.iter().map(|&[begin, end]| words(begin)..words(end));
    ShapeBuffer::new(&mut backend.device, &vertices, &faces, sections, dynamic).map(Box::new)
}

#[no_mangle]
pub extern "C" fn prs_gl33_delete_shape_buffer(
    backend: &mut Backend,
    buffer: Option<Box<ShapeBuffer>>,
) {
    if let Some(buffer) = buffer {
        buffer.delete(&mut backend.device);
    }
}

/// # Safety
/// The arrays of vertices of `shape` must be null or readable for their size.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_update_shape_buffer(
    backend: &Backend,
    buffer: &ShapeBuffer,
    shape: &RawShape,
    changed: bool,
) -> bool {
    // SAFETY: promised by the caller.
    buffer.update(&backend.device, unsafe { &shape.vertices() }, changed)
}

#[no_mangle]
pub extern "C" fn prs_gl33_shape_buffer_range(
    buffer: &ShapeBuffer,
    begin: i32,
    end: i32,
) -> MeshRange {
    buffer.range(begin, end).unwrap_or_default()
}

#[no_mangle]
pub extern "C" fn prs_gl33_bind_mesh(
    backend: &mut Backend,
    array: u32,
    texture0: u32,
    texture1: u32,
) {
    backend.device.bind_mesh(array, [texture0, texture1]);
}

#[no_mangle]
pub extern "C" fn prs_gl33_draw_mesh(backend: &Backend, first: i32, count: i32, instances: i32) {
    backend.device.draw_mesh(first, count, instances);
}

#[no_mangle]
pub extern "C" fn prs_gl33_clear(backend: &Backend, clear_color: bool, color: u32, depth: bool) {
    backend.device.clear(clear_color.then_some(PackedColor(color)), depth);
}

#[no_mangle]
pub extern "C" fn prs_gl33_new_queue_buffers(
    backend: &mut Backend,
    vertex_count: usize,
    index_count: usize,
) -> QueueBuffers {
    QueueBuffers::new(&mut backend.device, vertex_count, index_count)
}

#[no_mangle]
pub extern "C" fn prs_gl33_delete_queue_buffers(backend: &mut Backend, buffers: QueueBuffers) {
    buffers.delete(&mut backend.device);
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Size {
    width: i32,
    height: i32,
}

impl From<Size> for [i32; 2] {
    fn from(size: Size) -> Self {
        [size.width, size.height]
    }
}

#[no_mangle]
pub extern "C" fn prs_gl33_reset_target(backend: &mut Backend) {
    backend.buffers.target = FrameTarget::default();
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_render_scale(backend: &mut Backend, scale: f32) {
    backend.buffers.target.set_scale(scale);
}

#[no_mangle]
pub extern "C" fn prs_gl33_render_scale(backend: &Backend) -> f32 {
    backend.buffers.target.scale()
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_samples(backend: &mut Backend, samples: i32) {
    backend.buffers.target.set_samples(samples);
}

#[no_mangle]
pub extern "C" fn prs_gl33_samples(backend: &Backend) -> i32 {
    backend.buffers.target.samples()
}

#[no_mangle]
pub extern "C" fn prs_gl33_is_antialiased(backend: &Backend) -> bool {
    backend.buffers.target.is_antialiased()
}

#[no_mangle]
pub extern "C" fn prs_gl33_target_size(backend: &Backend, window: Size) -> Size {
    let [width, height] = backend.buffers.target.size(window.into());
    Size { width, height }
}

#[no_mangle]
pub extern "C" fn prs_gl33_delete_target(backend: &mut Backend) {
    backend.buffers.target.delete(&backend.device);
}

#[no_mangle]
pub extern "C" fn prs_gl33_apply_target(backend: &mut Backend, window: Size) {
    backend.buffers.target.apply(&backend.device, window.into());
}

#[no_mangle]
pub extern "C" fn prs_gl33_resolve_target(backend: &Backend, window: Size) {
    backend.buffers.target.resolve(&backend.device, window.into());
}

#[no_mangle]
pub extern "C" fn prs_gl33_bind_target(backend: &Backend, window: Size) {
    backend.buffers.target.bind(&backend.device, window.into());
}

/// # Safety
/// `rgb` must be null or belong to the caller for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_capture(
    backend: &Backend,
    window: Size,
    rgb: *mut u8,
    size: usize,
) -> bool {
    // SAFETY: promised by the caller.
    let rgb = unsafe { elements_mut(rgb, size) };
    backend.buffers.target.capture(&backend.device, window.into(), rgb)
}

#[no_mangle]
pub extern "C" fn prs_gl33_count_not_black(backend: &Backend, window: Size) -> i32 {
    backend.buffers.target.count_not_black(&backend.device, window.into()).unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn prs_gl33_sample_pixel(
    backend: &Backend,
    window: Size,
    x: i32,
    y: i32,
    rgb: &mut [u8; 3],
) -> bool {
    let pixel = backend.buffers.target.sample(&backend.device, window.into(), [x, y]);
    if let Some(pixel) = pixel {
        *rgb = pixel;
    }
    pixel.is_some()
}

/// `Casters`, with numbers of vertices.
#[repr(C)]
pub struct RawCasters {
    solid: *const f32,
    solid_count: i32,
    alpha: *const f32,
    alpha_count: i32,
    batches: *const AlphaBatch,
    batch_count: i32,
}

/// # Safety
/// `lights` must be null or readable for `count` matrices, and the arrays of `casters` be null or
/// readable for their numbers of vertices and batches.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_draw_shadow_maps(
    backend: &mut Backend,
    lights: *const [f32; 16],
    count: i32,
    resolution: i32,
    casters: &RawCasters,
) -> u32 {
    // SAFETY: promised by the caller.
    let (lights, casters) = unsafe {
        let casters = Casters {
            solid: elements(casters.solid, casters.solid_count, 3),
            alpha: elements(casters.alpha, casters.alpha_count, 5),
            batches: elements(casters.batches, casters.batch_count, 1),
        };
        (elements(lights, count, 1), casters)
    };
    let shadows = &mut backend.buffers.shadows;
    shadows.draw(&mut backend.device, lights, resolution, &casters).unwrap_or(0)
}

/// # Safety
/// `vertices` must be null or readable for `count` vertices, and `depth` must be null or belong to
/// the caller for the square of `resolution`.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_probe_shadow_depth(
    backend: &mut Backend,
    light: Option<&[f32; 16]>,
    vertices: *const f32,
    count: i32,
    resolution: i32,
    depth: *mut f32,
) -> bool {
    let Some(light) = light.filter(|_| !depth.is_null()) else {
        return false;
    };
    let size = usize::try_from(resolution).unwrap_or(0).pow(2);
    // SAFETY: promised by the caller.
    let (vertices, depth) = unsafe { (elements(vertices, count, 3), elements_mut(depth, size)) };
    let shadows = &mut backend.buffers.shadows;
    shadows.probe(&mut backend.device, light, vertices, resolution, depth)
}

/// # Safety
/// `gray` must be null or belong to the caller for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_shadow_map_picture(
    backend: &Backend,
    resolution: i32,
    cascades: i32,
    gray: *mut u8,
    size: usize,
) -> bool {
    // SAFETY: promised by the caller.
    let gray = unsafe { elements_mut(gray, size) };
    backend.buffers.shadows.picture(&backend.device, resolution, cascades, gray)
}
