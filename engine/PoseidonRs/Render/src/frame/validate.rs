use std::ffi::CStr;

use super::*;
use crate::number::format_general;
use crate::pass::{validate_render_pass_descriptor, CullMode, PassKind, SurfaceMode};

/// A rule that a frame breaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// The number of the rule in the documentation. Ends with a null, because C++ keeps the pointer.
    pub rule: &'static CStr,
    /// Bytes, because it can contain a message of the graphics driver.
    pub detail: Vec<u8>,
}

impl Violation {
    pub(super) fn new(rule: &'static CStr, detail: impl Into<Vec<u8>>) -> Self {
        Self { rule, detail: detail.into() }
    }
}

/// Finds everything that is wrong with a frame, without looking at the graphics card.
pub fn validate_frame(frame: &Frame) -> Vec<Violation> {
    let mut violations: Vec<_> = draws(frame).filter_map(inconsistent_descriptor).collect();
    violations.extend(draws(frame).filter_map(not_in_the_cockpit));
    violations.extend(draws(frame).filter_map(flickers_on_a_surface));
    violations.extend(wrong_order(frame));
    violations.extend(new_errors(frame));
    violations.extend(empty_viewport(&frame.camera));
    violations.extend(stretched_world(&frame.camera));
    violations
}

/// A draw with the pass it is in and the numbers of both.
struct Placed<'a> {
    pass_number: usize,
    pass: &'a Pass<'a>,
    number: usize,
    descriptor: &'a RenderPassDescriptor,
}

fn draws<'a>(frame: &'a Frame) -> impl Iterator<Item = Placed<'a>> {
    frame.passes.iter().enumerate().flat_map(|(pass_number, pass)| {
        pass.draws.iter().enumerate().map(move |(number, draw)| Placed {
            pass_number,
            pass,
            number,
            descriptor: &draw.descriptor,
        })
    })
}

fn inconsistent_descriptor(draw: Placed) -> Option<Violation> {
    let error = validate_render_pass_descriptor(draw.descriptor).err()?;
    let detail = format!("pass[{}].draw[{}]: {error}", draw.pass_number, draw.number);
    Some(Violation::new(c"I-06", detail))
}

fn not_in_the_cockpit(draw: Placed) -> Option<Violation> {
    let kind = draw.descriptor.pass;
    let is_cockpit = matches!(
        kind,
        PassKind::CockpitOpaque | PassKind::CockpitCutout | PassKind::CockpitTransparent
    );
    (draw.pass.kind == FramePassKind::Cockpit && !is_cockpit).then(|| {
        let detail = format!(
            "pass[{}] is Cockpit but draw[{}] descriptor.pass={}",
            draw.pass_number, draw.number, kind as u8
        );
        Violation::new(c"I-08", detail)
    })
}

/// What lies on the terrain is either moved a little towards the camera or has no back.
fn flickers_on_a_surface(draw: Placed) -> Option<Violation> {
    let descriptor = draw.descriptor;
    let flickers = descriptor.surface == SurfaceMode::OnSurface
        && descriptor.pass != PassKind::SurfaceOverlay
        && descriptor.cull == CullMode::None;
    flickers.then(|| {
        let detail = format!(
            "pass[{}].draw[{}]: OnSurface with no polygon-offset and no backface cull",
            draw.pass_number, draw.number
        );
        Violation::new(c"I-09", detail)
    })
}

fn wrong_order<'a>(frame: &'a Frame) -> impl Iterator<Item = Violation> + 'a {
    let kinds = frame.passes.iter().map(|pass| pass.kind as u8);
    kinds.clone().zip(kinds.skip(1)).enumerate().filter(|(_, (before, kind))| kind < before).map(
        |(i, (before, kind))| {
            // The kinds are numbered in the right order, so C++ writes the same number twice.
            let detail = format!(
                "pass[{}] kind={kind} out of canonical order (rank={kind} after {before})",
                i + 1
            );
            Violation::new(c"I-PassOrder", detail)
        },
    )
}

fn new_errors(frame: &Frame) -> Option<Violation> {
    if frame.new_debug_errors == 0 {
        return None;
    }
    let mut detail =
        format!("{} new HIGH-severity GL error(s) this frame", frame.new_debug_errors).into_bytes();
    if !frame.last_debug_message.is_empty() {
        detail.extend(b"; last: ");
        detail.extend(frame.last_debug_message);
    }
    Some(Violation::new(c"I-20", detail))
}

fn empty_viewport(camera: &CameraView) -> Option<Violation> {
    let Viewport { width, height, .. } = camera.viewport;
    (width <= 0 || height <= 0)
        .then(|| Violation::new(c"I-24", format!("viewport is {width}x{height}")))
}

/// If the world only fills a part of the viewport, its shape has to fit the field of view. The whole
/// viewport need not: very wide ones show less than they could.
fn stretched_world(camera: &CameraView) -> Option<Violation> {
    let width = (camera.world_right - camera.world_left) * camera.viewport.width as f32;
    let height = (camera.world_bottom - camera.world_top) * camera.viewport.height as f32;
    let is_cropped = camera.world_left > 0.0
        || camera.world_top > 0.0
        || camera.world_right < 1.0
        || camera.world_bottom < 1.0;
    let (x_scale, y_scale) = (camera.projection[0][0], camera.projection[1][1]);
    // Numbers that are NaN are not caught here, but they are below.
    if !is_cropped || [width, height, x_scale, y_scale].iter().any(|&value| value <= 0.0) {
        return None;
    }
    let view = y_scale / x_scale;
    let rect = width / height;
    let ratio = view / rect;
    (ratio < 0.98 || ratio > 1.02).then(|| {
        let detail = format!(
            "world rect aspect {} vs FOV aspect {} (cropped world must not stretch)",
            format_general(rect),
            format_general(view)
        );
        Violation::new(c"I-34", detail)
    })
}
