//! A frame as a value: what is drawn, in which order, and checks of that. These are the headers and
//! `BuildFrame.cpp`, `ValidateFrame.cpp` and `RuntimeChecks.cpp` of
//! `engine/Poseidon/Graphics/Rendering/Frame`.
//!
//! Left out: `SceneExtractor` and `WorldFrameObserver`, which read the scene and the engine.

mod buffer;
mod build;
mod checks;
mod coordinates;
mod fan;
mod texture;
mod validate;

use crate::pass::byte_enum;
use crate::pass::RenderPassDescriptor;

pub use buffer::{BufferHandle, BufferUsage, MapFlags, MeshHandle};
pub use build::{build_frame, SceneFlags, SceneInputs};
pub use checks::{
    detect_bind_cache_divergence, detect_black_frame, detect_missing_mesh_handles,
    detect_viewport_mismatch,
};
pub use coordinates::{
    winding_2d, Handedness, PixelCentre, WindingOrder, FRONT_FACE_WINDING, PIXEL_CENTRE,
    VIEW_SPACE_HANDEDNESS,
};
pub use fan::{append_fan_indices, fan_index_count, fan_triangle_count};
pub use texture::{max_mip_count, mip_dim, PixelFormat, TextureDesc, TextureDescError};
pub use validate::{validate_frame, Violation};

/// Rows of a matrix as the graphics card gets it.
pub type GfxMatrix = [[f32; 4]; 4];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Viewport {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraView {
    pub view: GfxMatrix,
    pub projection: GfxMatrix,
    pub viewport: Viewport,
    pub near_plane: f32,
    pub far_plane: f32,
    /// The part of the viewport the world is drawn into, from 0 to 1.
    pub world_left: f32,
    pub world_top: f32,
    pub world_right: f32,
    pub world_bottom: f32,
}

impl Default for CameraView {
    fn default() -> Self {
        Self {
            view: GfxMatrix::default(),
            projection: GfxMatrix::default(),
            viewport: Viewport::default(),
            near_plane: 0.07,
            far_plane: 1000.0,
            world_left: 0.0,
            world_top: 0.0,
            world_right: 1.0,
            world_bottom: 1.0,
        }
    }
}

/// `Draw` and `SceneDraw`, which are the same.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Draw {
    pub descriptor: RenderPassDescriptor,
    /// Relative to the camera.
    pub world: GfxMatrix,
    pub mesh: MeshHandle,
    pub index_begin: i32,
    pub index_count: i32,
    pub textures: [u32; 4],
}

impl Draw {
    /// `ComputeIndexByteOffset`: where an index is in its buffer.
    pub const fn index_byte_offset(first_index: i32, index_size: usize) -> isize {
        // DIVERGENCE: undefined in C++ if it does not fit. This wraps.
        (first_index as isize).wrapping_mul(index_size as isize)
    }
}

byte_enum! {
    /// In the order in which they are drawn.
    FramePassKind {
        /// Marks what is in shadow; `ShadowDarken` makes it darker.
        ShadowAccum,
        ShadowDarken,
        Sky,
        WorldOpaque,
        WorldCutout,
        SurfaceOverlay,
        Water,
        WorldTransparent,
        Cockpit,
        ScreenSpace,
    }
}

impl FramePassKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::ShadowAccum => "ShadowAccum",
            Self::ShadowDarken => "ShadowDarken",
            Self::Sky => "Sky",
            Self::WorldOpaque => "WorldOpaque",
            Self::WorldCutout => "WorldCutout",
            Self::SurfaceOverlay => "SurfaceOverlay",
            Self::Water => "Water",
            Self::WorldTransparent => "WorldTransparent",
            Self::Cockpit => "Cockpit",
            Self::ScreenSpace => "ScreenSpace",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass<'a> {
    pub kind: FramePassKind,
    /// Whether colours, depth and stencil are cleared first. C++ has a flag for each of them.
    pub clear: bool,
    pub draws: &'a [Draw],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame<'a> {
    pub camera: CameraView,
    pub passes: Vec<Pass<'a>>,
    pub sun_matrix: GfxMatrix,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_color_rgba: u32,
    pub sun_enabled: bool,
    /// Errors that OpenGL reported since the last frame, and the text of the last one.
    pub new_debug_errors: u32,
    pub last_debug_message: &'a [u8],
}

impl Default for Frame<'_> {
    fn default() -> Self {
        Self {
            camera: CameraView::default(),
            passes: Vec::new(),
            sun_matrix: GfxMatrix::default(),
            fog_start: 0.0,
            fog_end: 1000.0,
            fog_color_rgba: 0,
            sun_enabled: true,
            new_debug_errors: 0,
            last_debug_message: b"",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
    pub pass_count: usize,
    pub draw_count: usize,
    pub max_draws_in_pass: usize,
}

impl Frame<'_> {
    /// `CountFrameStats`.
    pub fn stats(&self) -> FrameStats {
        let draws = || self.passes.iter().map(|pass| pass.draws.len());
        FrameStats {
            pass_count: self.passes.len(),
            draw_count: draws().sum(),
            max_draws_in_pass: draws().max().unwrap_or(0),
        }
    }
}

#[cfg(test)]
mod tests;
