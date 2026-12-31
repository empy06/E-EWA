//! Compiling and linking.

use std::fs::{self, File};
use std::io::{BufReader, Read};

use poseidon_core::path;

use super::cache::{self, StoredProgram, StoredPrograms};
use super::{source, PixelShader, VertexShader};
use crate::gl::{names, Device, Gl, Level};

/// `PixelShaderMode`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Time {
    #[default]
    Day,
    Night,
}

/// `PixelShaderSpecular`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Specular {
    With,
    #[default]
    Without,
}

/// What decides which program is used. `None` before the first choice, and for the pixel shader
/// after another program was used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub vertex: Option<VertexShader>,
    pub pixel: Option<PixelShader>,
    pub time: Time,
    pub specular: Specular,
}

const VERTEX_SHADERS: usize = VertexShader::VALUES.len();
const PIXEL_SHADERS: usize = PixelShader::VALUES.len();
const VERTEX_NAMES: [&str; VERTEX_SHADERS] = ["vsScreen", "vsTransform", "vsShadow"];
const PIXEL_NAMES: [&str; PIXEL_SHADERS] =
    ["psNormal", "psDetail", "psGrass", "psWater", "psFlat", "psShadow"];

/// 0 where compiling or linking has failed.
#[derive(Default)]
pub struct Programs {
    pub overrides: Vec<u8>,
    vertex_shaders: [u32; VERTEX_SHADERS],
    pixel_shaders: [u32; PIXEL_SHADERS],
    /// For each vertex shader, [`Specular`], [`Time`] and pixel shader.
    linked: [[[[u32; PIXEL_SHADERS]; 2]; 2]; VERTEX_SHADERS],
}

impl Programs {
    /// The programs of an engine that is gone, without deleting them.
    pub fn forget(&mut self) {
        self.linked = Default::default();
    }

    /// The program with this pixel shader and otherwise as selected, if there is one.
    pub fn get(&self, selection: Selection, shader: PixelShader) -> Option<u32> {
        let vertex = selection.vertex.unwrap_or(VertexShader::Transform);
        let programs = &self.linked[vertex as usize][selection.specular as usize];
        Some(programs[selection.time as usize][shader as usize]).filter(|&program| program != 0)
    }

    pub fn compile_vertex_shaders(&mut self, device: &Device) {
        self.vertex_shaders = VERTEX_NAMES
            .map(|name| compile(device, &self.overrides, names::VERTEX_SHADER, name).unwrap_or(0));
    }

    /// `InitPixelShaders`. The pixel shaders are only compiled if a program is not in the file.
    pub fn link_all(&mut self, device: &Device, cache_folder: &[u8]) {
        let hash = source_hash();
        let file = path::from_bytes(&[cache_folder, b"gl33_shaders.bin"].concat());
        let mut stored = StoredPrograms::new();
        let is_good = File::open(&file)
            .is_ok_and(|file| cache::read(&mut BufReader::new(file), hash, &mut stored));
        let shown = file.display();
        if is_good {
            let count = stored.len();
            device.log(
                Level::Info,
                format_args!("GL33: shader cache hit ({count} entries) — '{shown}'"),
            );
        } else {
            device.log(
                Level::Info,
                format_args!("GL33: shader cache miss/invalid — compiling all programs ({shown})"),
            );
        }

        let mut has_compiled = false;
        let mut has_linked = false;
        for v in 0..VERTEX_SHADERS {
            let vertex_shader = self.vertex_shaders[v];
            if vertex_shader == 0 {
                continue;
            }
            for (s, m, i) in (0..2)
                .flat_map(|s| (0..2).flat_map(move |m| (0..PIXEL_SHADERS).map(move |i| (s, m, i))))
            {
                let key = (v << 24 | s << 16 | m << 8 | i) as u32;
                let from_file = stored.get(&key).filter(|_| is_good);
                let mut program = from_file.and_then(|stored| restore(&*device.gl, stored));
                if program.is_none() {
                    if !has_compiled {
                        has_compiled = true;
                        self.compile_pixel_shaders(device);
                    }
                    let pixel_shader = self.pixel_shaders[i];
                    if pixel_shader == 0 {
                        // The program from before a reset stays.
                        continue;
                    }
                    let name = format!("prog_v{v}_s{s}_m{m}_ps{i}");
                    program = link(device, [vertex_shader, pixel_shader], &name, true);
                    if let Some(program) = program {
                        if let Some(program) = to_store(device, program) {
                            stored.insert(key, program);
                        }
                        has_linked = true;
                    }
                }
                self.linked[v][s][m][i] = program.unwrap_or(0);
                if let Some(program) = program {
                    connect(&*device.gl, program);
                }
            }
        }

        if has_linked && !stored.is_empty() {
            // If this fails, so does writing the file.
            let _ = fs::create_dir_all(path::from_bytes(cache_folder));
            if fs::write(&file, cache::write(hash, &stored)).is_err() {
                device.log(
                    Level::Debug,
                    format_args!("GL33: shader cache: cannot open '{shown}' for write"),
                );
            }
            let count = stored.len();
            device.log(Level::Info, format_args!("GL33: shader cache saved ({count} entries)"));
        }
    }

    fn compile_pixel_shaders(&mut self, device: &Device) {
        self.pixel_shaders = PIXEL_NAMES.map(|name| {
            compile(device, &self.overrides, names::FRAGMENT_SHADER, name).unwrap_or(0)
        });
    }

    pub fn delete_vertex_shaders(&mut self, gl: &dyn Gl) {
        delete_shaders(gl, &mut self.vertex_shaders);
    }

    /// Also deletes the pixel shaders.
    pub fn delete_programs(&mut self, gl: &dyn Gl) {
        gl.use_program(0);
        for program in self.linked.iter_mut().flatten().flatten().flatten() {
            if *program != 0 {
                gl.delete_program(*program);
                *program = 0;
            }
        }
        delete_shaders(gl, &mut self.pixel_shaders);
    }
}

fn delete_shaders(gl: &dyn Gl, shaders: &mut [u32]) {
    for shader in shaders {
        if *shader != 0 {
            gl.delete_shader(*shader);
            *shader = 0;
        }
    }
}

/// The shaders in the program, whether or not files take their place.
fn source_hash() -> u64 {
    let names = VERTEX_NAMES.iter().chain(&PIXEL_NAMES);
    cache::hash(names.map(|name| source::text(name)))
}

/// `TryLoadShaderOverride`
fn load_override(device: &Device, folder: &[u8], name: &str) -> Option<Vec<u8>> {
    if folder.is_empty() {
        return None;
    }
    let path = path::from_bytes(folder).join(format!("{name}.glsl"));
    let mut file = File::open(&path).ok()?;
    let mut text = Vec::new();
    // What could be read counts, also if that is nothing.
    let _ = file.read_to_end(&mut text);
    let (path, size) = (path.display(), text.len());
    device.log(Level::Info, format_args!("GL33: shader override loaded — {path} ({size} bytes)"));
    Some(text)
}

pub fn compile(device: &Device, overrides: &[u8], kind: u32, name: &str) -> Option<u32> {
    let gl = &*device.gl;
    let own = load_override(device, overrides, name);
    let text = own.as_deref().unwrap_or_else(|| source::text(name).as_bytes());
    // C++ passes it as a C string.
    let text = text.split(|&byte| byte == 0).next().unwrap_or_default();

    let shader = gl.create_shader(kind);
    gl.shader_source(shader, text);
    gl.compile_shader(shader);
    if gl.get_shader_iv(shader, names::COMPILE_STATUS) == 0 {
        let log = gl.get_shader_info_log(shader, 1024);
        device.log(Level::Error, format_args!("GL33: Shader compile error [{name}]: {log}"));
        gl.delete_shader(shader);
        return None;
    }
    Some(shader)
}

/// `retrievable`: whether the linked program will be asked for, to keep it.
pub fn link(device: &Device, shaders: [u32; 2], name: &str, retrievable: bool) -> Option<u32> {
    let gl = &*device.gl;
    let program = gl.create_program();
    if retrievable {
        gl.program_parameter_i(program, names::PROGRAM_BINARY_RETRIEVABLE_HINT, 1);
    }
    for shader in shaders {
        gl.attach_shader(program, shader);
    }
    gl.link_program(program);
    if gl.get_program_iv(program, names::LINK_STATUS) == 0 {
        let log = gl.get_program_info_log(program, 1024);
        device.log(Level::Error, format_args!("GL33: Program link error [{name}]: {log}"));
        gl.delete_program(program);
        return None;
    }
    device.log(Level::Debug, format_args!("GL33: Shader program [{name}] OK"));
    Some(program)
}

/// `TryRestoreProgramFromCache`. The driver refuses what another version of it has made.
fn restore(gl: &dyn Gl, stored: &StoredProgram) -> Option<u32> {
    let program = gl.create_program();
    gl.program_binary(program, stored.format, &stored.data);
    if gl.get_program_iv(program, names::LINK_STATUS) == 0 {
        gl.delete_program(program);
        return None;
    }
    Some(program)
}

/// `CaptureProgramBinary`
fn to_store(device: &Device, program: u32) -> Option<StoredProgram> {
    let debug = |message| device.log(Level::Debug, message);
    let size = device.gl.get_program_iv(program, names::PROGRAM_BINARY_LENGTH);
    let Some(size) = usize::try_from(size).ok().filter(|&size| size > 0) else {
        debug(format_args!("GL33: shader cache: GL_PROGRAM_BINARY_LENGTH=0 for prog={program}"));
        return None;
    };
    let (format, data) = device.gl.get_program_binary(program, size);
    if data.is_empty() {
        debug(format_args!("GL33: shader cache: glGetProgramBinary returned 0 for prog={program}"));
        return None;
    }
    Some(StoredProgram { format, data })
}

/// Tells a program where its constants and textures are.
fn connect(gl: &dyn Gl, program: u32) {
    let block = |name| gl.get_uniform_block_index(program, name);
    let bind = |block, binding| {
        if block != names::INVALID_INDEX {
            gl.uniform_block_binding(program, block, binding);
        }
    };
    bind(block(c"WorldInstances"), 2);
    let (vertex, pixel) = (block(c"VSConstants"), block(c"PSConstants"));
    bind(vertex, 0);
    bind(pixel, 1);
    gl.use_program(program);
    let texture = |name| gl.get_uniform_location(program, name);
    let set = |location, unit| {
        if location >= 0 {
            gl.uniform_1i(location, unit);
        }
    };
    let (first, second) = (texture(c"tex0"), texture(c"tex1"));
    set(first, 0);
    set(second, 1);
    set(texture(c"shadowMap"), 2);
    gl.use_program(0);
}
