//! `EngineGL33_State.cpp`: samplers, `ApplyPipeline` and which textures are bound.

use super::{Host, Settings};
use crate::gl::shader::{pixel_slot, PixelShader, TexGen, VertexShader};
use crate::gl::texture::TextureId;
use crate::gl::{names, Backend, Gl, Level};
use crate::pass::Backend as Flags;
use crate::pass::{
    build_render_pass_descriptor, validate_render_pass_descriptor, AlphaMode, BlendMode,
    BuildContext, CullMode, DepthMode, FogMode, FrontFaceMode, LegacySpec, RenderPassDescriptor,
    SamplerFilter, SamplerMode, ShaderFamily, SurfaceMode, TexGenMode,
};

/// A texture that some surfaces have besides their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SecondTexture {
    Detail,
    Specular,
    Grass,
}

/// Which vertices a draw reads: those of the queues, or those of a mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Input {
    Screen,
    Mesh,
}

/// What `ApplyPipeline` depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Applied {
    /// As bytes, which compare faster than fields. Each part of a mesh does this.
    descriptor: [u8; RenderPassDescriptor::SIZE],
    is_in_3d: bool,
    can_cover: bool,
    input: Input,
}

pub struct State {
    /// There is an OpenGL, so [`Backend::make_white`] was called.
    pub(super) is_ready: bool,
    /// For all combinations of repeating or not, and smooth or not.
    samplers: [u32; 8],
    /// One white pixel, for what has no texture. 0 before it is made.
    white: u32,
    /// `None` if someone else has changed something.
    applied: Option<Applied>,
    /// The last one without contradictions, which need not be looked for again.
    valid: [u8; RenderPassDescriptor::SIZE],
    /// Holes get smooth edges if pixels have several samples.
    pub wants_coverage: bool,
    has_coverage: bool,
    /// Everything is drawn in one colour, to look for errors.
    is_flat: bool,
    tex_gen: TexGen,
    /// What unit 1 has, and why.
    second: Option<SecondTexture>,
    pub(super) second_handle: u32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            is_ready: false,
            samplers: [0; 8],
            white: 0,
            applied: None,
            valid: RenderPassDescriptor::default().to_bytes(),
            wants_coverage: true,
            has_coverage: false,
            is_flat: false,
            tex_gen: TexGen::Fixed,
            second: None,
            second_handle: 0,
        }
    }
}

const CLAMP_U: usize = 1;
const CLAMP_V: usize = 2;
const POINT: usize = 4;

impl State {
    /// `InvalidatePipelineCache`, after something has changed the state of OpenGL.
    pub fn forget(&mut self) {
        self.applied = None;
    }

    /// As if something had been drawn, for tests.
    pub(super) fn pretend_applied(&mut self) {
        self.applied = Some(Applied {
            descriptor: RenderPassDescriptor::default().to_bytes(),
            is_in_3d: true,
            can_cover: false,
            input: Input::Mesh,
        });
    }

    pub(super) fn is_forgotten(&self) -> bool {
        self.applied.is_none()
    }

    pub fn white(&self) -> u32 {
        self.white
    }

    /// `SetDebugFlatColor`
    pub fn set_flat(&mut self, is_flat: bool) {
        self.is_flat = is_flat;
        self.forget();
    }

    pub fn is_flat(&self) -> bool {
        self.is_flat
    }

    fn make_samplers(&mut self, gl: &dyn Gl) {
        self.samplers = gl.gen_samplers();
        // Without the finest filter, fences flicker in the distance.
        let largest = gl.get_float(names::MAX_TEXTURE_MAX_ANISOTROPY_EXT, 1.0);
        let anisotropy = if largest < 16.0 { largest } else { 16.0 };
        for (i, sampler) in self.samplers.into_iter().enumerate() {
            let is_point = i & POINT != 0;
            let (min, mag) = if is_point {
                (names::NEAREST_MIPMAP_NEAREST, names::NEAREST)
            } else {
                (names::LINEAR_MIPMAP_LINEAR, names::LINEAR)
            };
            let wrap = |clamp| if i & clamp != 0 { names::CLAMP_TO_EDGE } else { names::REPEAT };
            for (what, value) in [
                (names::TEXTURE_MIN_FILTER, min),
                (names::TEXTURE_MAG_FILTER, mag),
                (names::TEXTURE_WRAP_S, wrap(CLAMP_U)),
                (names::TEXTURE_WRAP_T, wrap(CLAMP_V)),
            ] {
                gl.sampler_parameter_i(sampler, what, value as i32);
            }
            if !is_point && anisotropy > 1.0 {
                gl.sampler_parameter_f(sampler, names::TEXTURE_MAX_ANISOTROPY_EXT, anisotropy);
            }
        }
        for unit in 0..2 {
            gl.bind_sampler(unit, self.samplers[0]);
        }
    }

    /// Unit 1 always keeps the first sampler.
    fn apply_sampler(&self, gl: &dyn Gl, mode: SamplerMode) {
        let bit = |set, bit| if set { bit } else { 0 };
        let point = bit(mode.filter == SamplerFilter::Point, POINT);
        let sampler = point | bit(mode.clamp_u, CLAMP_U) | bit(mode.clamp_v, CLAMP_V);
        gl.bind_sampler(0, self.samplers[sampler]);
    }
}

fn switch(gl: &dyn Gl, what: u32, on: bool) {
    if on {
        gl.enable(what);
    } else {
        gl.disable(what);
    }
}

pub(super) fn apply_blend(gl: &dyn Gl, mode: BlendMode) {
    let (from, to) = match mode {
        BlendMode::Opaque => return gl.disable(names::BLEND),
        BlendMode::AlphaBlend => (names::SRC_ALPHA, names::ONE_MINUS_SRC_ALPHA),
        BlendMode::Additive => (names::SRC_ALPHA, names::ONE),
        BlendMode::Shadow => (names::ZERO, names::ONE_MINUS_SRC_ALPHA),
    };
    gl.enable(names::BLEND);
    gl.blend_func_separate(from, to, names::ONE, names::ZERO);
}

/// The stencil buffer makes a shadow darken every pixel only once.
pub(super) fn apply_depth(gl: &dyn Gl, mode: DepthMode) {
    let test = if mode == DepthMode::Disabled { names::ALWAYS } else { names::LEQUAL };
    gl.enable(names::DEPTH_TEST);
    gl.depth_func(test);
    gl.depth_mask(mode == DepthMode::Normal);
    let (stencil, pass) = if mode == DepthMode::Shadow {
        (names::EQUAL, names::INCR)
    } else {
        (names::ALWAYS, names::REPLACE)
    };
    gl.enable(names::STENCIL_TEST);
    gl.stencil_func(stencil, 0, 0xff);
    gl.stencil_op(names::KEEP, names::KEEP, pass);
}

pub(super) fn apply_cull(gl: &dyn Gl, mode: CullMode) {
    let face = match mode {
        CullMode::Back => names::BACK,
        CullMode::Front => names::FRONT,
        CullMode::None => return gl.disable(names::CULL_FACE),
    };
    gl.enable(names::CULL_FACE);
    gl.cull_face(face);
}

pub(super) fn apply_front_face(gl: &dyn Gl, mode: FrontFaceMode) {
    gl.front_face(match mode {
        FrontFaceMode::Cw => names::CW,
        FrontFaceMode::Ccw => names::CCW,
    });
}

/// Moves what lies on the ground a little towards the camera. Shadows need more, and the same from
/// every direction.
fn apply_offset(gl: &dyn Gl, descriptor: &RenderPassDescriptor) {
    let units = if descriptor.shader == ShaderFamily::Shadow {
        -64.0
    } else if descriptor.surface == SurfaceMode::OnSurface {
        -1.0
    } else {
        return gl.disable(names::POLYGON_OFFSET_FILL);
    };
    gl.enable(names::POLYGON_OFFSET_FILL);
    gl.polygon_offset(-1.0, units);
}

impl Backend {
    /// The part of `InitGL` that makes the texture for what has none. It is bound from the start, so
    /// that nothing is drawn without a texture.
    pub fn make_white(&mut self) {
        let device = &mut self.device;
        self.draw.state.is_ready = true;
        let white = device.gl.gen_texture();
        self.draw.state.white = white;
        device.bind_texture(7, white);
        let (format, kind) = (names::RGBA, names::UNSIGNED_BYTE);
        let pixel = Some(&[0xff; 4][..]);
        device.gl.tex_image_2d(names::TEXTURE_2D, 0, names::RGBA8, [1, 1], format, kind, pixel);
        for filter in [names::TEXTURE_MIN_FILTER, names::TEXTURE_MAG_FILTER] {
            device.gl.tex_parameter_i(names::TEXTURE_2D, filter, names::NEAREST as i32);
        }
        self.bind_white();
        self.device.activate_unit(0);
    }

    /// Binds it to both units that draws use.
    pub fn bind_white(&mut self) {
        for unit in 0..2 {
            self.device.bind_texture(unit, self.draw.state.white);
        }
    }

    pub fn delete_white(&mut self) {
        let white = std::mem::take(&mut self.draw.state.white);
        if white != 0 {
            self.device.bindings.texture_deleted(white);
            self.device.gl.delete_texture(white);
        }
    }

    /// The part of `Init3DState` before the shaders. `window` is its size in pixels.
    pub fn start_state(&mut self, window: [i32; 2]) {
        let Self { device, draw, buffers, .. } = self;
        let gl = &*device.gl;
        let [width, height] = buffers.target.size(window);
        gl.viewport(0, 0, width, height);
        if gl.has_clip_control() {
            // Depth from 0 to 1, like Direct3D, for which the matrices are made.
            gl.clip_control(names::LOWER_LEFT, names::ZERO_TO_ONE);
        } else {
            let text = "GL33: GL_ARB_clip_control not available — depth precision will be reduced";
            device.log(Level::Warning, format_args!("{text}"));
        }
        draw.pass.clear_bias();
        draw.state.forget();
        apply_depth(gl, DepthMode::Normal);
        apply_blend(gl, BlendMode::AlphaBlend);
        apply_cull(gl, CullMode::Back);
        apply_front_face(gl, FrontFaceMode::Cw);
        draw.state.make_samplers(gl);
    }

    /// `DestroySamplerStates`
    pub fn delete_samplers(&mut self) {
        self.device.gl.delete_samplers(&self.draw.state.samplers);
        self.draw.state.samplers = [0; 8];
    }

    /// `GetAlphaToCoverage`
    pub fn can_cover(&self) -> bool {
        self.draw.state.wants_coverage && self.buffers.target.is_antialiased()
    }

    /// `ApplyGammaPass`. `window` is its size in pixels.
    pub fn apply_gamma(&mut self, gamma: f32, window: [i32; 2]) {
        let Self { device, draw, shaders, .. } = self;
        if draw.state.is_ready && shaders.apply_gamma(device, gamma, window, draw.state.samplers[0])
        {
            draw.state.forget();
        }
    }

    /// `GetGLViewport`
    pub fn viewport(&self) -> Option<[i32; 4]> {
        self.draw.state.is_ready.then(|| self.device.gl.get_integers(names::VIEWPORT))
    }

    pub(super) fn select_vertex_shader(&mut self, shader: VertexShader, settings: &Settings) {
        let array = match shader {
            VertexShader::Screen => self.draw.buffers.screen_array,
            VertexShader::Transform | VertexShader::Shadow => self.draw.buffers.mesh_array,
        };
        self.shaders.select_vertex_shader(&mut self.device, shader, array, settings.sun);
    }

    pub(super) fn set_tex_gen(&mut self, mode: TexGen, settings: &Settings) {
        self.draw.state.tex_gen = mode;
        self.shaders.constants.set_tex_gen(&*self.device.gl, mode, settings.time);
    }

    fn set_alpha_test(&mut self, descriptor: &RenderPassDescriptor, covers: bool) {
        let on = |on| if on { 1.0 } else { 0.0 };
        let is_tested = matches!(descriptor.alpha, AlphaMode::Test | AlphaMode::TestAndBlend);
        let gl = &*self.device.gl;
        let state = &mut self.draw.state;
        let limit = f32::from(descriptor.alpha_ref) / 255.0;
        let values = [limit, on(is_tested), on(covers), on(state.is_flat)];
        self.shaders.constants.set_pixel(gl, pixel_slot::ALPHA_REF, &values);
        if covers != state.has_coverage {
            switch(gl, names::SAMPLE_ALPHA_TO_COVERAGE, covers);
            state.has_coverage = covers;
        }
    }
}

/// The shaders for a draw, and which second texture it has. A picture keeps the vertex shader that
/// is selected.
fn shaders_for(
    family: ShaderFamily,
    input: Input,
) -> (Option<VertexShader>, PixelShader, Option<SecondTexture>) {
    let is_mesh = input == Input::Mesh;
    let transform = is_mesh.then_some(VertexShader::Transform);
    match family {
        ShaderFamily::Normal => (transform, PixelShader::Normal, None),
        ShaderFamily::Water => (transform, PixelShader::Water, Some(SecondTexture::Detail)),
        ShaderFamily::Detail => (transform, PixelShader::Detail, Some(SecondTexture::Detail)),
        ShaderFamily::Grass => (transform, PixelShader::Grass, Some(SecondTexture::Grass)),
        ShaderFamily::Flat => (Some(VertexShader::Screen), PixelShader::Flat, None),
        ShaderFamily::Shadow => {
            let shader = if is_mesh { VertexShader::Shadow } else { VertexShader::Screen };
            (Some(shader), PixelShader::Shadow, None)
        }
    }
}

/// Sets everything that a draw needs, unless it is set already.
fn apply_pipeline(
    host: &mut impl Host,
    descriptor: RenderPassDescriptor,
    input: Input,
    settings: &Settings,
) {
    let backend = host.backend();
    let can_cover = backend.can_cover();
    let Backend { device, draw, shaders, .. } = &mut *backend;
    if !draw.state.is_ready {
        return;
    }
    let bytes = descriptor.to_bytes();
    let applied = Applied { descriptor: bytes, is_in_3d: draw.pass.is_in_3d(), can_cover, input };
    if draw.state.applied == Some(applied) {
        return;
    }
    if draw.state.valid != bytes {
        match validate_render_pass_descriptor(&descriptor) {
            Ok(()) => draw.state.valid = bytes,
            Err(error) => {
                let text = format_args!("GL33: descriptor invariant violated: {error}");
                device.log(Level::Debug, text);
            }
        }
    }
    let gl = &*device.gl;
    draw.state.apply_sampler(gl, descriptor.sampler);
    apply_depth(gl, descriptor.depth);
    apply_blend(gl, descriptor.blend);
    let fog = &mut draw.pass.frame.fog;
    fog[2] = if descriptor.fog == FogMode::Enabled { 1.0 } else { 0.0 };
    shaders.constants.set_fog(gl, fog);
    // Not for what is blended: there the test only leaves out what cannot be seen at all, and glass
    // would become opaque.
    let covers = descriptor.alpha == AlphaMode::Test
        && descriptor.blend == BlendMode::Opaque
        && input == Input::Mesh
        && can_cover;
    backend.set_alpha_test(&descriptor, covers);
    let tex_gen = match descriptor.tex_gen {
        TexGenMode::None => TexGen::None,
        TexGenMode::Fixed => TexGen::Fixed,
        TexGenMode::Water => TexGen::Water,
        TexGenMode::Detail => TexGen::Detail,
        TexGenMode::Grass => TexGen::Grass,
    };
    if tex_gen != backend.draw.state.tex_gen {
        backend.set_tex_gen(tex_gen, settings);
    }
    let (vertex_shader, pixel_shader, second) = shaders_for(descriptor.shader, input);
    if let Some(shader) = vertex_shader {
        backend.select_vertex_shader(shader, settings);
    }
    backend.shaders.select_pixel_shader(&backend.device, pixel_shader, settings.sun);
    set_second_texture(host, second);

    let Backend { device, draw, .. } = host.backend();
    let gl = &*device.gl;
    apply_offset(gl, &descriptor);
    apply_cull(gl, descriptor.cull);
    apply_front_face(gl, descriptor.front_face);
    draw.state.applied = Some(applied);
}

/// `SetMultiTexturing`
fn set_second_texture(host: &mut impl Host, second: Option<SecondTexture>) {
    let state = &mut host.backend().draw.state;
    if state.second == second {
        return;
    }
    state.second = second;
    let texture = second.and_then(|kind| host.second_texture(kind));
    let Backend { device, draw, textures, .. } = host.backend();
    let handle = match texture.map_or(0, |texture| textures.handle(texture)) {
        0 => draw.state.white,
        handle => handle,
    };
    device.bind_texture(1, handle);
    device.activate_unit(0);
    draw.state.second_handle = handle;
}

/// `SetTexture`
fn set_texture(host: &mut impl Host, texture: Option<TextureId>, flags: Flags) {
    let Backend { device, draw, textures, .. } = host.backend();
    let handle = texture.map_or(draw.state.white, |texture| textures.handle(texture));
    draw.record.next.texture = handle;
    device.bind_texture(0, handle);
    let second = if texture.is_none() {
        None
    } else if flags.has(Flags::GRASS_TEXTURE) {
        Some(SecondTexture::Grass)
    } else if flags.has(Flags::DETAIL_TEXTURE) {
        Some(SecondTexture::Detail)
    } else if flags.has(Flags::SPECULAR_TEXTURE) {
        Some(SecondTexture::Specular)
    } else {
        None
    };
    set_second_texture(host, second);
}

/// `ApplyPassState`
pub(super) fn apply(
    host: &mut impl Host,
    texture: Option<TextureId>,
    spec: LegacySpec,
    input: Input,
) {
    let settings = host.settings();
    let context = BuildContext {
        is_in_3d_pass: input == Input::Mesh,
        is_multitexturing: settings.is_multitexturing,
        shadow_alpha_ref: settings.shadow_alpha_ref,
        pass_kind_hint: settings.pass_kind_hint,
    };
    let descriptor = build_render_pass_descriptor(spec, &context);
    apply_pipeline(host, descriptor, input, &settings);
    let Backend { device, textures, .. } = host.backend();
    let handle = texture.map_or(0, |texture| textures.handle(texture));
    if !device.bindings.is_texture_bound(0, handle) {
        set_texture(host, texture, spec.backend);
    }
}

/// `PrepareTriangleTL`: the state for a part of a mesh.
pub fn prepare_section(host: &mut impl Host, texture: Option<TextureId>, spec: LegacySpec) {
    apply(host, texture, spec, Input::Mesh);
}
