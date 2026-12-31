//! An OpenGL that draws nothing, for unit tests. It writes down every call. Its twin for the whole
//! backend is `Difftest/oracle/gl33/FakeGL.cpp`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::rc::Rc;

use super::{Device, Gl, Level};
use crate::matrix::GfxMatrix;
use crate::mesh::ScreenVertex;

/// What a test keeps of its [`Device`].
#[derive(Default)]
pub struct Calls {
    calls: RefCell<Vec<String>>,
    /// Messages for the user.
    pub log: RefCell<Vec<String>>,
    last_id: Cell<u32>,
    texture: Cell<u32>,
    /// Answers for `get_integers`, `get_shader_iv` and `get_program_iv`. Others are 1.
    pub integers: RefCell<BTreeMap<u32, [i32; 4]>>,
    /// Whether mapping a buffer fails.
    pub map_fails: Cell<bool>,
    pub errors: RefCell<Vec<u32>>,
}

impl Calls {
    /// The calls since the last time.
    pub fn take(&self) -> Vec<String> {
        self.calls.take()
    }

    fn add(&self, call: String) {
        self.calls.borrow_mut().push(call);
    }

    fn id(&self, call: &str) -> u32 {
        self.add(call.into());
        self.last_id.set(self.last_id.get() + 1);
        self.last_id.get()
    }

    fn integer(&self, what: u32) -> [i32; 4] {
        self.integers.borrow().get(&what).copied().unwrap_or([1; 4])
    }
}

pub fn device() -> (Device, Rc<Calls>) {
    let calls = Rc::new(Calls::default());
    let to = calls.clone();
    let log =
        move |level: Level, text: &str| to.log.borrow_mut().push(format!("{level:?}: {text}"));
    (Device::new(Box::new(Fake(calls.clone())), log), calls)
}

struct Fake(Rc<Calls>);

impl Gl for Fake {
    fn active_texture(&self, unit: u32) {
        self.0.add(format!("active_texture {unit}"));
    }
    fn attach_shader(&self, program: u32, shader: u32) {
        self.0.add(format!("attach_shader {program} {shader}"));
    }
    fn bind_buffer(&self, target: u32, buffer: u32) {
        self.0.add(format!("bind_buffer {target} {buffer}"));
    }
    fn bind_buffer_base(&self, target: u32, index: u32, buffer: u32) {
        self.0.add(format!("bind_buffer_base {target} {index} {buffer}"));
    }
    fn bind_framebuffer(&self, target: u32, framebuffer: u32) {
        self.0.add(format!("bind_framebuffer {target} {framebuffer}"));
    }
    fn bind_renderbuffer(&self, target: u32, renderbuffer: u32) {
        self.0.add(format!("bind_renderbuffer {target} {renderbuffer}"));
    }
    fn bind_sampler(&self, unit: u32, sampler: u32) {
        self.0.add(format!("bind_sampler {unit} {sampler}"));
    }
    fn bind_vertex_array(&self, array: u32) {
        self.0.add(format!("bind_vertex_array {array}"));
    }
    fn blend_func_separate(
        &self,
        source: u32,
        destination: u32,
        source_alpha: u32,
        destination_alpha: u32,
    ) {
        self.0.add(format!(
            "blend_func_separate {source} {destination} {source_alpha} {destination_alpha}"
        ));
    }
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
    ) {
        self.0.add(format!(
            "blit_framebuffer {x0} {y0} {x1} {y1} {to_x0} {to_y0} {to_x1} {to_y1} {mask} {filter}"
        ));
    }
    fn clear(&self, mask: u32) {
        self.0.add(format!("clear {mask}"));
    }
    fn clear_color(&self, red: f32, green: f32, blue: f32, alpha: f32) {
        self.0.add(format!("clear_color {red} {green} {blue} {alpha}"));
    }
    fn clear_depth(&self, depth: f64) {
        self.0.add(format!("clear_depth {depth}"));
    }
    fn clip_control(&self, origin: u32, depth: u32) {
        self.0.add(format!("clip_control {origin} {depth}"));
    }
    fn color_mask(&self, red: bool, green: bool, blue: bool, alpha: bool) {
        self.0.add(format!("color_mask {red} {green} {blue} {alpha}"));
    }
    fn compile_shader(&self, shader: u32) {
        self.0.add(format!("compile_shader {shader}"));
    }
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
    ) {
        self.0.add(format!(
            "copy_tex_sub_image_2d {target} {level} {to_x} {to_y} {x} {y} {width} {height}"
        ));
    }
    fn cull_face(&self, mode: u32) {
        self.0.add(format!("cull_face {mode}"));
    }
    fn delete_program(&self, program: u32) {
        self.0.add(format!("delete_program {program}"));
    }
    fn delete_shader(&self, shader: u32) {
        self.0.add(format!("delete_shader {shader}"));
    }
    fn depth_func(&self, function: u32) {
        self.0.add(format!("depth_func {function}"));
    }
    fn depth_mask(&self, write: bool) {
        self.0.add(format!("depth_mask {write}"));
    }
    fn disable(&self, what: u32) {
        self.0.add(format!("disable {what}"));
    }
    fn draw_arrays(&self, mode: u32, first: i32, count: i32) {
        self.0.add(format!("draw_arrays {mode} {first} {count}"));
    }
    fn draw_buffer(&self, buffer: u32) {
        self.0.add(format!("draw_buffer {buffer}"));
    }
    fn draw_elements(&self, mode: u32, count: i32, kind: u32, offset: usize) {
        self.0.add(format!("draw_elements {mode} {count} {kind} {offset}"));
    }
    fn draw_elements_instanced(
        &self,
        mode: u32,
        count: i32,
        kind: u32,
        offset: usize,
        instances: i32,
    ) {
        self.0.add(format!("draw_elements_instanced {mode} {count} {kind} {offset} {instances}"));
    }
    fn enable(&self, what: u32) {
        self.0.add(format!("enable {what}"));
    }
    fn enable_vertex_attrib_array(&self, index: u32) {
        self.0.add(format!("enable_vertex_attrib_array {index}"));
    }
    fn flush(&self) {
        self.0.add("flush".into());
    }
    fn framebuffer_renderbuffer(&self, target: u32, attachment: u32, kind: u32, renderbuffer: u32) {
        self.0.add(format!("framebuffer_renderbuffer {target} {attachment} {kind} {renderbuffer}"));
    }
    fn framebuffer_texture_2d(
        &self,
        target: u32,
        attachment: u32,
        kind: u32,
        texture: u32,
        level: i32,
    ) {
        self.0
            .add(format!("framebuffer_texture_2d {target} {attachment} {kind} {texture} {level}"));
    }
    fn framebuffer_texture_layer(
        &self,
        target: u32,
        attachment: u32,
        texture: u32,
        level: i32,
        layer: i32,
    ) {
        self.0.add(format!(
            "framebuffer_texture_layer {target} {attachment} {texture} {level} {layer}"
        ));
    }
    fn front_face(&self, mode: u32) {
        self.0.add(format!("front_face {mode}"));
    }
    fn generate_mipmap(&self, target: u32) {
        self.0.add(format!("generate_mipmap {target}"));
    }
    fn link_program(&self, program: u32) {
        self.0.add(format!("link_program {program}"));
    }
    fn pixel_store_i(&self, what: u32, value: i32) {
        self.0.add(format!("pixel_store_i {what} {value}"));
    }
    fn polygon_offset(&self, factor: f32, units: f32) {
        self.0.add(format!("polygon_offset {factor} {units}"));
    }
    fn pop_debug_group(&self) {
        self.0.add("pop_debug_group".into());
    }
    fn program_parameter_i(&self, program: u32, what: u32, value: i32) {
        self.0.add(format!("program_parameter_i {program} {what} {value}"));
    }
    fn read_buffer(&self, buffer: u32) {
        self.0.add(format!("read_buffer {buffer}"));
    }
    fn renderbuffer_storage(&self, target: u32, format: u32, width: i32, height: i32) {
        self.0.add(format!("renderbuffer_storage {target} {format} {width} {height}"));
    }
    fn renderbuffer_storage_multisample(
        &self,
        target: u32,
        samples: i32,
        format: u32,
        width: i32,
        height: i32,
    ) {
        self.0.add(format!(
            "renderbuffer_storage_multisample {target} {samples} {format} {width} {height}"
        ));
    }
    fn sampler_parameter_f(&self, sampler: u32, what: u32, value: f32) {
        self.0.add(format!("sampler_parameter_f {sampler} {what} {value}"));
    }
    fn sampler_parameter_i(&self, sampler: u32, what: u32, value: i32) {
        self.0.add(format!("sampler_parameter_i {sampler} {what} {value}"));
    }
    fn scissor(&self, x: i32, y: i32, width: i32, height: i32) {
        self.0.add(format!("scissor {x} {y} {width} {height}"));
    }
    fn stencil_func(&self, function: u32, value: i32, mask: u32) {
        self.0.add(format!("stencil_func {function} {value} {mask}"));
    }
    fn stencil_op(&self, fail: u32, depth_fail: u32, pass: u32) {
        self.0.add(format!("stencil_op {fail} {depth_fail} {pass}"));
    }
    fn tex_parameter_f(&self, target: u32, what: u32, value: f32) {
        self.0.add(format!("tex_parameter_f {target} {what} {value}"));
    }
    fn tex_parameter_i(&self, target: u32, what: u32, value: i32) {
        self.0.add(format!("tex_parameter_i {target} {what} {value}"));
    }
    fn tex_storage_2d(&self, target: u32, levels: i32, format: u32, width: i32, height: i32) {
        self.0.add(format!("tex_storage_2d {target} {levels} {format} {width} {height}"));
    }
    fn uniform_1f(&self, location: i32, value: f32) {
        self.0.add(format!("uniform_1f {location} {value}"));
    }
    fn uniform_1i(&self, location: i32, value: i32) {
        self.0.add(format!("uniform_1i {location} {value}"));
    }
    fn uniform_block_binding(&self, program: u32, block: u32, binding: u32) {
        self.0.add(format!("uniform_block_binding {program} {block} {binding}"));
    }
    fn use_program(&self, program: u32) {
        self.0.add(format!("use_program {program}"));
    }
    fn vertex_attrib_pointer(
        &self,
        index: u32,
        size: i32,
        kind: u32,
        normalized: bool,
        stride: i32,
        offset: usize,
    ) {
        self.0.add(format!(
            "vertex_attrib_pointer {index} {size} {kind} {normalized} {stride} {offset}"
        ));
    }
    fn viewport(&self, x: i32, y: i32, width: i32, height: i32) {
        self.0.add(format!("viewport {x} {y} {width} {height}"));
    }
    fn bind_texture(&self, target: u32, texture: u32) {
        self.0.add(format!("bind_texture {target} {texture}"));
        self.0.texture.set(texture);
    }
    fn get_error(&self) -> u32 {
        self.0.errors.borrow_mut().pop().unwrap_or(super::names::NO_ERROR)
    }
    fn create_program(&self) -> u32 {
        self.0.id("create_program")
    }
    fn create_shader(&self, kind: u32) -> u32 {
        self.0.id(&format!("create_shader {kind}"))
    }
    fn check_framebuffer_status(&self, target: u32) -> u32 {
        self.0.add(format!("check_framebuffer_status {target}"));
        let what = super::names::FRAMEBUFFER_COMPLETE;
        self.0.integers.borrow().get(&what).map_or(what, |answer| answer[0] as u32)
    }
    fn unmap_buffer(&self, target: u32) -> bool {
        self.0.add(format!("unmap_buffer {target}"));
        true
    }

    fn gen_buffer(&self) -> u32 {
        self.0.id("gen_buffer")
    }
    fn delete_buffer(&self, id: u32) {
        self.0.add(format!("delete_buffer {id}"));
    }
    fn gen_framebuffer(&self) -> u32 {
        self.0.id("gen_framebuffer")
    }
    fn delete_framebuffer(&self, id: u32) {
        self.0.add(format!("delete_framebuffer {id}"));
    }
    fn gen_renderbuffer(&self) -> u32 {
        self.0.id("gen_renderbuffer")
    }
    fn delete_renderbuffer(&self, id: u32) {
        self.0.add(format!("delete_renderbuffer {id}"));
    }
    fn gen_texture(&self) -> u32 {
        self.0.id("gen_texture")
    }
    fn delete_texture(&self, id: u32) {
        self.0.add(format!("delete_texture {id}"));
    }
    fn gen_vertex_array(&self) -> u32 {
        self.0.id("gen_vertex_array")
    }
    fn delete_vertex_array(&self, id: u32) {
        self.0.add(format!("delete_vertex_array {id}"));
    }
    fn gen_samplers(&self) -> [u32; 8] {
        self.0.add("gen_samplers".into());
        [1, 2, 3, 4, 5, 6, 7, 8]
    }
    fn delete_samplers(&self, samplers: &[u32; 8]) {
        self.0.add(format!("delete_samplers {samplers:?}"));
    }

    fn buffer_data(&self, target: u32, data: &[u8], usage: u32) {
        self.0.add(format!("buffer_data {target} {data:?} {usage}"));
    }
    fn buffer_room(&self, target: u32, size: usize, usage: u32) {
        self.0.add(format!("buffer_room {target} {size} {usage}"));
    }
    fn buffer_sub_data(&self, target: u32, offset: usize, data: &[u8]) {
        self.0.add(format!("buffer_sub_data {target} {offset} {data:?}"));
    }
    fn buffer_filled(
        &self,
        target: u32,
        size: usize,
        usage: u32,
        write: &mut dyn FnMut(&mut [u8]),
    ) -> bool {
        self.buffer_room(target, size, usage);
        self.map_buffer_range(target, 0, size, super::names::WRITE_ONLY, write)
    }
    fn map_buffer_range(
        &self,
        target: u32,
        offset: usize,
        size: usize,
        access: u32,
        write: &mut dyn FnMut(&mut [u8]),
    ) -> bool {
        if self.0.map_fails.get() {
            return false;
        }
        let mut memory = vec![0xcd; size];
        write(&mut memory);
        self.0.add(format!("map_buffer {target} {offset} {access} {memory:?}"));
        true
    }

    fn tex_image_2d(
        &self,
        target: u32,
        level: i32,
        internal: u32,
        size: [i32; 2],
        format: u32,
        kind: u32,
        pixels: Option<&[u8]>,
    ) {
        self.0.add(format!(
            "tex_image_2d {target} {level} {internal} {size:?} {format} {kind} {pixels:?}"
        ));
    }
    fn tex_image_3d(
        &self,
        target: u32,
        level: i32,
        internal: u32,
        size: [i32; 3],
        format: u32,
        kind: u32,
    ) {
        self.0.add(format!("tex_image_3d {target} {level} {internal} {size:?} {format} {kind}"));
    }
    fn tex_sub_image_2d(
        &self,
        target: u32,
        level: i32,
        at: [i32; 2],
        size: [i32; 2],
        format: u32,
        kind: u32,
        pixels: &[u8],
    ) {
        self.0.add(format!(
            "tex_sub_image_2d {target} {level} {at:?} {size:?} {format} {kind} {pixels:?}"
        ));
    }
    fn compressed_tex_sub_image_2d(
        &self,
        target: u32,
        level: i32,
        at: [i32; 2],
        size: [i32; 2],
        format: u32,
        data: &[u8],
    ) {
        self.0.add(format!(
            "compressed_tex_sub_image_2d {target} {level} {at:?} {size:?} {format} {data:?}"
        ));
    }
    fn read_pixels(&self, at: [i32; 2], size: [i32; 2], format: u32, kind: u32, pixels: &mut [u8]) {
        self.0.add(format!("read_pixels {at:?} {size:?} {format} {kind}"));
        for (i, byte) in pixels.iter_mut().enumerate() {
            *byte = i as u8;
        }
    }

    fn shader_source(&self, shader: u32, text: &[u8]) {
        self.0.add(format!("shader_source {shader} {} bytes", text.len()));
    }
    fn get_shader_iv(&self, shader: u32, what: u32) -> i32 {
        self.0.add(format!("get_shader_iv {shader} {what}"));
        self.0.integer(what)[0]
    }
    fn get_shader_info_log(&self, _: u32, _: usize) -> String {
        "shader log".into()
    }
    fn get_program_iv(&self, program: u32, what: u32) -> i32 {
        self.0.add(format!("get_program_iv {program} {what}"));
        self.0.integer(what)[0]
    }
    fn get_program_info_log(&self, _: u32, _: usize) -> String {
        "program log".into()
    }
    fn get_program_binary(&self, program: u32, size: usize) -> (u32, Vec<u8>) {
        self.0.add(format!("get_program_binary {program} {size}"));
        (7, vec![program as u8; size])
    }
    fn program_binary(&self, program: u32, format: u32, data: &[u8]) {
        self.0.add(format!("program_binary {program} {format} {data:?}"));
    }
    fn get_uniform_block_index(&self, program: u32, name: &CStr) -> u32 {
        self.0.add(format!("get_uniform_block_index {program} {name:?}"));
        0
    }
    fn get_uniform_location(&self, program: u32, name: &CStr) -> i32 {
        self.0.add(format!("get_uniform_location {program} {name:?}"));
        0
    }
    fn uniform_matrix_4fv(&self, location: i32, matrix: &[f32; 16]) {
        self.0.add(format!("uniform_matrix_4fv {location} {matrix:?}"));
    }

    fn get_integers(&self, what: u32) -> [i32; 4] {
        self.0.add(format!("get_integers {what}"));
        match what {
            super::names::TEXTURE_BINDING_2D => [self.0.texture.get() as i32, 0, 0, 0],
            _ => self.0.integer(what),
        }
    }
    fn get_float(&self, what: u32, _: f32) -> f32 {
        self.0.add(format!("get_float {what}"));
        16.0
    }
    fn is_extension(&self, _: u32, name: &[u8]) -> bool {
        name == b"GL_fake"
    }
    fn push_debug_group(&self, source: u32, id: u32, text: &str) {
        self.0.add(format!("push_debug_group {source} {id} {text}"));
    }
    fn has_clip_control(&self) -> bool {
        true
    }

    // Buffers, render targets and shadow maps.

    fn buffer_floats(&self, target: u32, data: &[f32], usage: u32) {
        self.0.add(format!("buffer_floats {target} {data:?} {usage}"));
    }
    fn map_buffer(&self, target: u32, size: usize, write: &mut dyn FnMut(&mut [u8])) -> bool {
        self.map_buffer_range(target, 0, size, super::names::WRITE_ONLY, write)
    }
    fn read_depth(&self, size: [i32; 2], depths: &mut [f32]) {
        self.0.add(format!("read_depth {size:?}"));
        depths.fill(0.5);
    }
    fn get_depths(&self, target: u32, size: [i32; 3], depths: &mut [f32]) {
        self.0.add(format!("get_depths {target} {size:?}"));
        for (i, depth) in depths.iter_mut().enumerate() {
            *depth = i as f32 / 8.0;
        }
    }

    // Drawing.

    fn buffer_sub_vertices(&self, target: u32, offset: usize, vertices: &[ScreenVertex]) {
        let vertices: Vec<_> = vertices
            .iter()
            .map(|v| (v.position.x, v.position.y, v.position.z, format!("{:x}", v.color.0)))
            .collect();
        self.0.add(format!("buffer_sub_vertices {target} {offset} {vertices:?}"));
    }
    fn buffer_sub_matrices(&self, target: u32, matrices: &[GfxMatrix]) {
        self.0.add(format!("buffer_sub_matrices {target} {matrices:?}"));
    }
    fn buffer_sub_indices(&self, target: u32, offset: usize, indices: &[u16]) {
        self.0.add(format!("buffer_sub_indices {target} {offset} {indices:?}"));
    }
}
