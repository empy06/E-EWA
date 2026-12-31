//! The OpenGL backend, `PoseidonGL33`. See `STEP3.md`, G5.

mod bind;
pub mod buffer;
pub mod draw;
pub mod names;
pub mod shader;
pub mod texture;

#[cfg(test)]
pub(crate) mod fake;

use std::ffi::CStr;
use std::fmt;

pub use bind::{BindCounts, Bindings};

use crate::matrix::GfxMatrix;
use crate::mesh::ScreenVertex;

/// Everything the backend keeps. There is one, which C++ makes with the first call and never frees.
pub struct Backend {
    pub device: Device,
    pub textures: texture::Textures,
    pub shaders: shader::Shaders,
    pub buffers: buffer::Buffers,
    pub draw: draw::Drawing,
}

impl Backend {
    pub fn new(device: Device) -> Self {
        Self {
            device,
            textures: Default::default(),
            shaders: Default::default(),
            buffers: Default::default(),
            draw: Default::default(),
        }
    }

    /// Forgets what belonged to the last `EngineGL33`, except for its textures, which can still be
    /// deleted, and what OpenGL keeps for the shaders.
    pub fn new_engine(&mut self) {
        self.shaders.new_engine();
        self.draw = Default::default();
    }
}

/// OpenGL, with what is known to be bound. Every bind of a vertex array or a 2D texture goes through
/// this, also those of C++ (`GL33BindCache.hpp`).
pub struct Device {
    pub gl: Box<dyn Gl>,
    pub bindings: Bindings,
    log: Box<Log>,
}

type Log = dyn Fn(Level, &str);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Level {
    Debug,
    Info,
    Warning,
    Error,
}

impl Device {
    pub fn new(gl: Box<dyn Gl>, log: impl Fn(Level, &str) + 'static) -> Self {
        Self { gl, bindings: Bindings::default(), log: Box::new(log) }
    }

    pub fn log(&self, level: Level, text: fmt::Arguments) {
        (self.log)(level, &text.to_string());
    }
}

/// Bytes of a pixel in memory, for the formats that the backend uses.
pub fn pixel_size(format: u32, kind: u32) -> usize {
    match (kind, format) {
        (
            names::UNSIGNED_SHORT_5_6_5
            | names::UNSIGNED_SHORT_1_5_5_5_REV
            | names::UNSIGNED_SHORT_4_4_4_4_REV,
            _,
        ) => 2,
        (names::UNSIGNED_BYTE, names::RED) => 1,
        (names::UNSIGNED_BYTE, names::RG) => 2,
        (names::UNSIGNED_BYTE, names::RGB) => 3,
        _ => 4,
    }
}

/// The functions of OpenGL that the backend uses, named like them. Where a function takes a list but
/// is always called for one thing, the method takes the one. Offsets into buffers are numbers.
///
/// What a call asks for beyond the end of a buffer or an attribute array is an error of the caller
/// that OpenGL need not notice.
#[allow(clippy::too_many_arguments)] // like OpenGL
pub trait Gl {
    fn active_texture(&self, unit: u32);
    fn attach_shader(&self, program: u32, shader: u32);
    fn bind_buffer(&self, target: u32, buffer: u32);
    fn bind_buffer_base(&self, target: u32, index: u32, buffer: u32);
    fn bind_framebuffer(&self, target: u32, framebuffer: u32);
    fn bind_renderbuffer(&self, target: u32, renderbuffer: u32);
    fn bind_sampler(&self, unit: u32, sampler: u32);
    fn bind_texture(&self, target: u32, texture: u32);
    fn bind_vertex_array(&self, array: u32);
    fn blend_func_separate(
        &self,
        source: u32,
        destination: u32,
        source_alpha: u32,
        destination_alpha: u32,
    );
    fn blit_framebuffer(
        &self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        to_x0: i32,
        to_y0: i32,
        to_x1: i32,
        to_y1: i32,
        mask: u32,
        filter: u32,
    );
    fn check_framebuffer_status(&self, target: u32) -> u32;
    fn clear(&self, mask: u32);
    fn clear_color(&self, red: f32, green: f32, blue: f32, alpha: f32);
    fn clear_depth(&self, depth: f64);
    fn clip_control(&self, origin: u32, depth: u32);
    fn color_mask(&self, red: bool, green: bool, blue: bool, alpha: bool);
    fn compile_shader(&self, shader: u32);
    fn copy_tex_sub_image_2d(
        &self,
        target: u32,
        level: i32,
        to_x: i32,
        to_y: i32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    );
    fn create_program(&self) -> u32;
    fn create_shader(&self, kind: u32) -> u32;
    fn cull_face(&self, mode: u32);
    fn delete_program(&self, program: u32);
    fn delete_shader(&self, shader: u32);
    fn depth_func(&self, function: u32);
    fn depth_mask(&self, write: bool);
    fn disable(&self, what: u32);
    fn draw_arrays(&self, mode: u32, first: i32, count: i32);
    fn draw_buffer(&self, buffer: u32);
    fn draw_elements(&self, mode: u32, count: i32, kind: u32, offset: usize);
    fn draw_elements_instanced(
        &self,
        mode: u32,
        count: i32,
        kind: u32,
        offset: usize,
        instances: i32,
    );
    fn enable(&self, what: u32);
    fn enable_vertex_attrib_array(&self, index: u32);
    fn flush(&self);
    fn framebuffer_renderbuffer(&self, target: u32, attachment: u32, kind: u32, renderbuffer: u32);
    fn framebuffer_texture_2d(
        &self,
        target: u32,
        attachment: u32,
        kind: u32,
        texture: u32,
        level: i32,
    );
    fn framebuffer_texture_layer(
        &self,
        target: u32,
        attachment: u32,
        texture: u32,
        level: i32,
        layer: i32,
    );
    fn front_face(&self, mode: u32);
    fn generate_mipmap(&self, target: u32);
    fn get_error(&self) -> u32;
    fn link_program(&self, program: u32);
    fn pixel_store_i(&self, what: u32, value: i32);
    fn polygon_offset(&self, factor: f32, units: f32);
    fn pop_debug_group(&self);
    fn program_parameter_i(&self, program: u32, what: u32, value: i32);
    fn read_buffer(&self, buffer: u32);
    fn renderbuffer_storage(&self, target: u32, format: u32, width: i32, height: i32);
    fn renderbuffer_storage_multisample(
        &self,
        target: u32,
        samples: i32,
        format: u32,
        width: i32,
        height: i32,
    );
    fn sampler_parameter_f(&self, sampler: u32, what: u32, value: f32);
    fn sampler_parameter_i(&self, sampler: u32, what: u32, value: i32);
    fn scissor(&self, x: i32, y: i32, width: i32, height: i32);
    fn stencil_func(&self, function: u32, value: i32, mask: u32);
    fn stencil_op(&self, fail: u32, depth_fail: u32, pass: u32);
    fn tex_parameter_f(&self, target: u32, what: u32, value: f32);
    fn tex_parameter_i(&self, target: u32, what: u32, value: i32);
    fn tex_storage_2d(&self, target: u32, levels: i32, format: u32, width: i32, height: i32);
    fn uniform_1f(&self, location: i32, value: f32);
    fn uniform_1i(&self, location: i32, value: i32);
    fn uniform_block_binding(&self, program: u32, block: u32, binding: u32);
    fn unmap_buffer(&self, target: u32) -> bool;
    fn use_program(&self, program: u32);
    fn vertex_attrib_pointer(
        &self,
        index: u32,
        size: i32,
        kind: u32,
        normalized: bool,
        stride: i32,
        offset: usize,
    );
    fn viewport(&self, x: i32, y: i32, width: i32, height: i32);

    fn gen_buffer(&self) -> u32;
    fn delete_buffer(&self, buffer: u32);
    fn gen_framebuffer(&self) -> u32;
    fn delete_framebuffer(&self, framebuffer: u32);
    fn gen_renderbuffer(&self) -> u32;
    fn delete_renderbuffer(&self, renderbuffer: u32);
    fn gen_texture(&self) -> u32;
    fn delete_texture(&self, texture: u32);
    fn gen_vertex_array(&self) -> u32;
    fn delete_vertex_array(&self, array: u32);
    fn gen_samplers(&self) -> [u32; 8];
    fn delete_samplers(&self, samplers: &[u32; 8]);

    fn buffer_data(&self, target: u32, data: &[u8], usage: u32);
    /// `buffer_data` that only makes room.
    fn buffer_room(&self, target: u32, size: usize, usage: u32);
    fn buffer_sub_data(&self, target: u32, offset: usize, data: &[u8]);
    /// `buffer_room`, then maps the buffer and lets `write` fill it, unless mapping fails, which gives
    /// `false`. What was there must not be read. `unmap_buffer` has to follow.
    fn buffer_filled(
        &self,
        target: u32,
        size: usize,
        usage: u32,
        write: &mut dyn FnMut(&mut [u8]),
    ) -> bool;
    /// Lets `write` fill a part of the buffer, like `buffer_filled`.
    fn map_buffer_range(
        &self,
        target: u32,
        offset: usize,
        size: usize,
        access: u32,
        write: &mut dyn FnMut(&mut [u8]),
    ) -> bool;

    /// Pixels are laid out as `pixel_store_i` has said. Fewer than needed are a panic. There is never
    /// a border.
    fn tex_image_2d(
        &self,
        target: u32,
        level: i32,
        internal: u32,
        size: [i32; 2],
        format: u32,
        kind: u32,
        pixels: Option<&[u8]>,
    );
    /// Without pixels.
    fn tex_image_3d(
        &self,
        target: u32,
        level: i32,
        internal: u32,
        size: [i32; 3],
        format: u32,
        kind: u32,
    );
    fn tex_sub_image_2d(
        &self,
        target: u32,
        level: i32,
        at: [i32; 2],
        size: [i32; 2],
        format: u32,
        kind: u32,
        pixels: &[u8],
    );
    fn compressed_tex_sub_image_2d(
        &self,
        target: u32,
        level: i32,
        at: [i32; 2],
        size: [i32; 2],
        format: u32,
        data: &[u8],
    );
    /// Rows are aligned to 4 bytes.
    fn read_pixels(&self, at: [i32; 2], size: [i32; 2], format: u32, kind: u32, pixels: &mut [u8]);

    fn shader_source(&self, shader: u32, text: &[u8]);
    fn get_shader_iv(&self, shader: u32, what: u32) -> i32;
    /// At most `size` bytes, counting a 0 at the end.
    fn get_shader_info_log(&self, shader: u32, size: usize) -> String;
    fn get_program_iv(&self, program: u32, what: u32) -> i32;
    fn get_program_info_log(&self, program: u32, size: usize) -> String;
    /// The format and at most `size` bytes.
    fn get_program_binary(&self, program: u32, size: usize) -> (u32, Vec<u8>);
    fn program_binary(&self, program: u32, format: u32, data: &[u8]);
    fn get_uniform_block_index(&self, program: u32, name: &CStr) -> u32;
    fn get_uniform_location(&self, program: u32, name: &CStr) -> i32;
    /// One matrix, not transposed.
    fn uniform_matrix_4fv(&self, location: i32, matrix: &[f32; 16]);

    /// Up to four numbers, 0 where OpenGL has written none.
    fn get_integers(&self, what: u32) -> [i32; 4];
    fn get_integer(&self, what: u32) -> i32 {
        self.get_integers(what)[0]
    }
    /// `otherwise` if OpenGL writes nothing.
    fn get_float(&self, what: u32, otherwise: f32) -> f32;
    /// Whether an extension of the driver has this name.
    fn is_extension(&self, index: u32, name: &[u8]) -> bool;

    /// Does nothing if the driver has no debug groups; so does `pop_debug_group`.
    fn push_debug_group(&self, source: u32, id: u32, text: &str);
    fn has_clip_control(&self) -> bool;

    // Buffers, render targets and shadow maps.

    fn buffer_floats(&self, target: u32, data: &[f32], usage: u32);
    /// Maps the whole buffer, which has `size` bytes, like `buffer_filled`.
    fn map_buffer(&self, target: u32, size: usize, write: &mut dyn FnMut(&mut [u8])) -> bool;
    /// `read_pixels` of depths, from the corner at 0, 0.
    fn read_depth(&self, size: [i32; 2], depths: &mut [f32]);
    /// `get_tex_image` of level 0 with depths. The texture must not be larger than `size`.
    fn get_depths(&self, target: u32, size: [i32; 3], depths: &mut [f32]);

    // Drawing. Offsets are in bytes.

    fn buffer_sub_vertices(&self, target: u32, offset: usize, vertices: &[ScreenVertex]);
    /// To the start of the buffer.
    fn buffer_sub_matrices(&self, target: u32, matrices: &[GfxMatrix]);
    fn buffer_sub_indices(&self, target: u32, offset: usize, indices: &[u16]);
}
