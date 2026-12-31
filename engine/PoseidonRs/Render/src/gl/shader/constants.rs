//! What the shaders read besides textures and vertices: a block of constants for the vertex shaders,
//! one for the pixel shaders, and the matrices of the instances. Blocks are slots of four numbers.

use poseidon_core::math::{fast_fmod, Vector3};

use super::{FrameState, MaterialLight, MAX_LAMPS};
use crate::color::Color;
use crate::gl::{names, Device, Gl};
use crate::light::{Lamp, Material};
use crate::matrix::GfxMatrix;
use crate::pass::byte_enum;

/// Slots of the block for vertex shaders: `VSConst`.
pub mod vertex_slot {
    pub const PROJECTION: usize = 0;
    pub const VIEW: usize = 4;
    pub const WORLD: usize = 8;
    pub const SUN_DIR: usize = 12;
    pub const AMBIENT: usize = 13;
    pub const DIFFUSE: usize = 14;
    pub const EMISSIVE: usize = 15;
    pub const FOG: usize = 16;
    pub const CAMERA: usize = 17;
    pub const SPECULAR: usize = 18;
    pub const SPECULAR_ENABLED: usize = 19;
    pub const SUN_ENABLED: usize = 20;
    /// Only this one is for the screen, so the matrices stay when something flat is drawn.
    pub const SCREEN_SCALE: usize = 21;
    pub const TEXTURE_MATRIX_0: usize = 24;
    pub const TEXTURE_MATRIX_1: usize = 28;
    pub const TEXTURE_CONTROL: usize = 32;
    pub const LAMP_COUNT: usize = 33;
    pub const LAMP_POSITION: usize = 34;
    pub const LAMP_DIFFUSE: usize = 42;
    pub const LAMP_AMBIENT: usize = 50;
    pub const LAMP_DIRECTION: usize = 58;
}

/// Slots of the block for pixel shaders: `PSConstants::Slot` and what `UpdateShadowMapLitState` sets.
pub mod pixel_slot {
    pub const FOG_COLOR: usize = 0;
    pub const ALPHA_REF: usize = 1;
    pub const SHADOW_CONTROL: usize = 2;
    /// The colour of an object as a whole.
    pub const CONST_COLOR: usize = 3;
    pub const LIGHT_DIR: usize = 4;
    pub const GRASS_1: usize = 5;
    pub const GRASS_2: usize = 6;
    pub const RGB_EYE: usize = 7;
    pub const CASCADE_MATRICES: usize = 8;
    pub const CASCADE_DISTANCES: usize = 24;
    pub const CASCADE_CONTROL: usize = 25;
    pub const CAMERA_DIRECTION: usize = 26;
}

const SLOT: usize = 16;
/// Room for four more matrices after the lamps, which nothing uses.
const VERTEX_SIZE: usize = 70 * SLOT;
const PIXEL_SIZE: usize = 27 * SLOT;
const MATRIX_SIZE: usize = 4 * SLOT;
/// A buffer with room for more is not certain to work.
const MAX_INSTANCES: usize = 256;

/// The bytes of a block. Comparing them is what tells whether it has changed.
#[derive(Clone, PartialEq)]
struct Block<const SIZE: usize>([u8; SIZE]);

impl<const SIZE: usize> Default for Block<SIZE> {
    fn default() -> Self {
        Self([0; SIZE])
    }
}

impl<const SIZE: usize> Block<SIZE> {
    /// What does not fit is ignored.
    fn set<'a>(&mut self, slot: usize, values: impl IntoIterator<Item = &'a f32>) {
        let to = self.0.get_mut(slot.saturating_mul(SLOT)..).unwrap_or_default();
        for (to, value) in to.chunks_exact_mut(4).zip(values) {
            to.copy_from_slice(&value.to_ne_bytes());
        }
    }

    /// Row by row, which is much faster than one iterator over all numbers. Each mesh does this.
    fn set_matrix(&mut self, slot: usize, matrix: &GfxMatrix) {
        for (i, row) in matrix.iter().enumerate() {
            self.set(slot + i, row);
        }
    }
}

byte_enum! {
    /// How a texture lies on a surface: the `TexGenMode` of `EngineGL33`.
    TexGen { Fixed, None, Detail, Grass, Water, }
}

/// The shadow map of the last frame that had one, for `UpdateShadowMapLitState`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ShadowMap {
    /// 0 if there is none.
    pub texture: u32,
    /// The width of a cascade in pixels.
    pub resolution: i32,
    pub cascades: i32,
    /// How many of the cascades are spheres around the camera. They come first.
    pub spheres: i32,
    pub matrices: [f32; 64],
    /// Up to which distance each cascade is used.
    pub distances: [f32; 4],
    pub camera_direction: [f32; 3],
    /// From 0 at night to 1.
    pub sun: f32,
    /// How much light remains in shadow.
    pub darkness: f32,
    pub fade_range: f32,
    pub bias: f32,
}

/// Buffers are 0 before they are made.
#[derive(Default)]
pub struct Constants {
    vertex: Block<VERTEX_SIZE>,
    vertex_buffer: u32,
    instance_buffer: u32,
    pixel: Block<PIXEL_SIZE>,
    pixel_buffer: u32,
    /// What was uploaded last, and into which buffer: a new one is empty.
    pixel_uploaded: Option<(u32, Block<PIXEL_SIZE>)>,
}

/// Makes a buffer that shaders see with this number.
fn make_buffer(gl: &dyn Gl, size: usize, binding: u32) -> u32 {
    let buffer = gl.gen_buffer();
    gl.bind_buffer(names::UNIFORM_BUFFER, buffer);
    gl.buffer_room(names::UNIFORM_BUFFER, size, names::DYNAMIC_DRAW);
    gl.bind_buffer_base(names::UNIFORM_BUFFER, binding, buffer);
    buffer
}

fn delete_buffer(gl: &dyn Gl, buffer: &mut u32) {
    if *buffer != 0 {
        gl.delete_buffer(*buffer);
        *buffer = 0;
    }
}

impl Constants {
    pub(super) fn make_vertex_buffers(&mut self, gl: &dyn Gl) {
        self.vertex_buffer = make_buffer(gl, VERTEX_SIZE, 0);
        self.instance_buffer = make_buffer(gl, MAX_INSTANCES * MATRIX_SIZE, 2);
    }

    pub(super) fn make_pixel_buffer(&mut self, gl: &dyn Gl) {
        self.pixel_buffer = make_buffer(gl, PIXEL_SIZE, 1);
    }

    /// The buffer for instances stays, like in C++, which forgets it.
    pub(super) fn delete_vertex_buffer(&mut self, gl: &dyn Gl) {
        delete_buffer(gl, &mut self.vertex_buffer);
    }

    pub(super) fn delete_pixel_buffer(&mut self, gl: &dyn Gl) {
        delete_buffer(gl, &mut self.pixel_buffer);
    }

    /// `FlushVSConstants`
    pub fn flush_vertex(&self, gl: &dyn Gl) {
        if self.vertex_buffer != 0 {
            gl.bind_buffer(names::UNIFORM_BUFFER, self.vertex_buffer);
            gl.buffer_sub_data(names::UNIFORM_BUFFER, 0, &self.vertex.0);
        }
    }

    /// `FlushPSConstants`: does nothing if nothing has changed, which is often so.
    pub fn flush_pixel(&mut self, gl: &dyn Gl) {
        if self.pixel_buffer == 0 {
            return;
        }
        if let Some((buffer, block)) = &self.pixel_uploaded {
            if *buffer == self.pixel_buffer && *block == self.pixel {
                return;
            }
        }
        gl.bind_buffer(names::UNIFORM_BUFFER, self.pixel_buffer);
        gl.buffer_sub_data(names::UNIFORM_BUFFER, 0, &self.pixel.0);
        self.pixel_uploaded = Some((self.pixel_buffer, self.pixel.clone()));
    }

    /// `UploadPSConstant`; see [`pixel_slot`].
    pub fn set_pixel(&mut self, gl: &dyn Gl, slot: usize, values: &[f32; 4]) {
        self.pixel.set(slot, values);
        self.flush_pixel(gl);
    }

    /// `UploadPSFogColor`
    pub fn set_fog_color(&mut self, gl: &dyn Gl, Color { r, g, b, .. }: Color) {
        self.set_pixel(gl, pixel_slot::FOG_COLOR, &[r, g, b, 1.0]);
    }

    /// `UploadVSScreenConstants`: the size of what is drawn on, in pixels.
    pub fn set_screen_size(&mut self, gl: &dyn Gl, [width, height]: [i32; 2]) {
        let scale = [2.0 / width as f32, 2.0 / height as f32, 0.0, 0.0];
        self.vertex.set(vertex_slot::SCREEN_SCALE, &scale);
        self.flush_vertex(gl);
    }

    /// `UploadVSProjection`
    pub fn set_projection(&mut self, gl: &dyn Gl, projection: &GfxMatrix) {
        self.vertex.set_matrix(vertex_slot::PROJECTION, projection);
        self.flush_vertex(gl);
    }

    /// `UploadFrameConstants`. Positions are relative to the camera, so that is at 0.
    pub fn set_frame(&mut self, gl: &dyn Gl, frame: &FrameState) {
        let sun_enabled = f32::from(u8::from(frame.sun_enabled));
        self.vertex.set_matrix(vertex_slot::PROJECTION, &frame.projection);
        self.vertex.set_matrix(vertex_slot::VIEW, &frame.view);
        self.vertex.set(vertex_slot::SUN_DIR, &frame.sun_direction);
        self.vertex.set(vertex_slot::SUN_ENABLED, &[sun_enabled, 0.0, 0.0, 0.0]);
        self.vertex.set(vertex_slot::FOG, &frame.fog);
        self.vertex.set(vertex_slot::CAMERA, &[0.0; 4]);
        self.vertex.set(vertex_slot::TEXTURE_CONTROL, &[0.0; 4]);
        self.flush_vertex(gl);
        let [r, g, b, a] = frame.fog_color;
        self.set_fog_color(gl, Color { r, g, b, a });
    }

    /// `SetShaderFogEnabled`: the `fog` of a [`FrameState`].
    pub fn set_fog(&mut self, gl: &dyn Gl, fog: &[f32; 4]) {
        self.vertex.set(vertex_slot::FOG, fog);
        self.flush_vertex(gl);
    }

    /// `UploadVSWorldMatrix`: the matrix of the first instance.
    pub fn set_world(&mut self, gl: &dyn Gl, matrix: &GfxMatrix) {
        self.vertex.set_matrix(vertex_slot::WORLD, matrix);
        let start = vertex_slot::WORLD * SLOT;
        let bytes = &self.vertex.0[start..start + MATRIX_SIZE];
        let (buffer, offset) = match (self.instance_buffer, self.vertex_buffer) {
            (0, 0) => return,
            (0, vertex_buffer) => (vertex_buffer, start),
            (instance_buffer, _) => (instance_buffer, 0),
        };
        gl.bind_buffer(names::UNIFORM_BUFFER, buffer);
        gl.buffer_sub_data(names::UNIFORM_BUFFER, offset, bytes);
    }

    /// `UploadWorldInstances`. More than 256 are ignored.
    pub fn set_instances(&self, gl: &dyn Gl, matrices: &[GfxMatrix]) {
        if self.instance_buffer == 0 || matrices.is_empty() {
            return;
        }
        let numbers = matrices.iter().take(MAX_INSTANCES).flatten().flatten();
        let bytes: Vec<u8> = numbers.flat_map(|number| number.to_ne_bytes()).collect();
        gl.bind_buffer(names::UNIFORM_BUFFER, self.instance_buffer);
        gl.buffer_sub_data(names::UNIFORM_BUFFER, 0, &bytes);
    }

    /// `UpdateShadowMapLitState`: `None` draws without shadows.
    pub fn set_shadow_map(&mut self, device: &mut Device, map: Option<&ShadowMap>) {
        // The defaults change nothing even if a shader does not ask whether there is a map.
        let mut control = [0.0, 0.0, 1.0, 0.0];
        let mut distances = [0.0; 4];
        let mut cascade_control = [0.0; 4];
        let mut direction = [0.0, 0.0, 1.0, 0.0];
        if let Some(map) = map.filter(|map| map.texture != 0 && map.cascades > 0) {
            let cascades = map.cascades.min(4) as usize;
            let light_left = 1.0 - map.sun * (1.0 - map.darkness);
            let pixel = if map.resolution > 0 { 1.0 / map.resolution as f32 } else { 0.0 };
            control = [1.0, 0.0, light_left, pixel];
            cascade_control = [map.cascades as f32, map.fade_range, map.bias, map.spheres as f32];
            distances[..cascades].copy_from_slice(&map.distances[..cascades]);
            direction[..3].copy_from_slice(&map.camera_direction);
            self.pixel.set(pixel_slot::CASCADE_MATRICES, &map.matrices[..cascades * 16]);
            device.activate_unit(2);
            device.gl.bind_texture(names::TEXTURE_2D_ARRAY, map.texture);
            device.activate_unit(0);
        }
        self.pixel.set(pixel_slot::SHADOW_CONTROL, &control);
        self.pixel.set(pixel_slot::CASCADE_DISTANCES, &distances);
        self.pixel.set(pixel_slot::CASCADE_CONTROL, &cascade_control);
        self.pixel.set(pixel_slot::CAMERA_DIRECTION, &direction);
        self.flush_pixel(&*device.gl);
    }

    /// `UploadVSMaterialConstants`: what the surface reflects of the sun.
    pub(super) fn set_material(&mut self, gl: &dyn Gl, material: &Material, light: &MaterialLight) {
        let (diffuse, ambient) = material.reflect(light.diffuse, light.ambient);
        let specular = light.diffuse * material.specular;
        let power = material.specular_power;
        let four = |Color { r, g, b, a }: Color| [r, g, b, a];
        self.vertex.set(vertex_slot::AMBIENT, &four(ambient));
        self.vertex.set(vertex_slot::DIFFUSE, &four(diffuse));
        self.vertex.set(vertex_slot::EMISSIVE, &four(material.emissive));
        let shine = [specular.r, specular.g, specular.b, power as f32];
        self.vertex.set(vertex_slot::SPECULAR, &shine);
        let has_shine = f32::from(u8::from(power > 0));
        self.vertex.set(vertex_slot::SPECULAR_ENABLED, &[has_shine, 0.0, 0.0, 0.0]);
        self.flush_vertex(gl);
    }

    /// `UploadVSLights`: the first eight lamps count, and only if it is dark. `night` is how dark.
    pub(super) fn set_lamps(
        &mut self,
        gl: &dyn Gl,
        lamps: &[Lamp],
        material: &Material,
        night: f32,
        [x, y, z]: [f32; 3],
    ) {
        let lamps = if night > 0.0 { &lamps[..lamps.len().min(MAX_LAMPS)] } else { &[] };
        let (diffuse, ambient) = (material.diffuse * night, material.ambient * night);
        for (i, lamp) in lamps.iter().enumerate() {
            let position = lamp.position - Vector3::new(x, y, z);
            let direction = lamp.direction.normalized();
            let is_reflector = f32::from(u8::from(lamp.is_reflector));
            let (diffuse, ambient) = (lamp.diffuse * diffuse, lamp.ambient * ambient);
            let slots = [
                (vertex_slot::LAMP_POSITION, [position.x, position.y, position.z, lamp.start]),
                (
                    vertex_slot::LAMP_DIRECTION,
                    [direction.x, direction.y, direction.z, is_reflector],
                ),
                (vertex_slot::LAMP_DIFFUSE, [diffuse.r, diffuse.g, diffuse.b, 0.0]),
                (vertex_slot::LAMP_AMBIENT, [ambient.r, ambient.g, ambient.b, 0.0]),
            ];
            for (slot, values) in slots {
                self.vertex.set(slot + i, &values);
            }
        }
        self.vertex.set(vertex_slot::LAMP_COUNT, &[lamps.len() as f32]);
        self.flush_vertex(gl);
    }

    /// `UploadVSTexGenConstants`. `time` is the clock of the game in seconds, which moves the water.
    pub fn set_tex_gen(&mut self, gl: &dyn Gl, mode: TexGen, time: f32) {
        // The shaders multiply the third row by 0, so in fact nothing moves. It does with Direct3D,
        // which is where this comes from.
        let zoom = |zoom: f32, [u, v]: [f32; 2]| {
            [zoom, 0.0, 0.0, 0.0, 0.0, zoom, 0.0, 0.0, u, v, zoom, 0.0, 0.0, 0.0, 0.0, 1.0]
        };
        let control = match mode {
            TexGen::Fixed | TexGen::None => [0.0; 4],
            TexGen::Detail | TexGen::Grass => {
                self.vertex.set(vertex_slot::TEXTURE_MATRIX_1, &zoom(32.0, [0.0; 2]));
                [0.0, 1.0, 0.0, 0.0]
            }
            TexGen::Water => {
                let slow = (time * 0.04).sin();
                let fast = fast_fmod(time * 0.3 + (time * 0.5).sin() * 0.5, 2.0);
                self.vertex.set(vertex_slot::TEXTURE_MATRIX_0, &zoom(1.0, [slow * 0.5, slow]));
                self.vertex.set(vertex_slot::TEXTURE_MATRIX_1, &zoom(64.0, [fast * 0.5, fast]));
                [1.0, 1.0, 0.0, 0.0]
            }
        };
        self.vertex.set(vertex_slot::TEXTURE_CONTROL, &control);
        self.flush_vertex(gl);
    }
}
