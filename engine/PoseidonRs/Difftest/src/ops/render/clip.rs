use std::path::Path;

use poseidon_render::clip_2d::*;
use poseidon_render::color::PackedColor;
use poseidon_render::matrix::*;

use super::{computed, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const CLIP: Op = Op { name: "render_clip", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(24, 40, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    if script.choice(3) == 0 {
        matrices(script, out);
    } else {
        polygon(script, out);
    }
}

fn polygon(script: &mut Script, out: &mut Dump) {
    let [x, y] = script.floats(0.0, 100.0);
    let [w, h] = script.floats(0.0, 100.0);
    let rect = Rect2d { x, y, w, h };
    let mut vertices: Vec<_> = (0..1 + script.choice(8))
        .map(|_| {
            let [x, y] = script.floats(-50.0, 250.0);
            let [z, w, u, v] = script.floats(-1.0, 2.0);
            Vertex2d { x, y, z, w, u, v, color: PackedColor(script.bits()) }
        })
        .collect();
    // One after another, as the game does it.
    let mut clipped = Vec::new();
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        clip_2d(&rect, edge, &vertices, &mut clipped);
        std::mem::swap(&mut vertices, &mut clipped);
        out.int("vertices", vertices.len() as u32);
        for vertex in &vertices {
            let Vertex2d { x, y, z, w, u, v, color } = *vertex;
            computed(out, "vertex", &[x, y, z, w, u, v]);
            out.int("color", color.0);
        }
        if vertices.is_empty() {
            break;
        }
    }
}

fn matrices(script: &mut Script, out: &mut Dump) {
    let matrix: Transform = std::array::from_fn(|_| script.floats(-2.0, 2.0));
    out.floats("matrix", &convert_matrix(&matrix).concat());
    out.floats("transposed", &convert_matrix_transposed(&matrix).concat());
    let z_bias = script.float(-1.0, 1000.0);
    // All three have to be true.
    let [tl, has_w_buffer, is_w_buffer] = std::array::from_fn(|_| script.choice(5) != 0);
    let w_buffer = tl && has_w_buffer && is_w_buffer;
    computed(out, "projection", &convert_projection_matrix(&matrix, z_bias, w_buffer).concat());
}
