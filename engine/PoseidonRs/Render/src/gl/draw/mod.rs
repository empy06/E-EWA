//! What is drawn, and the state of OpenGL for it: `EngineGL33_{State,Queue,2D,DrawShared,Mesh,
//! Draw}.cpp`, `QueueGL33`, `DrawSectionTL` and `EmitDraw`, and the test patterns of
//! `EngineGL33_Lifecycle.cpp`.
//!
//! There are two ways to draw. Meshes that the graphics card transforms ([`prepare_mesh`],
//! [`prepare_section`], [`draw_section`]) are drawn at once. Everything else, pictures in 2D and
//! what the CPU has transformed, goes through queues, which collect triangles with the same texture
//! and flags, and is drawn when a queue is flushed.
//!
//! C++ keeps what needs a camera, a mesh or the line texture to call these functions, and the
//! settings of the player. Left out because nothing calls it: `PrepareDetailTex`,
//! `PrepareSingleTex*`, `StencilExclusion` and `DrawPoints` with a list of vertices; and variables
//! that nobody reads. Also left out: the lines that C++ writes to the debug log for each draw.

mod flat;
mod pass;
mod pattern;
mod queue;
mod record;
mod state;

#[cfg(test)]
mod tests;

use poseidon_core::math::Vector3;

use super::buffer::QueueBuffers;
use super::texture::TextureId;
use super::Backend;
use crate::clip_2d::Vertex2d;
use crate::matrix::GfxMatrix;
use crate::pass::PassKindHint;

pub use flat::{draw_2d, draw_decal, draw_line, draw_point, draw_poly, Flat, LineEnd};
pub use pass::{
    begin_screen_pass, end_crop, prepare_mesh, set_bias, start_passes, update_projection, Crop,
    Scene, ShadowLook,
};
pub use pattern::draw_test_pattern;
pub use queue::{
    add_vertices, close_queues, flush_queues, prepare_triangles, queue_faces, queue_fan,
    set_reorder, Picture,
};
pub use record::{draw_section, emit, Counts, DrawItem};
pub use state::{prepare_section, SecondTexture};

/// The engine in C++. It lends the backend for one step at a time, because it uses it itself while it
/// loads a texture.
pub trait Host {
    fn backend(&mut self) -> &mut Backend;
    fn settings(&mut self) -> Settings;
    /// `None` if there is no scene.
    fn scene(&mut self) -> Option<Scene>;
    fn crop(&mut self) -> Crop;
    /// Loads it if needed. `None` if the game has no such texture.
    fn second_texture(&mut self, kind: SecondTexture) -> Option<TextureId>;
    /// Counts for the display of the frame rate.
    fn count_draw(&mut self);
}

/// What the player or the game has set, at the moment.
#[derive(Clone, Copy, Debug, Default)]
pub struct Settings {
    /// Of the window in pixels.
    pub size: [i32; 2],
    pub is_multitexturing: bool,
    /// Reference value of the alpha test for shadows.
    pub shadow_alpha_ref: u8,
    pub pass_kind_hint: PassKindHint,
    /// The direction of the sun, for water. `None` if there is no scene.
    pub sun: Option<Vector3>,
    /// The clock of the game in seconds.
    pub time: f32,
}

/// The part of the backend that belongs to this module. Every `EngineGL33` starts with a new one.
#[derive(Default)]
pub struct Drawing {
    pub buffers: QueueBuffers,
    pub state: state::State,
    pub pass: pass::Pass,
    pub queues: queue::Queues,
    pub instances: Instances,
    pub record: record::Record,
    /// For cutting polygons.
    clipped: [Vec<Vertex2d>; 2],
}

/// Copies of a mesh that one draw makes.
#[derive(Default)]
pub struct Instances {
    matrices: Vec<GfxMatrix>,
    /// While it is not 0, meshes are drawn so many times.
    count: usize,
    /// Something went through a queue, which only draws it once.
    is_impure: bool,
}

/// As many as the buffer has room for.
const MAX_INSTANCES: usize = 256;

impl Backend {
    /// `InstancedRunReset`
    pub fn clear_instances(&mut self) {
        self.draw.instances.matrices.clear();
    }

    /// `InstancedRunAdd`. `false` if there are too many.
    pub fn add_instance(&mut self, world: &crate::matrix::Transform) -> bool {
        let Drawing { instances, pass, .. } = &mut self.draw;
        let fits = instances.matrices.len() < MAX_INSTANCES;
        if fits {
            instances.matrices.push(pass.seen_from_camera(world));
        }
        fits
    }

    /// `BeginInstancedRunUpload`
    pub fn begin_instances(&mut self) {
        let instances = &mut self.draw.instances;
        self.shaders.constants.set_instances(&*self.device.gl, &instances.matrices);
        instances.count = instances.matrices.len();
        instances.is_impure = false;
    }

    /// `EndInstancedRun`: whether everything was drawn for each instance.
    pub fn end_instances(&mut self) -> bool {
        self.draw.instances.count = 0;
        !self.draw.instances.is_impure
    }
}
