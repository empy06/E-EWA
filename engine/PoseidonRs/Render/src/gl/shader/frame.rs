//! What stays the same during a frame: the camera, the fog and the sun.

use poseidon_core::math::Vector3;

use crate::color::Color;
use crate::matrix::{convert_matrix, convert_projection_matrix, GfxMatrix, Transform};

/// `FrameState`, which C++ keeps.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameState {
    /// Only turns. The position of the camera is subtracted from everything instead.
    pub view: GfxMatrix,
    pub projection: GfxMatrix,
    /// Not used.
    pub view_projection: GfxMatrix,
    pub camera: [f32; 3],
    /// Left, top, width and height.
    pub viewport: [f32; 4],
    /// Where it starts, 1 / (end - start), and whether it is there.
    pub fog: [f32; 4],
    pub fog_color: [f32; 4],
    pub sun_direction: [f32; 4],
    pub sun_enabled: bool,
}

/// What a [`FrameState`] is made of.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// `InverseScaled` of the camera.
    pub inverse: Transform,
    /// `ProjectionNormal` of the camera.
    pub projection: Transform,
    pub camera: Vector3,
    /// In pixels.
    pub size: [i32; 2],
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_color: Color,
    pub sun_direction: Vector3,
    pub sun_enabled: bool,
}

impl FrameState {
    /// `BuildFrameState`
    pub fn new(view: &View) -> Self {
        let mut turn = convert_matrix(&view.inverse);
        turn[3] = [0.0, 0.0, 0.0, turn[3][3]];
        let (start, end) = (view.fog_start, view.fog_end);
        let fog = if end > start { 1.0 / (end - start) } else { 0.0 };
        let Vector3 { x, y, z } = view.sun_direction;
        Self {
            view: turn,
            // The bias is for engines that do not let the card do it.
            projection: convert_projection_matrix(&view.projection, 0.0, false),
            view_projection: Default::default(),
            camera: [view.camera.x, view.camera.y, view.camera.z],
            viewport: [0.0, 0.0, view.size[0] as f32, view.size[1] as f32],
            fog: [start, fog, 1.0, 0.0],
            fog_color: [view.fog_color.r, view.fog_color.g, view.fog_color.b, 1.0],
            sun_direction: [x, y, z, 0.0],
            sun_enabled: view.sun_enabled,
        }
    }
}
