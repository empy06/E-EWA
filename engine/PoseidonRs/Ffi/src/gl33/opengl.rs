//! OpenGL through the functions that glad has loaded.

use std::cell::Cell;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr::null;
use std::slice::from_raw_parts_mut;

use poseidon_render::gl::{names, pixel_size, Gl};
use poseidon_render::matrix::GfxMatrix;
use poseidon_render::mesh::ScreenVertex;

/// Where glad keeps the pointer to a function. It is null while OpenGL is not loaded or if the driver
/// does not have the function, and changes when OpenGL is loaded again.
type Slot<F> = *const Option<F>;

/// `prs_gl`. C++ promises that the slots stay and that what is in them can be called as OpenGL says.
#[repr(C)]
pub struct Table {
    active_texture: Slot<unsafe extern "system" fn(unit: u32)>,
    attach_shader: Slot<unsafe extern "system" fn(program: u32, shader: u32)>,
    bind_buffer: Slot<unsafe extern "system" fn(target: u32, buffer: u32)>,
    bind_buffer_base: Slot<unsafe extern "system" fn(target: u32, index: u32, buffer: u32)>,
    bind_framebuffer: Slot<unsafe extern "system" fn(target: u32, framebuffer: u32)>,
    bind_renderbuffer: Slot<unsafe extern "system" fn(target: u32, renderbuffer: u32)>,
    bind_sampler: Slot<unsafe extern "system" fn(unit: u32, sampler: u32)>,
    bind_texture: Slot<unsafe extern "system" fn(target: u32, texture: u32)>,
    bind_vertex_array: Slot<unsafe extern "system" fn(array: u32)>,
    blend_func_separate: Slot<
        unsafe extern "system" fn(
            source: u32,
            destination: u32,
            source_alpha: u32,
            destination_alpha: u32,
        ),
    >,
    blit_framebuffer: Slot<
        unsafe extern "system" fn(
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
        ),
    >,
    buffer_data:
        Slot<unsafe extern "system" fn(target: u32, size: isize, data: *const c_void, usage: u32)>,
    buffer_sub_data: Slot<
        unsafe extern "system" fn(target: u32, offset: isize, size: isize, data: *const c_void),
    >,
    check_framebuffer_status: Slot<unsafe extern "system" fn(target: u32) -> u32>,
    clear: Slot<unsafe extern "system" fn(mask: u32)>,
    clear_color: Slot<unsafe extern "system" fn(red: f32, green: f32, blue: f32, alpha: f32)>,
    clear_depth: Slot<unsafe extern "system" fn(depth: f64)>,
    clip_control: Slot<unsafe extern "system" fn(origin: u32, depth: u32)>,
    color_mask: Slot<unsafe extern "system" fn(red: u8, green: u8, blue: u8, alpha: u8)>,
    compile_shader: Slot<unsafe extern "system" fn(shader: u32)>,
    compressed_tex_sub_image_2d: Slot<
        unsafe extern "system" fn(
            target: u32,
            level: i32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            format: u32,
            size: i32,
            data: *const c_void,
        ),
    >,
    copy_tex_sub_image_2d: Slot<
        unsafe extern "system" fn(
            target: u32,
            level: i32,
            to_x: i32,
            to_y: i32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
        ),
    >,
    create_program: Slot<unsafe extern "system" fn() -> u32>,
    create_shader: Slot<unsafe extern "system" fn(kind: u32) -> u32>,
    cull_face: Slot<unsafe extern "system" fn(mode: u32)>,
    delete_buffers: Slot<unsafe extern "system" fn(count: i32, ids: *const u32)>,
    delete_framebuffers: Slot<unsafe extern "system" fn(count: i32, ids: *const u32)>,
    delete_program: Slot<unsafe extern "system" fn(program: u32)>,
    delete_renderbuffers: Slot<unsafe extern "system" fn(count: i32, ids: *const u32)>,
    delete_samplers: Slot<unsafe extern "system" fn(count: i32, ids: *const u32)>,
    delete_shader: Slot<unsafe extern "system" fn(shader: u32)>,
    delete_textures: Slot<unsafe extern "system" fn(count: i32, ids: *const u32)>,
    delete_vertex_arrays: Slot<unsafe extern "system" fn(count: i32, ids: *const u32)>,
    depth_func: Slot<unsafe extern "system" fn(function: u32)>,
    depth_mask: Slot<unsafe extern "system" fn(write: u8)>,
    disable: Slot<unsafe extern "system" fn(what: u32)>,
    draw_arrays: Slot<unsafe extern "system" fn(mode: u32, first: i32, count: i32)>,
    draw_buffer: Slot<unsafe extern "system" fn(buffer: u32)>,
    draw_elements:
        Slot<unsafe extern "system" fn(mode: u32, count: i32, kind: u32, offset: *const c_void)>,
    draw_elements_instanced: Slot<
        unsafe extern "system" fn(
            mode: u32,
            count: i32,
            kind: u32,
            offset: *const c_void,
            instances: i32,
        ),
    >,
    enable: Slot<unsafe extern "system" fn(what: u32)>,
    enable_vertex_attrib_array: Slot<unsafe extern "system" fn(index: u32)>,
    flush: Slot<unsafe extern "system" fn()>,
    framebuffer_renderbuffer:
        Slot<unsafe extern "system" fn(target: u32, attachment: u32, kind: u32, renderbuffer: u32)>,
    framebuffer_texture_2d: Slot<
        unsafe extern "system" fn(
            target: u32,
            attachment: u32,
            kind: u32,
            texture: u32,
            level: i32,
        ),
    >,
    framebuffer_texture_layer: Slot<
        unsafe extern "system" fn(
            target: u32,
            attachment: u32,
            texture: u32,
            level: i32,
            layer: i32,
        ),
    >,
    front_face: Slot<unsafe extern "system" fn(mode: u32)>,
    gen_buffers: Slot<unsafe extern "system" fn(count: i32, ids: *mut u32)>,
    gen_framebuffers: Slot<unsafe extern "system" fn(count: i32, ids: *mut u32)>,
    gen_renderbuffers: Slot<unsafe extern "system" fn(count: i32, ids: *mut u32)>,
    gen_samplers: Slot<unsafe extern "system" fn(count: i32, ids: *mut u32)>,
    gen_textures: Slot<unsafe extern "system" fn(count: i32, ids: *mut u32)>,
    gen_vertex_arrays: Slot<unsafe extern "system" fn(count: i32, ids: *mut u32)>,
    generate_mipmap: Slot<unsafe extern "system" fn(target: u32)>,
    get_error: Slot<unsafe extern "system" fn() -> u32>,
    get_float_v: Slot<unsafe extern "system" fn(what: u32, value: *mut f32)>,
    get_integer_v: Slot<unsafe extern "system" fn(what: u32, values: *mut i32)>,
    get_program_binary: Slot<
        unsafe extern "system" fn(
            program: u32,
            size: i32,
            written: *mut i32,
            format: *mut u32,
            data: *mut c_void,
        ),
    >,
    get_program_info_log: Slot<
        unsafe extern "system" fn(program: u32, size: i32, written: *mut i32, text: *mut c_char),
    >,
    get_program_iv: Slot<unsafe extern "system" fn(program: u32, what: u32, value: *mut i32)>,
    get_shader_info_log: Slot<
        unsafe extern "system" fn(shader: u32, size: i32, written: *mut i32, text: *mut c_char),
    >,
    get_shader_iv: Slot<unsafe extern "system" fn(shader: u32, what: u32, value: *mut i32)>,
    get_string_i: Slot<unsafe extern "system" fn(what: u32, index: u32) -> *const u8>,
    get_tex_image: Slot<
        unsafe extern "system" fn(
            target: u32,
            level: i32,
            format: u32,
            kind: u32,
            pixels: *mut c_void,
        ),
    >,
    get_uniform_block_index:
        Slot<unsafe extern "system" fn(program: u32, name: *const c_char) -> u32>,
    get_uniform_location: Slot<unsafe extern "system" fn(program: u32, name: *const c_char) -> i32>,
    link_program: Slot<unsafe extern "system" fn(program: u32)>,
    map_buffer: Slot<unsafe extern "system" fn(target: u32, access: u32) -> *mut c_void>,
    map_buffer_range: Slot<
        unsafe extern "system" fn(
            target: u32,
            offset: isize,
            size: isize,
            access: u32,
        ) -> *mut c_void,
    >,
    pixel_store_i: Slot<unsafe extern "system" fn(what: u32, value: i32)>,
    polygon_offset: Slot<unsafe extern "system" fn(factor: f32, units: f32)>,
    pop_debug_group: Slot<unsafe extern "system" fn()>,
    program_binary:
        Slot<unsafe extern "system" fn(program: u32, format: u32, data: *const c_void, size: i32)>,
    program_parameter_i: Slot<unsafe extern "system" fn(program: u32, what: u32, value: i32)>,
    push_debug_group:
        Slot<unsafe extern "system" fn(source: u32, id: u32, size: i32, text: *const c_char)>,
    read_buffer: Slot<unsafe extern "system" fn(buffer: u32)>,
    read_pixels: Slot<
        unsafe extern "system" fn(
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            format: u32,
            kind: u32,
            pixels: *mut c_void,
        ),
    >,
    renderbuffer_storage:
        Slot<unsafe extern "system" fn(target: u32, format: u32, width: i32, height: i32)>,
    renderbuffer_storage_multisample: Slot<
        unsafe extern "system" fn(target: u32, samples: i32, format: u32, width: i32, height: i32),
    >,
    sampler_parameter_f: Slot<unsafe extern "system" fn(sampler: u32, what: u32, value: f32)>,
    sampler_parameter_i: Slot<unsafe extern "system" fn(sampler: u32, what: u32, value: i32)>,
    scissor: Slot<unsafe extern "system" fn(x: i32, y: i32, width: i32, height: i32)>,
    shader_source: Slot<
        unsafe extern "system" fn(
            shader: u32,
            count: i32,
            texts: *const *const c_char,
            sizes: *const i32,
        ),
    >,
    stencil_func: Slot<unsafe extern "system" fn(function: u32, value: i32, mask: u32)>,
    stencil_op: Slot<unsafe extern "system" fn(fail: u32, depth_fail: u32, pass: u32)>,
    tex_image_2d: Slot<
        unsafe extern "system" fn(
            target: u32,
            level: i32,
            internal: i32,
            width: i32,
            height: i32,
            border: i32,
            format: u32,
            kind: u32,
            pixels: *const c_void,
        ),
    >,
    tex_image_3d: Slot<
        unsafe extern "system" fn(
            target: u32,
            level: i32,
            internal: i32,
            width: i32,
            height: i32,
            depth: i32,
            border: i32,
            format: u32,
            kind: u32,
            pixels: *const c_void,
        ),
    >,
    tex_parameter_f: Slot<unsafe extern "system" fn(target: u32, what: u32, value: f32)>,
    tex_parameter_i: Slot<unsafe extern "system" fn(target: u32, what: u32, value: i32)>,
    tex_storage_2d: Slot<
        unsafe extern "system" fn(target: u32, levels: i32, format: u32, width: i32, height: i32),
    >,
    tex_sub_image_2d: Slot<
        unsafe extern "system" fn(
            target: u32,
            level: i32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            format: u32,
            kind: u32,
            pixels: *const c_void,
        ),
    >,
    uniform_1f: Slot<unsafe extern "system" fn(location: i32, value: f32)>,
    uniform_1i: Slot<unsafe extern "system" fn(location: i32, value: i32)>,
    uniform_block_binding: Slot<unsafe extern "system" fn(program: u32, block: u32, binding: u32)>,
    uniform_matrix_4fv: Slot<
        unsafe extern "system" fn(location: i32, count: i32, transpose: u8, values: *const f32),
    >,
    unmap_buffer: Slot<unsafe extern "system" fn(target: u32) -> u8>,
    use_program: Slot<unsafe extern "system" fn(program: u32)>,
    vertex_attrib_pointer: Slot<
        unsafe extern "system" fn(
            index: u32,
            size: i32,
            kind: u32,
            normalized: u8,
            stride: i32,
            offset: *const c_void,
        ),
    >,
    viewport: Slot<unsafe extern "system" fn(x: i32, y: i32, width: i32, height: i32)>,
    /// What glad has found. Not 0 if the driver says that it has the extension, and then it has the
    /// function too.
    has_clip_control: *const c_int,
}

pub struct OpenGl {
    table: &'static Table,
    /// How `tex_image_2d` and `tex_sub_image_2d` read pixels.
    alignment: Cell<i32>,
    row_length: Cell<i32>,
}

/// Calls a function of the table. The arguments are numbers, or pointers to arguments here.
macro_rules! call {
    ($self:ident.$name:ident($($argument:expr),*)) => {{
        // SAFETY: the table is promised to be good, and OpenGL checks names and numbers itself.
        // What a pointer leads to lives during the call and has the size given with it.
        unsafe { (*$self.table.$name).expect(concat!("OpenGL has no ", stringify!($name)))($($argument),*) }
    }};
}

/// Whether the driver has a function.
macro_rules! has {
    ($self:ident.$name:ident) => {
        // SAFETY: the slots of the table stay.
        unsafe { *$self.table.$name }.is_some()
    };
}

/// What OpenGL writes into a text of at most `size` bytes.
fn text(size: usize, read: impl FnOnce(i32, &mut i32, *mut c_char)) -> String {
    let mut bytes = vec![0u8; size];
    let mut written = 0;
    read(size as i32, &mut written, bytes.as_mut_ptr().cast());
    bytes.truncate(written.max(0) as usize);
    String::from_utf8_lossy(&bytes).into_owned()
}

impl OpenGl {
    pub(super) fn new(table: &'static Table) -> Self {
        Self { table, alignment: Cell::new(4), row_length: Cell::new(0) }
    }

    /// Panics if OpenGL would read more than there is.
    fn check_pixels(&self, [width, height]: [i32; 2], format: u32, kind: u32, given: usize) {
        let (width, height) = (width.max(0) as usize, height.max(0) as usize);
        if width == 0 || height == 0 {
            return;
        }
        let pixel = pixel_size(format, kind);
        let length = match self.row_length.get() {
            0 => width,
            length => length as usize,
        };
        let pitch = (length * pixel).next_multiple_of(self.alignment.get() as usize);
        let needed = pitch * (height - 1) + width * pixel;
        assert!(needed <= given, "{width} x {height} pixels need {needed} bytes, not {given}");
    }

    fn fill(memory: *mut c_void, size: usize, write: &mut dyn FnMut(&mut [u8])) -> bool {
        if memory.is_null() {
            return false;
        }
        // SAFETY: OpenGL has mapped `size` bytes for writing, for nobody else, until they are unmapped.
        write(unsafe { from_raw_parts_mut(memory.cast(), size) });
        true
    }
}

impl Gl for OpenGl {
    fn active_texture(&self, unit: u32) {
        call!(self.active_texture(unit));
    }
    fn attach_shader(&self, program: u32, shader: u32) {
        call!(self.attach_shader(program, shader));
    }
    fn bind_buffer(&self, target: u32, buffer: u32) {
        call!(self.bind_buffer(target, buffer));
    }
    fn bind_buffer_base(&self, target: u32, index: u32, buffer: u32) {
        call!(self.bind_buffer_base(target, index, buffer));
    }
    fn bind_framebuffer(&self, target: u32, framebuffer: u32) {
        call!(self.bind_framebuffer(target, framebuffer));
    }
    fn bind_renderbuffer(&self, target: u32, renderbuffer: u32) {
        call!(self.bind_renderbuffer(target, renderbuffer));
    }
    fn bind_sampler(&self, unit: u32, sampler: u32) {
        call!(self.bind_sampler(unit, sampler));
    }
    fn bind_texture(&self, target: u32, texture: u32) {
        call!(self.bind_texture(target, texture));
    }
    fn bind_vertex_array(&self, array: u32) {
        call!(self.bind_vertex_array(array));
    }
    fn blend_func_separate(
        &self,
        source: u32,
        destination: u32,
        source_alpha: u32,
        destination_alpha: u32,
    ) {
        call!(self.blend_func_separate(source, destination, source_alpha, destination_alpha));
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
        call!(self.blit_framebuffer(x0, y0, x1, y1, to_x0, to_y0, to_x1, to_y1, mask, filter));
    }
    fn check_framebuffer_status(&self, target: u32) -> u32 {
        call!(self.check_framebuffer_status(target))
    }
    fn clear(&self, mask: u32) {
        call!(self.clear(mask));
    }
    fn clear_color(&self, red: f32, green: f32, blue: f32, alpha: f32) {
        call!(self.clear_color(red, green, blue, alpha));
    }
    fn clear_depth(&self, depth: f64) {
        call!(self.clear_depth(depth));
    }
    fn clip_control(&self, origin: u32, depth: u32) {
        call!(self.clip_control(origin, depth));
    }
    fn color_mask(&self, red: bool, green: bool, blue: bool, alpha: bool) {
        call!(self.color_mask(u8::from(red), u8::from(green), u8::from(blue), u8::from(alpha)));
    }
    fn compile_shader(&self, shader: u32) {
        call!(self.compile_shader(shader));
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
        call!(self.copy_tex_sub_image_2d(target, level, to_x, to_y, x, y, width, height));
    }
    fn create_program(&self) -> u32 {
        call!(self.create_program())
    }
    fn create_shader(&self, kind: u32) -> u32 {
        call!(self.create_shader(kind))
    }
    fn cull_face(&self, mode: u32) {
        call!(self.cull_face(mode));
    }
    fn delete_program(&self, program: u32) {
        call!(self.delete_program(program));
    }
    fn delete_shader(&self, shader: u32) {
        call!(self.delete_shader(shader));
    }
    fn depth_func(&self, function: u32) {
        call!(self.depth_func(function));
    }
    fn depth_mask(&self, write: bool) {
        call!(self.depth_mask(u8::from(write)));
    }
    fn disable(&self, what: u32) {
        call!(self.disable(what));
    }
    fn draw_arrays(&self, mode: u32, first: i32, count: i32) {
        call!(self.draw_arrays(mode, first, count));
    }
    fn draw_buffer(&self, buffer: u32) {
        call!(self.draw_buffer(buffer));
    }
    fn draw_elements(&self, mode: u32, count: i32, kind: u32, offset: usize) {
        call!(self.draw_elements(mode, count, kind, offset as *const c_void));
    }
    fn draw_elements_instanced(
        &self,
        mode: u32,
        count: i32,
        kind: u32,
        offset: usize,
        instances: i32,
    ) {
        call!(self.draw_elements_instanced(mode, count, kind, offset as *const c_void, instances));
    }
    fn enable(&self, what: u32) {
        call!(self.enable(what));
    }
    fn enable_vertex_attrib_array(&self, index: u32) {
        call!(self.enable_vertex_attrib_array(index));
    }
    fn flush(&self) {
        call!(self.flush());
    }
    fn framebuffer_renderbuffer(&self, target: u32, attachment: u32, kind: u32, renderbuffer: u32) {
        call!(self.framebuffer_renderbuffer(target, attachment, kind, renderbuffer));
    }
    fn framebuffer_texture_2d(
        &self,
        target: u32,
        attachment: u32,
        kind: u32,
        texture: u32,
        level: i32,
    ) {
        call!(self.framebuffer_texture_2d(target, attachment, kind, texture, level));
    }
    fn framebuffer_texture_layer(
        &self,
        target: u32,
        attachment: u32,
        texture: u32,
        level: i32,
        layer: i32,
    ) {
        call!(self.framebuffer_texture_layer(target, attachment, texture, level, layer));
    }
    fn front_face(&self, mode: u32) {
        call!(self.front_face(mode));
    }
    fn generate_mipmap(&self, target: u32) {
        call!(self.generate_mipmap(target));
    }
    fn get_error(&self) -> u32 {
        call!(self.get_error())
    }
    fn link_program(&self, program: u32) {
        call!(self.link_program(program));
    }
    fn polygon_offset(&self, factor: f32, units: f32) {
        call!(self.polygon_offset(factor, units));
    }
    fn program_parameter_i(&self, program: u32, what: u32, value: i32) {
        call!(self.program_parameter_i(program, what, value));
    }
    fn read_buffer(&self, buffer: u32) {
        call!(self.read_buffer(buffer));
    }
    fn renderbuffer_storage(&self, target: u32, format: u32, width: i32, height: i32) {
        call!(self.renderbuffer_storage(target, format, width, height));
    }
    fn renderbuffer_storage_multisample(
        &self,
        target: u32,
        samples: i32,
        format: u32,
        width: i32,
        height: i32,
    ) {
        call!(self.renderbuffer_storage_multisample(target, samples, format, width, height));
    }
    fn sampler_parameter_f(&self, sampler: u32, what: u32, value: f32) {
        call!(self.sampler_parameter_f(sampler, what, value));
    }
    fn sampler_parameter_i(&self, sampler: u32, what: u32, value: i32) {
        call!(self.sampler_parameter_i(sampler, what, value));
    }
    fn scissor(&self, x: i32, y: i32, width: i32, height: i32) {
        call!(self.scissor(x, y, width, height));
    }
    fn stencil_func(&self, function: u32, value: i32, mask: u32) {
        call!(self.stencil_func(function, value, mask));
    }
    fn stencil_op(&self, fail: u32, depth_fail: u32, pass: u32) {
        call!(self.stencil_op(fail, depth_fail, pass));
    }
    fn tex_parameter_f(&self, target: u32, what: u32, value: f32) {
        call!(self.tex_parameter_f(target, what, value));
    }
    fn tex_parameter_i(&self, target: u32, what: u32, value: i32) {
        call!(self.tex_parameter_i(target, what, value));
    }
    fn tex_storage_2d(&self, target: u32, levels: i32, format: u32, width: i32, height: i32) {
        call!(self.tex_storage_2d(target, levels, format, width, height));
    }
    fn uniform_1f(&self, location: i32, value: f32) {
        call!(self.uniform_1f(location, value));
    }
    fn uniform_1i(&self, location: i32, value: i32) {
        call!(self.uniform_1i(location, value));
    }
    fn uniform_block_binding(&self, program: u32, block: u32, binding: u32) {
        call!(self.uniform_block_binding(program, block, binding));
    }
    fn unmap_buffer(&self, target: u32) -> bool {
        call!(self.unmap_buffer(target)) != 0
    }
    fn use_program(&self, program: u32) {
        call!(self.use_program(program));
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
        call!(self.vertex_attrib_pointer(
            index,
            size,
            kind,
            u8::from(normalized),
            stride,
            offset as *const c_void
        ));
    }
    fn viewport(&self, x: i32, y: i32, width: i32, height: i32) {
        call!(self.viewport(x, y, width, height));
    }

    fn gen_buffer(&self) -> u32 {
        let mut id = 0;
        call!(self.gen_buffers(1, &mut id));
        id
    }
    fn delete_buffer(&self, id: u32) {
        call!(self.delete_buffers(1, &id));
    }
    fn gen_framebuffer(&self) -> u32 {
        let mut id = 0;
        call!(self.gen_framebuffers(1, &mut id));
        id
    }
    fn delete_framebuffer(&self, id: u32) {
        call!(self.delete_framebuffers(1, &id));
    }
    fn gen_renderbuffer(&self) -> u32 {
        let mut id = 0;
        call!(self.gen_renderbuffers(1, &mut id));
        id
    }
    fn delete_renderbuffer(&self, id: u32) {
        call!(self.delete_renderbuffers(1, &id));
    }
    fn gen_texture(&self) -> u32 {
        let mut id = 0;
        call!(self.gen_textures(1, &mut id));
        id
    }
    fn delete_texture(&self, id: u32) {
        call!(self.delete_textures(1, &id));
    }
    fn gen_vertex_array(&self) -> u32 {
        let mut id = 0;
        call!(self.gen_vertex_arrays(1, &mut id));
        id
    }
    fn delete_vertex_array(&self, id: u32) {
        call!(self.delete_vertex_arrays(1, &id));
    }

    fn gen_samplers(&self) -> [u32; 8] {
        let mut ids = [0; 8];
        call!(self.gen_samplers(8, ids.as_mut_ptr()));
        ids
    }
    fn delete_samplers(&self, samplers: &[u32; 8]) {
        call!(self.delete_samplers(8, samplers.as_ptr()));
    }

    fn buffer_data(&self, target: u32, data: &[u8], usage: u32) {
        call!(self.buffer_data(target, data.len() as isize, data.as_ptr().cast(), usage));
    }
    fn buffer_room(&self, target: u32, size: usize, usage: u32) {
        call!(self.buffer_data(target, size as isize, null(), usage));
    }
    fn buffer_sub_data(&self, target: u32, offset: usize, data: &[u8]) {
        let (offset, size) = (offset as isize, data.len() as isize);
        call!(self.buffer_sub_data(target, offset, size, data.as_ptr().cast()));
    }
    fn buffer_filled(
        &self,
        target: u32,
        size: usize,
        usage: u32,
        write: &mut dyn FnMut(&mut [u8]),
    ) -> bool {
        self.buffer_room(target, size, usage);
        Self::fill(call!(self.map_buffer(target, names::WRITE_ONLY)), size, write)
    }
    fn map_buffer_range(
        &self,
        target: u32,
        offset: usize,
        size: usize,
        access: u32,
        write: &mut dyn FnMut(&mut [u8]),
    ) -> bool {
        let memory = call!(self.map_buffer_range(target, offset as isize, size as isize, access));
        Self::fill(memory, size, write)
    }

    fn pixel_store_i(&self, what: u32, value: i32) {
        match what {
            names::UNPACK_ALIGNMENT => self.alignment.set(value),
            names::UNPACK_ROW_LENGTH => self.row_length.set(value),
            _ => {}
        }
        call!(self.pixel_store_i(what, value));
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
        if let Some(pixels) = pixels {
            self.check_pixels(size, format, kind, pixels.len());
        }
        let pixels = pixels.map_or(null(), |pixels| pixels.as_ptr().cast());
        let [width, height] = size;
        let internal = internal as i32;
        call!(self.tex_image_2d(target, level, internal, width, height, 0, format, kind, pixels));
    }
    fn tex_image_3d(
        &self,
        target: u32,
        level: i32,
        internal: u32,
        [width, height, depth]: [i32; 3],
        format: u32,
        kind: u32,
    ) {
        let internal = internal as i32;
        call!(self.tex_image_3d(
            target,
            level,
            internal,
            width,
            height,
            depth,
            0,
            format,
            kind,
            null()
        ));
    }
    fn tex_sub_image_2d(
        &self,
        target: u32,
        level: i32,
        [x, y]: [i32; 2],
        size: [i32; 2],
        format: u32,
        kind: u32,
        pixels: &[u8],
    ) {
        self.check_pixels(size, format, kind, pixels.len());
        let [width, height] = size;
        let pixels = pixels.as_ptr().cast();
        call!(self.tex_sub_image_2d(target, level, x, y, width, height, format, kind, pixels));
    }
    fn compressed_tex_sub_image_2d(
        &self,
        target: u32,
        level: i32,
        [x, y]: [i32; 2],
        [width, height]: [i32; 2],
        format: u32,
        data: &[u8],
    ) {
        let (size, data) = (data.len() as i32, data.as_ptr().cast());
        call!(self
            .compressed_tex_sub_image_2d(target, level, x, y, width, height, format, size, data));
    }
    fn read_pixels(
        &self,
        [x, y]: [i32; 2],
        [width, height]: [i32; 2],
        format: u32,
        kind: u32,
        pixels: &mut [u8],
    ) {
        let row = (width.max(0) as usize * pixel_size(format, kind)).next_multiple_of(4);
        let needed = row * height.max(0) as usize;
        assert!(needed <= pixels.len(), "{needed} bytes do not fit into {}", pixels.len());
        let pixels = pixels.as_mut_ptr().cast();
        call!(self.read_pixels(x, y, width, height, format, kind, pixels));
    }

    fn shader_source(&self, shader: u32, text: &[u8]) {
        call!(self.shader_source(shader, 1, &text.as_ptr().cast(), &(text.len() as i32)));
    }
    fn get_shader_iv(&self, shader: u32, what: u32) -> i32 {
        let mut value = 0;
        call!(self.get_shader_iv(shader, what, &mut value));
        value
    }
    fn get_shader_info_log(&self, shader: u32, size: usize) -> String {
        text(size, |size, written, text| {
            call!(self.get_shader_info_log(shader, size, written, text));
        })
    }
    fn get_program_iv(&self, program: u32, what: u32) -> i32 {
        let mut value = 0;
        call!(self.get_program_iv(program, what, &mut value));
        value
    }
    fn get_program_info_log(&self, program: u32, size: usize) -> String {
        text(size, |size, written, text| {
            call!(self.get_program_info_log(program, size, written, text));
        })
    }
    fn get_program_binary(&self, program: u32, size: usize) -> (u32, Vec<u8>) {
        let (mut data, mut written, mut format) = (vec![0u8; size], 0, 0);
        let memory = data.as_mut_ptr().cast();
        call!(self.get_program_binary(program, size as i32, &mut written, &mut format, memory));
        data.truncate(written.max(0) as usize);
        (format, data)
    }
    fn program_binary(&self, program: u32, format: u32, data: &[u8]) {
        let memory = if data.is_empty() { null() } else { data.as_ptr().cast() };
        call!(self.program_binary(program, format, memory, data.len() as i32));
    }
    fn get_uniform_block_index(&self, program: u32, name: &CStr) -> u32 {
        call!(self.get_uniform_block_index(program, name.as_ptr()))
    }
    fn get_uniform_location(&self, program: u32, name: &CStr) -> i32 {
        call!(self.get_uniform_location(program, name.as_ptr()))
    }
    fn uniform_matrix_4fv(&self, location: i32, matrix: &[f32; 16]) {
        call!(self.uniform_matrix_4fv(location, 1, 0, matrix.as_ptr()));
    }

    fn get_integers(&self, what: u32) -> [i32; 4] {
        // More than any query of the backend writes.
        let mut values = [0; 16];
        call!(self.get_integer_v(what, values.as_mut_ptr()));
        [values[0], values[1], values[2], values[3]]
    }
    fn get_float(&self, what: u32, otherwise: f32) -> f32 {
        let mut values = [otherwise; 16];
        call!(self.get_float_v(what, values.as_mut_ptr()));
        values[0]
    }
    fn is_extension(&self, index: u32, name: &[u8]) -> bool {
        let text = call!(self.get_string_i(names::EXTENSIONS, index));
        // SAFETY: OpenGL returns a text that stays, with a 0 at its end.
        !text.is_null() && unsafe { CStr::from_ptr(text.cast()) }.to_bytes() == name
    }

    fn push_debug_group(&self, source: u32, id: u32, text: &str) {
        if has!(self.push_debug_group) {
            let (size, text) = (text.len() as i32, text.as_ptr().cast());
            call!(self.push_debug_group(source, id, size, text));
        }
    }
    fn pop_debug_group(&self) {
        if has!(self.pop_debug_group) {
            call!(self.pop_debug_group());
        }
    }
    fn has_clip_control(&self) -> bool {
        // SAFETY: like the slots.
        unsafe { *self.table.has_clip_control != 0 }
    }

    // Buffers, render targets and shadow maps.

    fn buffer_floats(&self, target: u32, data: &[f32], usage: u32) {
        let size = size_of_val(data) as isize;
        call!(self.buffer_data(target, size, data.as_ptr().cast(), usage));
    }
    fn map_buffer(&self, target: u32, size: usize, write: &mut dyn FnMut(&mut [u8])) -> bool {
        Self::fill(call!(self.map_buffer(target, names::WRITE_ONLY)), size, write)
    }
    fn read_depth(&self, [width, height]: [i32; 2], depths: &mut [f32]) {
        check_depths(&[width, height], depths);
        let (format, kind) = (names::DEPTH_COMPONENT, names::FLOAT);
        let depths = depths.as_mut_ptr().cast();
        call!(self.read_pixels(0, 0, width, height, format, kind, depths));
    }
    fn get_depths(&self, target: u32, size: [i32; 3], depths: &mut [f32]) {
        check_depths(&size, depths);
        let (format, kind) = (names::DEPTH_COMPONENT, names::FLOAT);
        call!(self.get_tex_image(target, 0, format, kind, depths.as_mut_ptr().cast()));
    }

    // Drawing.

    fn buffer_sub_vertices(&self, target: u32, offset: usize, vertices: &[ScreenVertex]) {
        let (offset, size) = (offset as isize, size_of_val(vertices) as isize);
        call!(self.buffer_sub_data(target, offset, size, vertices.as_ptr().cast()));
    }
    fn buffer_sub_matrices(&self, target: u32, matrices: &[GfxMatrix]) {
        let size = size_of_val(matrices) as isize;
        call!(self.buffer_sub_data(target, 0, size, matrices.as_ptr().cast()));
    }
    fn buffer_sub_indices(&self, target: u32, offset: usize, indices: &[u16]) {
        let (offset, size) = (offset as isize, size_of_val(indices) as isize);
        call!(self.buffer_sub_data(target, offset, size, indices.as_ptr().cast()));
    }
}

/// Panics if OpenGL would write past the end.
fn check_depths(size: &[i32], depths: &[f32]) {
    let needed: usize = size.iter().map(|&size| size.max(0) as usize).product();
    assert!(needed <= depths.len(), "{needed} depths do not fit into {}", depths.len());
}
