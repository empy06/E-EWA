use std::path::Path;

use poseidon_render::frame::*;
use poseidon_render::matrix::GfxMatrix;

use super::pass::descriptor;
use super::{computed, ints, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const FRAME: Op = Op { name: "render_frame", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(24, 25, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(5) {
        0 | 1 => scene(script, out),
        2 | 3 => frame(script, out),
        _ => checks(script, out),
    }
}

/// Numbers that are only copied, in places that show if they end up in another one.
fn matrix(first: f32) -> GfxMatrix {
    let mut matrix = [0, 1, 2, 3].map(|row| [0, 1, 2, 3].map(|column| (4 * row + column) as f32));
    matrix[0][0] = first;
    matrix
}

fn camera(script: &mut Script) -> CameraView {
    let view = matrix(script.float(-1.0, 1.0));
    let mut camera = CameraView { view, ..Default::default() };
    let viewport = &mut camera.viewport;
    (viewport.x, viewport.y) = (script.int(0, 100), script.int(0, 100));
    (viewport.width, viewport.height) = (script.int(-50, 3000), script.int(-50, 2000));
    (camera.near_plane, camera.far_plane) = (script.float(0.0, 1.0), script.float(1.0, 1000.0));
    if script.flag() {
        (camera.world_left, camera.world_top) = (script.float(0.0, 0.5), script.float(0.0, 0.5));
        (camera.world_right, camera.world_bottom) =
            (script.float(0.4, 1.0), script.float(0.4, 1.0));
    }
    camera.projection = matrix(script.float(-0.1, 2.0));
    camera.projection[1][1] = if script.flag() {
        script.float(-0.1, 2.0)
    } else {
        // Close to what fits, which has to be within two percent.
        let width = (camera.world_right - camera.world_left) * camera.viewport.width as f32;
        let height = (camera.world_bottom - camera.world_top) * camera.viewport.height as f32;
        width / height * camera.projection[0][0] * script.float(0.95, 1.05)
    };
    camera
}

fn draws(script: &mut Script) -> Vec<Draw> {
    let count = [0, 0, 1, 2, 3][script.choice(5)];
    let buffer = |script: &mut Script| BufferHandle {
        id: script.bits(),
        usage: BufferUsage::VALUES[script.choice(2)],
    };
    let mut draw = |_| Draw {
        descriptor: descriptor(script),
        world: matrix(script.float(-1.0, 1.0)),
        mesh: MeshHandle { vao: script.bits(), vbo: buffer(script), ibo: buffer(script) },
        index_begin: script.int(0, 1000),
        index_count: script.int(0, 1000),
        textures: [script.bits(), 1, 2, script.bits()],
    };
    (0..count).map(&mut draw).collect()
}

fn message(script: &mut Script) -> &'static [u8] {
    [b"".as_slice(), b"bad", b"with\0null and \xff"][script.choice(3)]
}

fn scene(script: &mut Script, out: &mut Dump) {
    let camera = camera(script);
    let sun_matrix = matrix(script.float(-1.0, 1.0));
    let sun_enabled = script.flag();
    let [fog_start, fog_end] = script.floats(0.0, 1000.0);
    let fog_color_rgba = script.bits();
    let flags = SceneFlags {
        shadows_enabled: script.flag(),
        in_first_person_view: script.flag(),
        hud_enabled: script.flag(),
    };
    let errors: [_; 2] = std::array::from_fn(|_| script.int(0, 5) as u32);
    let last_debug_message = message(script);
    // Often there is nothing at all.
    let is_empty = script.choice(6) == 0;
    let lists: [_; 9] = std::array::from_fn(|_| match is_empty {
        true => Vec::new(),
        false => draws(script),
    });
    let frame = build_frame(&SceneInputs {
        camera,
        sun_matrix,
        sun_enabled,
        fog_start,
        fog_end,
        fog_color_rgba,
        flags,
        current_debug_error_count: errors[0],
        last_observed_debug_error_count: errors[1],
        last_debug_message,
        shadow_draws: &lists[0],
        sky_draws: &lists[1],
        world_opaque_draws: &lists[2],
        world_cutout_draws: &lists[3],
        surface_overlay_draws: &lists[4],
        water_draws: &lists[5],
        world_transparent_draws: &lists[6],
        cockpit_draws: &lists[7],
        hud_draws: &lists[8],
    });
    let camera = &frame.camera;
    out.floats("view", &camera.view.concat());
    // One of its numbers was computed.
    computed(out, "projection", &camera.projection.concat());
    let Viewport { x, y, width, height } = camera.viewport;
    ints(out, "viewport", [x, y, width, height]);
    let rect = [camera.world_left, camera.world_top, camera.world_right, camera.world_bottom];
    out.floats("world", &rect);
    out.floats("near and far", &[camera.near_plane, camera.far_plane]);
    out.floats("sun", &frame.sun_matrix.concat());
    out.int("sun", frame.sun_enabled);
    out.floats("fog", &[frame.fog_start, frame.fog_end]);
    out.int("fog", frame.fog_color_rgba);
    out.int("errors", frame.new_debug_errors);
    out.text("message", frame.last_debug_message);
    dump_frame(&frame, out);
}

/// A frame that `build_frame` would not make.
fn frame(script: &mut Script, out: &mut Dump) {
    let camera = camera(script);
    let new_debug_errors = script.int(0, 1) as u32;
    let last_debug_message = message(script);
    let kinds: Vec<_> = (0..script.choice(5)).map(|_| (script.choice(10), draws(script))).collect();
    let passes = kinds
        .iter()
        .map(|(kind, draws)| Pass { kind: FramePassKind::VALUES[*kind], clear: false, draws })
        .collect();
    let frame =
        Frame { camera, passes, new_debug_errors, last_debug_message, ..Default::default() };
    dump_frame(&frame, out);
}

fn dump_frame(frame: &Frame, out: &mut Dump) {
    for pass in &frame.passes {
        out.text("pass", pass.kind.name().as_bytes());
        // C++ has a flag for each of colours, depth and stencil.
        ints(out, "clear", [pass.clear; 3]);
        for draw in pass.draws {
            out.text("descriptor", &draw.descriptor.to_bytes());
            out.floats("world", &draw.world.concat());
            let MeshHandle { vao, vbo, ibo } = draw.mesh;
            ints(out, "mesh", [vao, vbo.id, vbo.usage as u32, ibo.id, ibo.usage as u32]);
            ints(out, "index", [draw.index_begin, draw.index_count]);
            ints(out, "texture", draw.textures);
        }
    }
    let stats = frame.stats();
    let stats = [stats.pass_count, stats.draw_count, stats.max_draws_in_pass];
    ints(out, "stats", stats.map(|count| count as u32));
    validate_frame(frame).iter().for_each(|violation| dump_violation(violation, out));
}

fn dump_violation(violation: &Violation, out: &mut Dump) {
    out.text("rule", violation.rule.to_bytes());
    out.text("detail", &violation.detail);
}

fn checks(script: &mut Script, out: &mut Dump) {
    let had_3d_content = script.flag();
    let pixel = std::array::from_fn(|_| script.choice(12) as u8);
    let black = detect_black_frame(had_3d_content, pixel, script.int(0, 20));

    let missing = detect_missing_mesh_handles(script.int(0, 100) as u32, script.int(0, 1) as u32);

    let mut numbers = [0; 8];
    for i in 0..numbers.len() {
        // The second four are close to the first, or the same.
        let same = i >= 4 && script.flag();
        let near = numbers[i % 4];
        // Halved, because a difference that does not fit in an int is undefined in C++.
        numbers[i] = if same { near } else { script.int(0, 8) / 2 };
    }
    let viewport = |i| Viewport {
        x: numbers[i],
        y: numbers[i + 1],
        width: numbers[i + 2],
        height: numbers[i + 3],
    };
    let viewport = detect_viewport_mismatch(viewport(0), viewport(4), script.int(0, 3));

    let unit = script.int(0, 7);
    let cached = script.int(0, 2) as u32;
    let bound = detect_bind_cache_divergence(unit, cached, script.int(0, 2) as u32);
    [black, missing, viewport, bound].iter().flatten().for_each(|v| dump_violation(v, out));
}
