//! Passes: meshes of the world are drawn in 3D passes, everything else in the screen pass, and what
//! a pass needs is set when it begins. `BeginPass` and `BeginScreenPass` of `EngineGL33_Queue.cpp`,
//! `EngineGL33_Mesh.cpp`, and the world viewport of `EngineGL33_State.cpp`.

use super::queue::flush_queues;
use super::state::{apply_cull, apply_front_face};
use super::{DrawItem, Host};
use crate::color::Color;
use crate::gl::buffer::Casters;
use crate::gl::shader::{pixel_slot, FrameState, ShadowMap, TexGen, VertexShader, View};
use crate::gl::{names, Backend, Device};
use crate::matrix::{convert_matrix, convert_projection_matrix, GfxMatrix, Transform};
use crate::number::truncate;
use crate::pass::{CullMode, FrontFaceMode, LegacySpec, Material, PassId};

/// What a 3D pass sees.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub view: View,
    /// `None` if the player has switched shadow maps off.
    pub shadows: Option<ShadowLook>,
}

/// How shadow maps look.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ShadowLook {
    /// From 0 at night to 1.
    pub sun: f32,
    /// How much light remains in shadow.
    pub darkness: f32,
    pub fade_range: f32,
    pub bias: f32,
}

/// The part of the window that shows the world.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crop {
    /// The size of the window in pixels.
    pub window: [i32; 2],
    /// From 0 to 1, like the others.
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Crop {
    fn is_everything(&self) -> bool {
        self.left <= 0.0 && self.top <= 0.0 && self.right >= 1.0 && self.bottom >= 1.0
    }

    /// Left, top, right and bottom in pixels of a target with this size.
    fn pixels(&self, [width, height]: [i32; 2]) -> [i32; 4] {
        let scale = |part: f32, size: i32| truncate(part * size as f32 + 0.5);
        [
            scale(self.left, width),
            scale(self.top, height),
            scale(self.right, width),
            scale(self.bottom, height),
        ]
    }
}

pub struct Pass {
    id: PassId,
    /// For graphics debuggers.
    has_debug_group: bool,
    is_cropped: bool,
    bias: i32,
    is_sun_enabled: bool,
    pub(super) frame: FrameState,
    /// The colour of an object as a whole. White changes nothing.
    constant_color: [f32; 4],
    /// The last shadow maps that were drawn, without [`ShadowLook`].
    shadow_map: Option<ShadowMap>,
}

const WHITE: [f32; 4] = [1.0; 4];

impl Default for Pass {
    fn default() -> Self {
        Self {
            id: PassId::ScreenSpace,
            has_debug_group: false,
            is_cropped: false,
            bias: 0,
            is_sun_enabled: false,
            frame: FrameState::default(),
            constant_color: WHITE,
            shadow_map: None,
        }
    }
}

impl Pass {
    pub fn is_in_3d(&self) -> bool {
        self.id != PassId::ScreenSpace
    }

    pub fn bias(&self) -> i32 {
        self.bias
    }

    pub(super) fn clear_bias(&mut self) {
        self.bias = 0;
    }

    pub fn camera(&self) -> [f32; 3] {
        self.frame.camera
    }

    /// The constants for pixel shaders were made anew.
    pub fn forget_constant_color(&mut self) {
        self.constant_color = WHITE;
    }

    /// Everything is lit until there are new maps.
    pub fn forget_shadow_map(&mut self) {
        self.shadow_map = None;
    }

    pub fn shadow_map(&self) -> Option<&ShadowMap> {
        self.shadow_map.as_ref()
    }

    /// Relative to the camera, so that numbers stay small.
    pub(super) fn seen_from_camera(&self, world: &Transform) -> GfxMatrix {
        let mut matrix = convert_matrix(world);
        for (to, camera) in matrix[3].iter_mut().zip(self.frame.camera) {
            *to -= camera;
        }
        matrix
    }

    fn switch_debug_group(&mut self, device: &Device, name: &str) {
        self.close_debug_group(device);
        device.push_debug_group(name);
        self.has_debug_group = true;
    }

    fn close_debug_group(&mut self, device: &Device) {
        if self.has_debug_group {
            device.gl.pop_debug_group();
            self.has_debug_group = false;
        }
    }
}

impl Device {
    /// `BeginDebugGroup`
    pub fn push_debug_group(&self, name: &str) {
        self.gl.push_debug_group(names::DEBUG_SOURCE_APPLICATION, 0, name);
    }
}

impl Backend {
    /// `ClosePassDebugGroup`, at the end of a frame.
    pub fn close_debug_group(&mut self) {
        self.draw.pass.close_debug_group(&self.device);
    }

    /// `EnableSunLight`
    pub fn enable_sun(&mut self, enable: bool) {
        let pass = &mut self.draw.pass;
        if pass.is_sun_enabled == enable {
            return;
        }
        pass.is_sun_enabled = enable;
        pass.frame.sun_enabled = enable;
        if pass.is_in_3d() {
            self.shaders.constants.set_frame(&*self.device.gl, &pass.frame);
            self.shaders.forget_material();
        }
    }

    /// `SetFogColor`
    pub fn set_fog_color(&mut self, color: Color) {
        if self.draw.state.is_ready {
            self.draw.pass.frame.fog_color = [color.r, color.g, color.b, 1.0];
            self.shaders.constants.set_fog_color(&*self.device.gl, color);
        }
    }

    /// The part of `RenderShadowDepthScene` after the textures are loaded: draws the maps that the
    /// next frames use, or no shadows if that fails. `map` has no texture yet.
    pub fn draw_shadow_maps(&mut self, map: &ShadowMap, casters: &Casters) {
        let Self { device, draw, buffers, .. } = self;
        let lights: [[f32; 16]; 4] =
            std::array::from_fn(|i| std::array::from_fn(|k| map.matrices[16 * i + k]));
        let count = usize::try_from(map.cascades).unwrap_or(0).min(lights.len());
        let shadows = &mut buffers.shadows;
        let made = shadows.draw(device, &lights[..count], map.resolution, casters);
        draw.state.forget();
        draw.pass.shadow_map = made.map(|texture| ShadowMap { texture, ..*map });
    }

    /// `ShadowMapCacheSelfTest`: whether the state is set again after shadow maps were drawn.
    pub fn test_shadow_map_cache(&mut self) -> bool {
        let old = self.draw.pass.shadow_map;
        self.draw.state.pretend_applied();

        let mut map = ShadowMap {
            texture: 0,
            resolution: 256,
            cascades: 1,
            spheres: 0,
            matrices: [0.0; 64],
            distances: [10.0, 0.0, 0.0, 0.0],
            camera_direction: [0.0, 0.0, 1.0],
            sun: 0.0,
            darkness: 0.0,
            fade_range: 0.0,
            bias: 0.0,
        };
        for i in 0..4 {
            map.matrices[5 * i] = 1.0;
        }
        let solid = [-1.0, 0.0, -1.0, 1.0, 0.0, -1.0, 0.0, 0.0, 1.0];
        self.draw_shadow_maps(&map, &Casters { solid: &solid, ..Casters::default() });

        // As in C++, a frame that had shadows goes on with the map of the test.
        let pass = &mut self.draw.pass;
        pass.shadow_map = old.map(|old| pass.shadow_map.unwrap_or(old));
        self.draw.state.is_forgotten()
    }

    fn set_constant_color(&mut self, color: [f32; 4]) {
        self.draw.pass.constant_color = color;
        self.shaders.constants.set_pixel(&*self.device.gl, pixel_slot::CONST_COLOR, &color);
    }
}

/// The part of `Init3DState` after the shaders.
pub fn start_passes(host: &mut impl Host) {
    let settings = host.settings();
    let backend = host.backend();
    let mode = if backend.draw.pass.is_in_3d() { TexGen::None } else { TexGen::Fixed };
    backend.set_tex_gen(mode, &settings);
    let pass = &mut backend.draw.pass;
    pass.is_sun_enabled = true;
    pass.id = PassId::Opaque;
    begin_screen_pass(host);
}

/// `BeginPass`: `id` is not the screen pass.
fn begin_pass(host: &mut impl Host, id: PassId) {
    let Backend { device, draw, .. } = host.backend();
    if draw.pass.is_in_3d() {
        if draw.pass.id != id {
            draw.pass.switch_debug_group(device, id.name());
        }
        draw.pass.id = id;
        return;
    }
    flush_queues(host, false);
    let settings = host.settings();
    let backend = host.backend();
    let Backend { device, draw, .. } = &mut *backend;
    draw.pass.switch_debug_group(device, id.name());
    draw.pass.id = id;
    backend.select_vertex_shader(VertexShader::Transform, &settings);
    // The state may be that of the first draw except for this shader.
    backend.draw.state.forget();
    let gl = &*backend.device.gl;
    apply_cull(gl, CullMode::Back);
    apply_front_face(gl, FrontFaceMode::Cw);
    gl.enable(names::DEPTH_TEST);
    gl.disable(names::DEPTH_CLAMP);
    gl.color_mask(true, true, true, true);
    if let Some(Scene { view, shadows }) = host.scene() {
        let Backend { device, draw, shaders, .. } = host.backend();
        draw.pass.frame = FrameState::new(&view, draw.pass.is_sun_enabled);
        draw.record.clear();
        draw.record.next = DrawItem::default();
        shaders.constants.set_frame(&*device.gl, &draw.pass.frame);
        let map = draw.pass.shadow_map.zip(shadows).map(|(map, look)| ShadowMap {
            sun: look.sun,
            darkness: look.darkness,
            fade_range: look.fade_range,
            bias: look.bias,
            ..map
        });
        shaders.constants.set_shadow_map(device, map.as_ref());
    }
    begin_crop(host);
}

/// `BeginScreenPass`: does nothing if it has begun.
pub fn begin_screen_pass(host: &mut impl Host) {
    if !host.backend().draw.pass.is_in_3d() {
        return;
    }
    flush_queues(host, false);
    end_crop(host);
    let settings = host.settings();
    let backend = host.backend();
    let Backend { device, draw, .. } = &mut *backend;
    let id = PassId::ScreenSpace;
    draw.pass.switch_debug_group(device, id.name());
    draw.pass.id = id;
    backend.set_constant_color(WHITE);
    backend.select_vertex_shader(VertexShader::Screen, &settings);
    let gl = &*backend.device.gl;
    backend.shaders.constants.set_screen_size(gl, settings.size);
    // Culling stays: without it, the two sides of flat parts flicker.
    gl.enable(names::DEPTH_CLAMP);
}

/// `ApplyWorldViewport`: draws the world into a part of the window.
fn begin_crop(host: &mut impl Host) {
    let crop = host.crop();
    let Backend { device, draw, buffers, .. } = host.backend();
    draw.pass.is_cropped = false;
    if crop.is_everything() {
        return;
    }
    let size = buffers.target.size(crop.window);
    let [left, top, right, bottom] = crop.pixels(size);
    // DIVERGENCE: undefined in C++ if it does not fit. This wraps.
    let (width, height) = (right.wrapping_sub(left), bottom.wrapping_sub(top));
    if width > 0 && height > 0 {
        // The origin of OpenGL is at the bottom.
        device.gl.viewport(left, size[1].wrapping_sub(bottom), width, height);
        draw.pass.is_cropped = true;
    }
}

/// `EndWorldViewport`: draws into the whole window again, and paints what is around the world black.
pub fn end_crop(host: &mut impl Host) {
    if !std::mem::take(&mut host.backend().draw.pass.is_cropped) {
        return;
    }
    let crop = host.crop();
    let Backend { device, buffers, .. } = host.backend();
    let gl = &*device.gl;
    let [width, height] = buffers.target.size(crop.window);
    gl.viewport(0, 0, width, height);
    let [left, top, right, bottom] = crop.pixels([width, height]);
    let (above, below) = (height.wrapping_sub(top), height.wrapping_sub(bottom));
    gl.clear_color(0.0, 0.0, 0.0, 1.0);
    gl.enable(names::SCISSOR_TEST);
    for (is_visible, [x, y, width, height]) in [
        (left > 0, [0, 0, left, height]),
        (right < width, [right, 0, width.wrapping_sub(right), height]),
        (below > 0, [0, 0, width, below]),
        (above < height, [0, above, width, height.wrapping_sub(above)]),
    ] {
        if is_visible {
            gl.scissor(x, y, width, height);
            device.clear_buffers(names::COLOR_BUFFER_BIT);
        }
    }
    gl.disable(names::SCISSOR_TEST);
}

/// `UpdateProjection`, only in a 3D pass. What is queued still gets the old one.
pub fn update_projection(host: &mut impl Host, projection: &Transform) {
    flush_queues(host, true);
    let Backend { device, draw, shaders, .. } = host.backend();
    let frame = &mut draw.pass.frame;
    // The bias is for engines that do not let the card do it.
    frame.projection = convert_projection_matrix(projection, 0.0, false);
    shaders.constants.set_projection(&*device.gl, &frame.projection);
}

/// `SetBias`. Returns whether [`update_projection`] has to follow.
pub fn set_bias(backend: &mut Backend, bias: i32) -> bool {
    let pass = &mut backend.draw.pass;
    let changes = pass.bias != bias;
    pass.bias = bias;
    changes && pass.is_in_3d()
}

/// `PrepareMeshTL`. `color` is that of the object as a whole, if it has one.
pub fn prepare_mesh(
    host: &mut impl Host,
    world: &Transform,
    spec: LegacySpec,
    color: Option<Color>,
) {
    flush_queues(host, true);
    begin_pass(host, spec.into());
    let backend = host.backend();
    backend.enable_sun(!spec.material.has(Material::DISABLE_SUN));
    let Backend { device, draw, shaders, .. } = &mut *backend;
    let world = draw.pass.seen_from_camera(world);
    draw.record.next = DrawItem { bias: draw.pass.bias, ..DrawItem::new(world, spec) };
    shaders.constants.set_world(&*device.gl, &world);
    let color = color.map_or(WHITE, |Color { r, g, b, a }| [r, g, b, a]);
    // Like `memcmp`, which tells 0 from -0.
    if color.map(f32::to_bits) != draw.pass.constant_color.map(f32::to_bits) {
        backend.set_constant_color(color);
    }
}
