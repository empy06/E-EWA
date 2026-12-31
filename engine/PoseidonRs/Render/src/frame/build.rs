use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneFlags {
    pub shadows_enabled: bool,
    pub in_first_person_view: bool,
    pub hud_enabled: bool,
}

impl Default for SceneFlags {
    fn default() -> Self {
        Self { shadows_enabled: false, in_first_person_view: false, hud_enabled: true }
    }
}

/// What the scene wants to show, sorted by the kind of the draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneInputs<'a> {
    pub camera: CameraView,
    pub sun_matrix: GfxMatrix,
    pub sun_enabled: bool,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_color_rgba: u32,
    pub flags: SceneFlags,
    /// Errors that OpenGL has reported so far, and how many of them the last frame knew.
    pub current_debug_error_count: u32,
    pub last_observed_debug_error_count: u32,
    pub last_debug_message: &'a [u8],
    pub shadow_draws: &'a [Draw],
    pub sky_draws: &'a [Draw],
    pub world_opaque_draws: &'a [Draw],
    pub world_cutout_draws: &'a [Draw],
    pub surface_overlay_draws: &'a [Draw],
    pub water_draws: &'a [Draw],
    pub world_transparent_draws: &'a [Draw],
    pub cockpit_draws: &'a [Draw],
    pub hud_draws: &'a [Draw],
}

impl Default for SceneInputs<'_> {
    fn default() -> Self {
        Self {
            camera: CameraView::default(),
            sun_matrix: GfxMatrix::default(),
            sun_enabled: true,
            fog_start: 0.0,
            fog_end: 1000.0,
            fog_color_rgba: 0,
            flags: SceneFlags::default(),
            current_debug_error_count: 0,
            last_observed_debug_error_count: 0,
            last_debug_message: b"",
            shadow_draws: &[],
            sky_draws: &[],
            world_opaque_draws: &[],
            world_cutout_draws: &[],
            surface_overlay_draws: &[],
            water_draws: &[],
            world_transparent_draws: &[],
            cockpit_draws: &[],
            hud_draws: &[],
        }
    }
}

/// Orders the draws of a scene. Only kinds that have draws become passes, and the first pass
/// clears the screen. A frame without draws has a pass that only does that.
pub fn build_frame<'a>(scene: &SceneInputs<'a>) -> Frame<'a> {
    let flags = scene.flags;
    let lists = [
        (FramePassKind::ShadowAccum, scene.shadow_draws, flags.shadows_enabled),
        (FramePassKind::Sky, scene.sky_draws, true),
        (FramePassKind::WorldOpaque, scene.world_opaque_draws, true),
        (FramePassKind::WorldCutout, scene.world_cutout_draws, true),
        (FramePassKind::SurfaceOverlay, scene.surface_overlay_draws, true),
        (FramePassKind::Water, scene.water_draws, true),
        (FramePassKind::WorldTransparent, scene.world_transparent_draws, true),
        (FramePassKind::Cockpit, scene.cockpit_draws, flags.in_first_person_view),
        (FramePassKind::ScreenSpace, scene.hud_draws, flags.hud_enabled),
    ];
    let mut passes: Vec<_> = lists
        .into_iter()
        .filter(|(_, draws, enabled)| *enabled && !draws.is_empty())
        .map(|(kind, draws, _)| Pass { kind, clear: false, draws })
        .collect();
    match passes.first_mut() {
        Some(first) => first.clear = true,
        None => passes.push(Pass { kind: FramePassKind::ScreenSpace, clear: true, draws: &[] }),
    }
    Frame {
        camera: scene.camera,
        passes,
        sun_matrix: scene.sun_matrix,
        fog_start: scene.fog_start,
        fog_end: scene.fog_end,
        fog_color_rgba: scene.fog_color_rgba,
        sun_enabled: scene.sun_enabled,
        new_debug_errors: scene
            .current_debug_error_count
            .saturating_sub(scene.last_observed_debug_error_count),
        last_debug_message: scene.last_debug_message,
    }
}
