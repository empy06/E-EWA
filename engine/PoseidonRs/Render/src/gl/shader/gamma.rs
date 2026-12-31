//! The gamma of the whole picture. The window cannot be read by a shader, so it is copied into a
//! texture first.

use super::programs::{compile, link};
use crate::gl::{names, Device, Level};

/// Objects are 0 before they are made.
pub struct Gamma {
    texture: u32,
    array: u32,
    program: u32,
    /// Of `invGamma`.
    location: i32,
    /// Of the texture.
    size: [i32; 2],
    /// Making it has failed, which is not tried again.
    unavailable: bool,
}

impl Default for Gamma {
    fn default() -> Self {
        Self { texture: 0, array: 0, program: 0, location: -1, size: [0; 2], unavailable: false }
    }
}

impl Gamma {
    /// `DestroyGammaTarget`
    pub fn destroy(&mut self, device: &mut Device) {
        if self.texture != 0 {
            device.bindings.texture_deleted(self.texture);
            device.gl.delete_texture(self.texture);
        }
        if self.array != 0 {
            device.bindings.array_deleted(self.array);
            device.gl.delete_vertex_array(self.array);
        }
        if self.program != 0 {
            device.gl.delete_program(self.program);
        }
        *self = Self::default();
    }

    /// See `Shaders::apply_gamma`.
    pub(super) fn apply(
        &mut self,
        device: &mut Device,
        overrides: &[u8],
        gamma: f32,
        size: [i32; 2],
        sampler: u32,
    ) -> bool {
        let [width, height] = size;
        let is_visible = gamma <= 0.999 || gamma >= 1.001;
        if self.unavailable || !is_visible || width <= 0 || height <= 0 {
            return false;
        }
        if self.program == 0 && !self.make(device, overrides) {
            return false;
        }

        // These calls go around `Bindings`, which has to forget everything at the end.
        let gl = &*device.gl;
        gl.active_texture(names::TEXTURE0);
        gl.bind_texture(names::TEXTURE_2D, self.texture);
        if self.size != size {
            let (format, kind) = (names::RGBA, names::UNSIGNED_BYTE);
            gl.tex_image_2d(names::TEXTURE_2D, 0, names::RGBA8, size, format, kind, None);
            self.size = size;
        }
        gl.copy_tex_sub_image_2d(names::TEXTURE_2D, 0, 0, 0, 0, 0, width, height);
        gl.viewport(0, 0, width, height);

        // Every pixel gets drawn.
        gl.enable(names::DEPTH_TEST);
        gl.depth_func(names::ALWAYS);
        gl.depth_mask(false);
        gl.disable(names::BLEND);
        gl.disable(names::CULL_FACE);
        gl.disable(names::SCISSOR_TEST);

        gl.use_program(self.program);
        gl.uniform_1f(self.location, 1.0 / gamma);
        // A sampler would count more than how the texture was set up, and ask for smaller versions
        // that it does not have.
        gl.bind_sampler(0, 0);
        gl.bind_vertex_array(self.array);
        // One triangle that is larger than the window.
        gl.draw_arrays(names::TRIANGLES, 0, 3);

        gl.bind_vertex_array(0);
        gl.bind_texture(names::TEXTURE_2D, 0);
        gl.bind_sampler(0, sampler);
        gl.use_program(0);
        device.bindings.invalidate();
        true
    }

    fn make(&mut self, device: &Device, overrides: &[u8]) -> bool {
        let gl = &*device.gl;
        let shaders = [(names::VERTEX_SHADER, "vsGamma"), (names::FRAGMENT_SHADER, "psGamma")]
            .map(|(kind, name)| compile(device, overrides, kind, name));
        let program = match shaders {
            [Some(vertex), Some(pixel)] => link(device, [vertex, pixel], "gamma", false),
            _ => None,
        };
        for shader in shaders.into_iter().flatten() {
            gl.delete_shader(shader);
        }
        let Some(program) = program else {
            device.log(
                Level::Error,
                format_args!("GL33: gamma program failed to build, gamma correction disabled"),
            );
            self.unavailable = true;
            return false;
        };
        self.program = program;
        gl.use_program(program);
        gl.uniform_1i(gl.get_uniform_location(program, c"frame"), 0);
        self.location = gl.get_uniform_location(program, c"invGamma");
        self.array = gl.gen_vertex_array();
        self.texture = gl.gen_texture();
        gl.active_texture(names::TEXTURE0);
        gl.bind_texture(names::TEXTURE_2D, self.texture);
        for (what, value) in [
            (names::TEXTURE_MIN_FILTER, names::NEAREST),
            (names::TEXTURE_MAG_FILTER, names::NEAREST),
            (names::TEXTURE_WRAP_S, names::CLAMP_TO_EDGE),
            (names::TEXTURE_WRAP_T, names::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i(names::TEXTURE_2D, what, value as i32);
        }
        true
    }
}
