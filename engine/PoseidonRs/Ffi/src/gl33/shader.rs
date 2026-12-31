//! `poseidon_render::gl::shader`.

use poseidon_core::math::Vector3;
use poseidon_render::color::Color;
use poseidon_render::gl::shader::{MaterialKey, MaterialLight, ShadowMap};
use poseidon_render::gl::Backend;
use poseidon_render::light::{Lamp, Material};

use crate::bytes;
use crate::render::elements;

const _: () = assert!(size_of::<ShadowMap>() == 316 && size_of::<RawMaterialLight>() == 36);

#[no_mangle]
pub extern "C" fn prs_gl33_new_engine(backend: &mut Backend) {
    backend.new_engine();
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
    backend.draw.pass.forget_constant_color();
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

/// `prs_gl33_material_light`
#[repr(C)]
pub struct RawMaterialLight {
    diffuse: Color,
    ambient: Color,
    night: f32,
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
    light: &RawMaterialLight,
    sun: Option<&Vector3>,
) {
    // SAFETY: promised by the caller.
    let lamps = unsafe { elements(lamps, count) };
    let key = MaterialKey { without_sun, lamps: lamps_key };
    let Backend { device, shaders, draw, .. } = backend;
    let &RawMaterialLight { diffuse, ambient, night } = light;
    let light = MaterialLight { diffuse, ambient, night, camera: draw.pass.camera() };
    shaders.set_material(device, material, key, lamps, &light, sun.copied());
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
pub extern "C" fn prs_gl33_apply_gamma(backend: &mut Backend, gamma: f32, width: i32, height: i32) {
    backend.apply_gamma(gamma, [width, height]);
}

#[no_mangle]
pub extern "C" fn prs_gl33_destroy_gamma(backend: &mut Backend) {
    backend.shaders.gamma.destroy(&mut backend.device);
}
