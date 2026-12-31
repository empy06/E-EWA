//! `poseidon_render::gl::shader`.

use poseidon_core::math::Vector3;
use poseidon_render::color::Color;
use poseidon_render::gl::shader::{
    FrameState, MaterialKey, MaterialLight, PixelShader, ShadowMap, TexGen, VertexShader, View,
};
use poseidon_render::gl::Backend;
use poseidon_render::light::{Lamp, Material};
use poseidon_render::matrix::GfxMatrix;

use crate::bytes;
use crate::render::elements;

const _: () = assert!(size_of::<FrameState>() == 272 && size_of::<View>() == 156);
const _: () = assert!(size_of::<ShadowMap>() == 316 && size_of::<MaterialLight>() == 48);

#[no_mangle]
pub extern "C" fn prs_gl33_new_engine(backend: &mut Backend) {
    backend.shaders.new_engine();
}

/// # Safety
/// `folder` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_set_shader_overrides(
    backend: &mut Backend,
    folder: *const u8,
    size: usize,
) {
    // SAFETY: promised by the caller.
    let folder = unsafe { bytes(folder, size) };
    backend.shaders.set_overrides(&backend.device, folder);
}

#[no_mangle]
pub extern "C" fn prs_gl33_init_vertex_shaders(backend: &mut Backend) {
    backend.shaders.init_vertex_shaders(&backend.device);
}

/// # Safety
/// `cache_folder` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_init_pixel_shaders(
    backend: &mut Backend,
    cache_folder: *const u8,
    size: usize,
    fog: Color,
) {
    // SAFETY: promised by the caller.
    let cache_folder = unsafe { bytes(cache_folder, size) };
    backend.shaders.init_pixel_shaders(&backend.device, cache_folder, fog);
}

#[no_mangle]
pub extern "C" fn prs_gl33_deinit_vertex_shaders(backend: &mut Backend) {
    backend.shaders.deinit_vertex_shaders(&backend.device);
}

#[no_mangle]
pub extern "C" fn prs_gl33_deinit_pixel_shaders(backend: &mut Backend) {
    backend.shaders.deinit_pixel_shaders(&backend.device);
}

/// A number that is no shader is ignored.
#[no_mangle]
pub extern "C" fn prs_gl33_select_vertex_shader(
    backend: &mut Backend,
    shader: u8,
    array: u32,
    sun: Option<&Vector3>,
) {
    if let Some(shader) = VertexShader::from_u8(shader) {
        backend.shaders.select_vertex_shader(&mut backend.device, shader, array, sun.copied());
    }
}

/// A number that is no shader is ignored.
#[no_mangle]
pub extern "C" fn prs_gl33_select_pixel_shader(
    backend: &mut Backend,
    shader: u8,
    sun: Option<&Vector3>,
) {
    if let Some(shader) = PixelShader::from_u8(shader) {
        backend.shaders.select_pixel_shader(&backend.device, shader, sun.copied());
    }
}

#[no_mangle]
pub extern "C" fn prs_gl33_vertex_shader(backend: &Backend) -> u8 {
    let count = VertexShader::VALUES.len() as u8;
    backend.shaders.selected().vertex.map_or(count, |shader| shader as u8)
}

#[no_mangle]
pub extern "C" fn prs_gl33_frame_state(view: &View, result: &mut FrameState) {
    *result = FrameState::new(view);
}

#[no_mangle]
pub extern "C" fn prs_gl33_flush_vertex_constants(backend: &mut Backend) {
    backend.shaders.constants.flush_vertex(&*backend.device.gl);
}

#[no_mangle]
pub extern "C" fn prs_gl33_flush_pixel_constants(backend: &mut Backend) {
    backend.shaders.constants.flush_pixel(&*backend.device.gl);
}

/// A slot that does not exist is ignored.
#[no_mangle]
pub extern "C" fn prs_gl33_set_pixel_constant(
    backend: &mut Backend,
    slot: usize,
    values: &[f32; 4],
) {
    backend.shaders.constants.set_pixel(&*backend.device.gl, slot, values);
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_fog_color(backend: &mut Backend, color: Color) {
    backend.shaders.constants.set_fog_color(&*backend.device.gl, color);
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_screen_size(backend: &mut Backend, width: i32, height: i32) {
    backend.shaders.constants.set_screen_size(&*backend.device.gl, [width, height]);
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_projection(backend: &mut Backend, projection: &GfxMatrix) {
    backend.shaders.constants.set_projection(&*backend.device.gl, projection);
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_frame(backend: &mut Backend, frame: &FrameState) {
    backend.shaders.constants.set_frame(&*backend.device.gl, frame);
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_fog(backend: &mut Backend, fog: &[f32; 4]) {
    backend.shaders.constants.set_fog(&*backend.device.gl, fog);
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_world(backend: &mut Backend, matrix: &GfxMatrix) {
    backend.shaders.constants.set_world(&*backend.device.gl, matrix);
}

/// # Safety
/// `matrices` must be readable for `count` matrices.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_set_instances(
    backend: &mut Backend,
    matrices: *const GfxMatrix,
    count: i32,
) {
    // SAFETY: promised by the caller.
    let matrices = unsafe { elements(matrices, count) };
    backend.shaders.constants.set_instances(&*backend.device.gl, matrices);
}

/// A number that is no mode is taken as 0, which leaves textures as they are.
#[no_mangle]
pub extern "C" fn prs_gl33_set_tex_gen(backend: &mut Backend, mode: u8, time: f32) {
    let mode = TexGen::from_u8(mode).unwrap_or_default();
    backend.shaders.constants.set_tex_gen(&*backend.device.gl, mode, time);
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_shadow_map(backend: &mut Backend, map: Option<&ShadowMap>) {
    backend.shaders.constants.set_shadow_map(&mut backend.device, map);
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_grass(backend: &mut Backend, grass: &[f32; 4]) {
    backend.shaders.set_grass(&backend.device, *grass);
}

#[no_mangle]
pub extern "C" fn prs_gl33_night_eye_changes(backend: &Backend, night: f32) -> bool {
    backend.shaders.night_eye_changes(night)
}

#[no_mangle]
pub extern "C" fn prs_gl33_set_night_eye(backend: &mut Backend, night: f32, sun: Option<&Vector3>) {
    backend.shaders.set_night_eye(&backend.device, night, sun.copied());
}

#[no_mangle]
pub extern "C" fn prs_gl33_is_material_set(
    backend: &Backend,
    material: &Material,
    without_sun: bool,
    lamps: u64,
) -> bool {
    backend.shaders.is_material_set(material, MaterialKey { without_sun, lamps })
}

/// # Safety
/// `lamps` must be readable for `count` lamps.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_set_material(
    backend: &mut Backend,
    material: &Material,
    without_sun: bool,
    lamps_key: u64,
    lamps: *const Lamp,
    count: i32,
    light: &MaterialLight,
    sun: Option<&Vector3>,
) {
    // SAFETY: promised by the caller.
    let lamps = unsafe { elements(lamps, count) };
    let key = MaterialKey { without_sun, lamps: lamps_key };
    backend.shaders.set_material(&backend.device, material, key, lamps, light, sun.copied());
}

#[no_mangle]
pub extern "C" fn prs_gl33_forget_material(backend: &mut Backend) {
    backend.shaders.forget_material();
}

#[no_mangle]
pub extern "C" fn prs_gl33_start_material(backend: &mut Backend) {
    backend.shaders.start_material();
}

#[no_mangle]
pub extern "C" fn prs_gl33_apply_gamma(
    backend: &mut Backend,
    gamma: f32,
    width: i32,
    height: i32,
    sampler: u32,
) -> bool {
    backend.shaders.apply_gamma(&mut backend.device, gamma, [width, height], sampler)
}

#[no_mangle]
pub extern "C" fn prs_gl33_destroy_gamma(backend: &mut Backend) {
    backend.shaders.gamma.destroy(&mut backend.device);
}
