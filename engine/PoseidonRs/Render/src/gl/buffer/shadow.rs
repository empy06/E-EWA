//! `EngineGL33_ShadowDepth.cpp`: the shadow maps, which have the distance from the sun to what is
//! nearest to it. The matrices come from [`crate::shadow`].

use super::layout;
use crate::gl::{names, Device, Level};

/// A matrix as OpenGL has it.
type Matrix = [f32; 16];

const VERTEX: &str = "#version 330 core
layout(location = 0) in vec3 pos;
uniform mat4 uLightVP;
void main() { gl_Position = uLightVP * vec4(pos, 1.0); }
";

const FRAGMENT: &str = "#version 330 core
void main() {}
";

/// Leaves out what is transparent, so that leaves have the shadow of leaves.
const ALPHA_VERTEX: &str = "#version 330 core
layout(location = 0) in vec3 pos;
layout(location = 1) in vec2 uv;
uniform mat4 uLightVP;
out vec2 vUV;
void main() { vUV = uv; gl_Position = uLightVP * vec4(pos, 1.0); }
";

const ALPHA_FRAGMENT: &str = "#version 330 core
in vec2 vUV;
uniform sampler2D uTex;
void main() { if (texture(uTex, vUV).a < 0.5) discard; }
";

/// Some of the triangles with alpha.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlphaBatch {
    pub texture: u32,
    pub first_vertex: i32,
    pub vertex_count: i32,
}

/// Triangles that throw shadows.
#[derive(Clone, Copy, Default)]
pub struct Casters<'a> {
    /// x, y and z of every vertex.
    pub solid: &'a [f32],
    /// x, y, z, u and v.
    pub alpha: &'a [f32],
    pub batches: &'a [AlphaBatch],
}

/// Numbers of a vertex of `Casters`.
const SOLID: usize = 3;
const ALPHA: usize = 5;

/// Programs and buffers are made when they are first needed, and stay. As in C++, they do so when the
/// engine is made anew.
#[derive(Default)]
pub struct ShadowMaps {
    solid: Option<Program>,
    solid_mesh: Option<Mesh>,
    alpha: Option<Program>,
    alpha_mesh: Option<Mesh>,
    /// For `probe` only.
    probe: Map,
    cascades: Map,
}

struct Program {
    id: u32,
    light: i32,
    /// Only used with alpha.
    texture: i32,
}

struct Mesh {
    array: u32,
    vertices: u32,
}

/// A texture with depths, or a list of them, and the framebuffer to draw into it.
#[derive(Default)]
struct Map {
    framebuffer: u32,
    texture: u32,
    /// Resolution and number of layers of the last one that OpenGL has accepted.
    accepted: [i32; 2],
    /// Those of `texture`.
    actual: [i32; 2],
}

fn compile(device: &Device, kind: u32, text: &str) -> Option<u32> {
    let gl = &device.gl;
    let shader = gl.create_shader(kind);
    gl.shader_source(shader, text.as_bytes());
    gl.compile_shader(shader);
    if gl.get_shader_iv(shader, names::COMPILE_STATUS) != 0 {
        return Some(shader);
    }
    let log = gl.get_shader_info_log(shader, 512);
    device.log(Level::Error, format_args!("GL33 shadow-depth shader compile: {log}"));
    gl.delete_shader(shader);
    None
}

impl Program {
    fn new(device: &Device, vertex: &str, fragment: &str, has_texture: bool) -> Option<Self> {
        let vertex = compile(device, names::VERTEX_SHADER, vertex);
        let fragment = compile(device, names::FRAGMENT_SHADER, fragment);
        // As in C++, the one that is good is not deleted.
        let (vertex, fragment) = (vertex?, fragment?);
        let gl = &device.gl;
        let id = gl.create_program();
        gl.attach_shader(id, vertex);
        gl.attach_shader(id, fragment);
        gl.link_program(id);
        gl.delete_shader(vertex);
        gl.delete_shader(fragment);
        if gl.get_program_iv(id, names::LINK_STATUS) == 0 {
            gl.delete_program(id);
            return None;
        }
        let light = gl.get_uniform_location(id, c"uLightVP");
        let texture = if has_texture { gl.get_uniform_location(id, c"uTex") } else { -1 };
        Some(Self { id, light, texture })
    }
}

impl Mesh {
    fn new(device: &mut Device, numbers: usize) -> Self {
        let array = device.gl.gen_vertex_array();
        let vertices = device.gl.gen_buffer();
        device.bind_array(array);
        let gl = &*device.gl;
        gl.bind_buffer(names::ARRAY_BUFFER, vertices);
        let stride = numbers * size_of::<f32>();
        layout::floats(gl, 0, 3, stride, 0);
        if numbers == ALPHA {
            layout::floats(gl, 1, 2, stride, SOLID * size_of::<f32>());
        }
        device.bind_array(0);
        Self { array, vertices }
    }

    fn upload(&self, device: &mut Device, vertices: &[f32]) {
        device.bind_array(self.array);
        device.gl.bind_buffer(names::ARRAY_BUFFER, self.vertices);
        device.gl.buffer_floats(names::ARRAY_BUFFER, vertices, names::DYNAMIC_DRAW);
    }
}

fn some<T>(place: &mut Option<T>, make: impl FnOnce() -> Option<T>) -> Option<&T> {
    if place.is_none() {
        *place = make();
    }
    place.as_ref()
}

impl Map {
    /// Makes one layer, or a texture with several if `layers` says so. Returns the framebuffer.
    ///
    /// As in C++, after a failure the old size still counts as that of the map, so asking for it again
    /// gives the framebuffer that has failed.
    fn make(&mut self, device: &mut Device, resolution: i32, layers: Option<i32>) -> Option<u32> {
        let size = [resolution, layers.unwrap_or(1)];
        if self.framebuffer != 0 && self.accepted == size {
            return Some(self.framebuffer);
        }
        if self.texture != 0 {
            if layers.is_none() {
                device.bindings.texture_deleted(self.texture);
            }
            device.gl.delete_texture(self.texture);
        }
        if self.framebuffer != 0 {
            device.gl.delete_framebuffer(self.framebuffer);
        }

        self.texture = device.gl.gen_texture();
        self.actual = size;
        let target = if layers.is_some() { names::TEXTURE_2D_ARRAY } else { names::TEXTURE_2D };
        device.gl.bind_texture(target, self.texture);
        if layers.is_none() {
            // Which unit is active is not known.
            device.bindings.invalidate();
        }
        let gl = &device.gl;
        let (internal, format) = (names::DEPTH_COMPONENT24, names::DEPTH_COMPONENT);
        if let Some(layers) = layers {
            let size = [resolution, resolution, layers];
            gl.tex_image_3d(target, 0, internal, size, format, names::FLOAT);
        } else {
            gl.tex_image_2d(target, 0, internal, [resolution; 2], format, names::FLOAT, None);
        }
        for (what, value) in [
            (names::TEXTURE_MIN_FILTER, names::NEAREST),
            (names::TEXTURE_MAG_FILTER, names::NEAREST),
            (names::TEXTURE_WRAP_S, names::CLAMP_TO_EDGE),
            (names::TEXTURE_WRAP_T, names::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i(target, what, value as i32);
        }

        self.framebuffer = gl.gen_framebuffer();
        gl.bind_framebuffer(names::FRAMEBUFFER, self.framebuffer);
        if layers.is_some() {
            self.attach(device, 0);
        } else {
            let (to, attachment) = (names::FRAMEBUFFER, names::DEPTH_ATTACHMENT);
            gl.framebuffer_texture_2d(to, attachment, target, self.texture, 0);
        }
        gl.draw_buffer(names::NONE);
        gl.read_buffer(names::NONE);
        let status = gl.check_framebuffer_status(names::FRAMEBUFFER);
        gl.bind_framebuffer(names::FRAMEBUFFER, 0);
        if status != names::FRAMEBUFFER_COMPLETE {
            let which = if layers.is_some() { "cascade" } else { "shadow-depth" };
            device.log(Level::Error, format_args!("GL33 {which} FBO incomplete: {status}"));
            return None;
        }
        self.accepted = size;
        Some(self.framebuffer)
    }

    /// What is drawn next goes into this layer.
    fn attach(&self, device: &Device, layer: i32) {
        let (to, attachment) = (names::FRAMEBUFFER, names::DEPTH_ATTACHMENT);
        device.gl.framebuffer_texture_layer(to, attachment, self.texture, 0, layer);
    }
}

/// What was bound before. Depth and culling are not restored: whoever draws next sets them, after
/// C++ has forgotten what it set last.
struct Before {
    framebuffer: u32,
    program: u32,
    array: u32,
    buffer: u32,
    viewport: [i32; 4],
}

impl Before {
    fn new(device: &Device) -> Self {
        let gl = &device.gl;
        Self {
            framebuffer: gl.get_integer(names::FRAMEBUFFER_BINDING) as u32,
            program: gl.get_integer(names::CURRENT_PROGRAM) as u32,
            array: gl.get_integer(names::VERTEX_ARRAY_BINDING) as u32,
            buffer: gl.get_integer(names::ARRAY_BUFFER_BINDING) as u32,
            viewport: gl.get_integers(names::VIEWPORT),
        }
    }

    fn restore(self, device: &mut Device) {
        let gl = &device.gl;
        gl.bind_framebuffer(names::FRAMEBUFFER, self.framebuffer);
        let [x, y, width, height] = self.viewport;
        gl.viewport(x, y, width, height);
        gl.use_program(self.program);
        gl.bind_buffer(names::ARRAY_BUFFER, self.buffer);
        device.bind_array(self.array);
    }
}

/// Binds a framebuffer with a map and prepares drawing depth from both sides of triangles.
fn begin(device: &Device, framebuffer: u32, resolution: i32) {
    let gl = &device.gl;
    gl.bind_framebuffer(names::FRAMEBUFFER, framebuffer);
    gl.viewport(0, 0, resolution, resolution);
    gl.enable(names::DEPTH_TEST);
    gl.depth_func(names::LEQUAL);
    gl.depth_mask(true);
    gl.disable(names::CULL_FACE);
}

impl ShadowMaps {
    /// `ShadowDepthProbe`: draws triangles into a map of its own and reads it back, from the bottom to
    /// the top. `depth` has `resolution * resolution` numbers. False if there is nothing to draw or
    /// OpenGL fails.
    pub fn probe(
        &mut self,
        device: &mut Device,
        light: &Matrix,
        vertices: &[f32],
        resolution: i32,
        depth: &mut [f32],
    ) -> bool {
        if vertices.len() < 3 * SOLID || resolution <= 0 {
            return false;
        }
        let Some(program) = some(&mut self.solid, || Program::new(device, VERTEX, FRAGMENT, false))
        else {
            return false;
        };
        let Some(framebuffer) = self.probe.make(device, resolution, None) else {
            return false;
        };
        let mesh = self.solid_mesh.get_or_insert_with(|| Mesh::new(device, SOLID));

        let before = Before::new(device);
        begin(device, framebuffer, resolution);
        device.gl.clear_depth(1.0);
        device.clear_buffers(names::DEPTH_BUFFER_BIT);
        device.gl.use_program(program.id);
        device.gl.uniform_matrix_4fv(program.light, light);
        mesh.upload(device, vertices);
        device.gl.draw_arrays(names::TRIANGLES, 0, (vertices.len() / SOLID) as i32);
        device.gl.read_depth([resolution; 2], depth);
        before.restore(device);
        true
    }

    /// `RenderCascadeArray`: draws all triangles into a layer for each of `lights`. Returns the
    /// texture with the layers, or `None` if there is nothing to draw or OpenGL fails.
    pub fn draw(
        &mut self,
        device: &mut Device,
        lights: &[Matrix],
        resolution: i32,
        casters: &Casters,
    ) -> Option<u32> {
        let Casters { solid, alpha, batches } = *casters;
        let has_solid = solid.len() >= 3 * SOLID;
        let has_alpha = alpha.len() >= 3 * ALPHA && !batches.is_empty();
        if lights.is_empty() || resolution <= 0 || !(has_solid || has_alpha) {
            return None;
        }
        let solid_program =
            some(&mut self.solid, || Program::new(device, VERTEX, FRAGMENT, false))?;
        let framebuffer = self.cascades.make(device, resolution, Some(lights.len() as i32))?;
        let solid_mesh = &*self.solid_mesh.get_or_insert_with(|| Mesh::new(device, SOLID));
        let with_alpha = if has_alpha {
            let make = || Program::new(device, ALPHA_VERTEX, ALPHA_FRAGMENT, true);
            let program = some(&mut self.alpha, make)?;
            Some((program, &*self.alpha_mesh.get_or_insert_with(|| Mesh::new(device, ALPHA))))
        } else {
            None
        };

        let before = Before::new(device);
        begin(device, framebuffer, resolution);
        if has_solid {
            solid_mesh.upload(device, solid);
        }
        if let Some((_, mesh)) = with_alpha {
            mesh.upload(device, alpha);
        }
        device.gl.clear_depth(1.0);
        for (layer, light) in lights.iter().enumerate() {
            self.cascades.attach(device, layer as i32);
            device.clear_buffers(names::DEPTH_BUFFER_BIT);
            if has_solid {
                // Keeps the sides that face away from the sun. A lit side is then clearly nearer than
                // the stored depth and does not shadow itself.
                device.gl.enable(names::CULL_FACE);
                device.gl.cull_face(names::FRONT);
                device.gl.use_program(solid_program.id);
                device.gl.uniform_matrix_4fv(solid_program.light, light);
                device.bind_array(solid_mesh.array);
                device.gl.draw_arrays(names::TRIANGLES, 0, (solid.len() / SOLID) as i32);
            }
            if let Some((program, mesh)) = with_alpha {
                // Leaves have two sides.
                device.gl.disable(names::CULL_FACE);
                device.gl.use_program(program.id);
                device.gl.uniform_matrix_4fv(program.light, light);
                device.gl.uniform_1i(program.texture, 0);
                device.activate_unit(0);
                device.bind_array(mesh.array);
                for batch in batches.iter().filter(|batch| batch.vertex_count >= 3) {
                    device.bind_texture(0, batch.texture);
                    let (first, count) = (batch.first_vertex, batch.vertex_count);
                    device.gl.draw_arrays(names::TRIANGLES, first, count);
                }
            }
        }
        before.restore(device);
        Some(self.cascades.texture)
    }

    /// `DumpShadowMap`: a gray picture of the first map, from the top to the bottom. The numbers are
    /// those of the maps that the frame uses. False if there are none.
    pub fn picture(&self, device: &Device, resolution: i32, layers: i32, gray: &mut [u8]) -> bool {
        let row = usize::try_from(resolution).unwrap_or(0);
        if row == 0 || self.cascades.texture == 0 || layers < 1 {
            return false;
        }
        let target = names::TEXTURE_2D_ARRAY;
        let before = device.gl.get_integer(names::TEXTURE_BINDING_2D_ARRAY) as u32;
        device.gl.bind_texture(target, self.cascades.texture);
        // DIVERGENCE: after a failure, the texture can be larger than what the frame uses. C++ lets
        // OpenGL write past the end of its memory then.
        let [resolution, layers] = self.cascades.actual;
        let size = [resolution, resolution, layers];
        let room = size.iter().map(|&size| size as usize).product::<usize>();
        let mut depths = vec![1.0; room.max(row * row)];
        device.gl.get_depths(target, size, &mut depths);
        device.gl.bind_texture(target, before);

        let rows = depths[..row * row].chunks_exact(row).rev();
        for (gray, &depth) in gray.iter_mut().zip(rows.flatten()) {
            // 35 is where nothing is.
            *gray = if depth >= 0.999 { 35 } else { ((0.15 + (1.0 - depth) * 0.85) * 255.0) as u8 };
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gl::fake::device;

    const LIGHT: Matrix = [0.5; 16];
    const BATCHES: [AlphaBatch; 2] = [
        AlphaBatch { texture: 50, first_vertex: 0, vertex_count: 3 },
        AlphaBatch { texture: 60, first_vertex: 3, vertex_count: 2 },
    ];
    const CASTERS: Casters = Casters { solid: &[1.0; 9], alpha: &[2.0; 15], batches: &BATCHES };

    #[test]
    fn every_light_gets_a_layer() {
        let (mut device, calls) = device();
        let mut maps = ShadowMaps::default();
        let map = maps.draw(&mut device, &[LIGHT; 3], 64, &CASTERS);
        let first = calls.take();
        assert!(first.contains(&"tex_image_3d 35866 0 33190 [64, 64, 3] 6402 5126".to_string()));
        assert!(map.is_some());

        assert_eq!(maps.draw(&mut device, &[LIGHT; 3], 64, &CASTERS), map);
        let calls = calls.take();
        let count = |start: &str| calls.iter().filter(|call| call.starts_with(start)).count();
        assert_eq!(count("framebuffer_texture_layer"), 3);
        // The second batch is no triangle.
        assert_eq!(count("draw_arrays 4 0 3"), 6);
        assert_eq!((count("draw_arrays"), count("buffer_floats")), (6, 2));
        assert_eq!((count("gen_"), count("create_")), (0, 0));
        // 1 is what the fake says was bound.
        assert_eq!(calls[calls.len() - 5..][..2], ["bind_framebuffer 36160 1", "viewport 1 1 1 1"]);
    }

    #[test]
    fn nothing_to_draw_is_no_call() {
        let (mut device, calls) = device();
        let mut maps = ShadowMaps::default();
        let casters = Casters { solid: &[1.0; 8], batches: &[], ..CASTERS };
        assert_eq!(maps.draw(&mut device, &[LIGHT], 64, &casters), None);
        assert_eq!(maps.draw(&mut device, &[], 64, &CASTERS), None);
        assert_eq!(maps.draw(&mut device, &[LIGHT], 0, &CASTERS), None);
        assert!(!maps.probe(&mut device, &LIGHT, &[1.0; 8], 2, &mut [0.0; 4]));
        assert!(calls.take().is_empty());
    }

    #[test]
    fn a_failure_is_tried_again() {
        let (mut device, calls) = device();
        let mut maps = ShadowMaps::default();
        calls.integers.borrow_mut().insert(names::COMPILE_STATUS, [0; 4]);
        assert!(!maps.probe(&mut device, &LIGHT, CASTERS.solid, 2, &mut [0.0; 4]));
        assert_eq!(calls.log.take()[0], "Error: GL33 shadow-depth shader compile: shader log");
        calls.integers.borrow_mut().clear();

        calls.integers.borrow_mut().insert(names::FRAMEBUFFER_COMPLETE, [0; 4]);
        assert!(!maps.probe(&mut device, &LIGHT, CASTERS.solid, 2, &mut [0.0; 4]));
        assert_eq!(calls.log.take(), ["Error: GL33 shadow-depth FBO incomplete: 0"]);
        calls.integers.borrow_mut().clear();
        assert!(maps.probe(&mut device, &LIGHT, CASTERS.solid, 2, &mut [0.0; 4]));
    }

    #[test]
    fn pictures_start_at_the_top() {
        let (mut device, calls) = device();
        let mut maps = ShadowMaps::default();
        let mut picture = [0; 4];
        assert!(!maps.picture(&device, 2, 1, &mut picture));
        maps.draw(&mut device, &[LIGHT; 2], 2, &CASTERS);
        calls.take();
        // The fake gives 0, 1/8, 2/8 and so on.
        let gray = |depth: f32| ((0.15 + (1.0 - depth) * 0.85) * 255.0) as u8;
        let expected = [0.25, 0.375, 0.0, 0.125].map(gray);
        assert!(maps.picture(&device, 2, 2, &mut picture));
        assert_eq!(picture, expected);
        assert_eq!(calls.take().last().unwrap(), "bind_texture 35866 1");
    }
}
