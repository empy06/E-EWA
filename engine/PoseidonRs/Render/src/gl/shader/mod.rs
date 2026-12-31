//! Shaders and what they get: `EngineGL33_Shaders.cpp`, `EngineGL33_Material.cpp`, and the grass of
//! `EngineGL33_Draw.cpp`.
//!
//! Every setter uploads the constants at once, like C++, because the calls must be the same.
//!
//! Left out are `BuildPassState`, `UploadPassConstants`, `UploadVSViewConstants` and
//! `PlaneDistance2`, which nothing calls, and the check of debug builds that the sun stays the same
//! during a frame.

mod cache;
mod constants;
mod frame;
mod gamma;
mod material;
mod programs;
mod source;

#[cfg(test)]
mod tests;

use poseidon_core::math::Vector3;

use super::{Device, Level};
use crate::color::Color;
use crate::pass::byte_enum;

pub use constants::{pixel_slot, vertex_slot, Constants, ShadowMap, TexGen};
pub use frame::{FrameState, View};
pub use gamma::Gamma;
pub use material::{MaterialKey, MaterialLight, MAX_LAMPS};
pub use programs::{Selection, Specular, Time};

use material::MaterialSet;
use programs::Programs;

byte_enum! {
    /// `VertexShaderID`
    VertexShader {
        /// For points on the screen.
        Screen,
        Transform,
        /// Without light, for shadows.
        Shadow,
    }
}

byte_enum! {
    /// `PixelShaderID`
    PixelShader { Normal, Detail, Grass, Water, Flat, Shadow, }
}

/// The part of the backend for shaders. It outlives the engine, like the static variables of C++.
#[derive(Default)]
pub struct Shaders {
    pub constants: Constants,
    pub gamma: Gamma,
    programs: Programs,
    selected: Selection,
    /// The first two are used.
    grass: [f32; 4],
    night_eye: f32,
    material: MaterialSet,
}

impl Shaders {
    /// There is a new `EngineGL33`: forgets what belonged to the last one.
    pub fn new_engine(&mut self) {
        self.programs.forget();
        self.gamma = Gamma::default();
        self.selected = Selection::default();
        self.grass = [0.0; 4];
        self.night_eye = 0.0;
        self.material = MaterialSet::default();
    }

    /// `SetShaderOverrideDir`: a folder with files like `psNormal.glsl`, which are used instead of the
    /// shaders in the program. None if it is empty.
    pub fn set_overrides(&mut self, device: &Device, folder: &[u8]) {
        self.programs.overrides = folder.to_vec();
        if !folder.is_empty() {
            let folder = String::from_utf8_lossy(folder);
            device.log(Level::Info, format_args!("GL33: shader override dir = '{folder}'"));
        }
    }

    pub fn init_vertex_shaders(&mut self, device: &Device) {
        self.programs.compile_vertex_shaders(device);
        self.constants.make_vertex_buffers(&*device.gl);
        self.selected.vertex = None;
    }

    /// Links all programs, or takes them from the file in `cache_folder`. It is day afterwards.
    pub fn init_pixel_shaders(&mut self, device: &Device, cache_folder: &[u8], fog: Color) {
        self.programs.link_all(device, cache_folder);
        let gl = &*device.gl;
        self.constants.make_pixel_buffer(gl);
        self.constants.set_fog_color(gl, fog);
        // The shaders multiply by it, and not every draw sets it.
        self.constants.set_pixel(gl, pixel_slot::CONST_COLOR, &[1.0; 4]);
        self.constants.set_pixel(gl, pixel_slot::RGB_EYE, &DAY);
        self.night_eye = 0.0;
        let selection = Selection {
            pixel: Some(PixelShader::Normal),
            time: Time::Day,
            specular: Specular::Without,
            ..self.selected
        };
        self.select(device, selection, None);
    }

    pub fn deinit_vertex_shaders(&mut self, device: &Device) {
        self.programs.delete_vertex_shaders(&*device.gl);
        self.constants.delete_vertex_buffer(&*device.gl);
    }

    pub fn deinit_pixel_shaders(&mut self, device: &Device) {
        self.programs.delete_programs(&*device.gl);
        self.constants.delete_pixel_buffer(&*device.gl);
    }

    pub fn selected(&self) -> Selection {
        self.selected
    }

    /// `array` is the vertex array with the layout that the shader reads. `sun` is the direction of
    /// the sun, for water; `None` if there is no scene.
    pub fn select_vertex_shader(
        &mut self,
        device: &mut Device,
        shader: VertexShader,
        array: u32,
        sun: Option<Vector3>,
    ) {
        if self.selected.vertex == Some(shader) {
            return;
        }
        self.selected.vertex = Some(shader);
        device.bind_array(array);
        self.select(device, self.selected, sun);
    }

    pub fn select_pixel_shader(
        &mut self,
        device: &Device,
        shader: PixelShader,
        sun: Option<Vector3>,
    ) {
        if self.selected.pixel != Some(shader) {
            self.select(device, Selection { pixel: Some(shader), ..self.selected }, sun);
        }
    }

    fn select_specular(&mut self, device: &Device, specular: Specular, sun: Option<Vector3>) {
        if self.selected.specular != specular {
            self.select(device, Selection { specular, ..self.selected }, sun);
        }
    }

    /// `DoSelectPixelShader`
    fn select(&mut self, device: &Device, selection: Selection, sun: Option<Vector3>) {
        let gl = &*device.gl;
        let linked = |shader| self.programs.get(selection, shader);
        if let Some((shader, program)) = selection.pixel.and_then(|s| Some((s, linked(s)?))) {
            gl.use_program(program);
            match (shader, sun) {
                (PixelShader::Grass, _) => self.upload_grass(device),
                (PixelShader::Water, Some(sun)) => {
                    self.constants.set_pixel(gl, pixel_slot::LIGHT_DIR, &[sun.x, sun.y, sun.z, 0.0])
                }
                // DIVERGENCE: C++ crashes for water without a scene. Here it keeps the last sun.
                _ => (),
            }
        } else if let Some(program) = linked(PixelShader::Flat) {
            gl.use_program(program);
        }
        self.selected = selection;
    }

    /// `SetGrassParams`. Small changes are ignored.
    pub fn set_grass(&mut self, device: &Device, grass: [f32; 4]) {
        let is_near = |(old, new): (&f32, &f32)| f64::from((old - new).abs()) < 0.001;
        if self.grass.iter().zip(&grass).all(is_near) {
            return;
        }
        self.grass = grass;
        if self.selected.pixel == Some(PixelShader::Grass) {
            self.upload_grass(device);
        }
    }

    fn upload_grass(&mut self, device: &Device) {
        for (slot, value) in [pixel_slot::GRASS_1, pixel_slot::GRASS_2].into_iter().zip(self.grass)
        {
            self.constants.set_pixel(&*device.gl, slot, &[0.0, 0.0, 0.0, value]);
        }
    }

    /// Whether [`Self::set_night_eye`] is worth it. What is queued has to be drawn before.
    pub fn night_eye_changes(&self, night: f32) -> bool {
        let is_near = (self.night_eye - night).abs() < 0.01;
        !is_near
    }

    /// `EnableNightEye`: how much the eye sees like at night, without colours, from 0 to 1.
    pub fn set_night_eye(&mut self, device: &Device, night: f32, sun: Option<Vector3>) {
        self.night_eye = night;
        let (time, eye) = if night > 0.01 {
            (Time::Night, [0.2, 0.9, 0.4, 1.0 - night])
        } else {
            (Time::Day, DAY)
        };
        if self.selected.time != time {
            self.select(device, Selection { time, ..self.selected }, sun);
        }
        self.constants.set_pixel(&*device.gl, pixel_slot::RGB_EYE, &eye);
    }

    /// `ApplyGammaPass`: draws the finished frame, `size` pixels, once more with another brightness.
    /// `sampler` belongs to unit 0. Returns whether it has changed the state of OpenGL, so that
    /// nothing is as `ApplyPipeline` has left it.
    pub fn apply_gamma(
        &mut self,
        device: &mut Device,
        gamma: f32,
        size: [i32; 2],
        sampler: u32,
    ) -> bool {
        let applied = self.gamma.apply(device, &self.programs.overrides, gamma, size, sampler);
        if applied {
            // Its program is not bound any more.
            self.selected.pixel = None;
        }
        applied
    }
}

/// How bright each colour looks to the eye, and how much of the colours stays.
const DAY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
