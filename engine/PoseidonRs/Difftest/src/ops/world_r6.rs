//! Difftest op for Round 6 `poseidon-world` slices:
//! - Terrain: `Landscape.cpp` (`CalculateBump`, `SurfaceY` cell interpolation & gradient)
//! - Simulation: `Simul.cpp` (`AddFriction`, `Entity::Simulate` animated texture phase wrap)

use std::path::Path;

use poseidon_world::sim::{add_friction, advance_anim_texture_phase};
use poseidon_world::terrain::{calculate_bump, surface_y_cell};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[WORLD_R6];

pub const WORLD_R6: Op = Op { name: "world_r6", extension: "bin", seeds, prepare: no_setup, run };

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn read_u8(&mut self) -> Option<u8> {
        let &b = self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_f32(&mut self) -> Option<f32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(f32::from_bits(u32::from_le_bytes(slice.try_into().ok()?)))
    }
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_bump_seed(out: &mut Vec<Vec<u8>>, b4: [f32; 4], x: f32, z: f32, r: f32, bumpy: f32) {
    let mut buf = Vec::new();
    push_u8(&mut buf, 0);
    for v in b4 {
        push_f32(&mut buf, v);
    }
    push_f32(&mut buf, x);
    push_f32(&mut buf, z);
    push_f32(&mut buf, r);
    push_f32(&mut buf, bumpy);
    out.push(buf);
}

fn push_surface_y_seed(out: &mut Vec<Vec<u8>>, y4: [f32; 4], x_in: f32, z_in: f32, inv_grid: f32) {
    let mut buf = Vec::new();
    push_u8(&mut buf, 1);
    for v in y4 {
        push_f32(&mut buf, v);
    }
    push_f32(&mut buf, x_in);
    push_f32(&mut buf, z_in);
    push_f32(&mut buf, inv_grid);
    out.push(buf);
}

fn push_friction_seed(out: &mut Vec<Vec<u8>>, accel: [f32; 3], friction: [f32; 3]) {
    let mut buf = Vec::new();
    push_u8(&mut buf, 2);
    for v in accel {
        push_f32(&mut buf, v);
    }
    for v in friction {
        push_f32(&mut buf, v);
    }
    out.push(buf);
}

fn push_anim_phase_seed(out: &mut Vec<Vec<u8>>, phase: f32, delta_t: f32, anim_speed: f32) {
    let mut buf = Vec::new();
    push_u8(&mut buf, 3);
    push_f32(&mut buf, phase);
    push_f32(&mut buf, delta_t);
    push_f32(&mut buf, anim_speed);
    out.push(buf);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // CalculateBump seeds: uniform, zero roughness/bumpy, corners, arbitrary fractions, negative.
    push_bump_seed(&mut out, [0.5, 0.5, 0.5, 0.5], 0.3, 0.7, 0.05, 1.0);
    push_bump_seed(&mut out, [0.0, 1.0, 0.25, 0.75], 0.0, 0.0, 1.0, 1.0);
    push_bump_seed(&mut out, [0.0, 1.0, 0.25, 0.75], 1.0, 1.0, 0.05, 2.0);
    push_bump_seed(&mut out, [0.1, 0.9, 0.3, 0.6], 0.37, 0.81, 0.12, 0.75);
    push_bump_seed(&mut out, [0.0, 1.0, 1.0, 0.0], 0.5, 0.5, 0.0, 3.0);
    push_bump_seed(&mut out, [-0.5, 0.2, 0.8, 1.5], 0.4, 0.6, 0.25, -1.5);

    // SurfaceY cell seeds: flat, triangle 0, exact diagonal, triangle 1, negative heights.
    push_surface_y_seed(&mut out, [5.0, 5.0, 5.0, 5.0], 0.2, 0.2, 0.25);
    push_surface_y_seed(&mut out, [0.0, 4.0, 8.0, 100.0], 0.25, 0.5, 0.25);
    push_surface_y_seed(&mut out, [0.0, 4.0, 8.0, 100.0], 0.5, 0.5, 0.25);
    push_surface_y_seed(&mut out, [0.0, 4.0, 8.0, 20.0], 0.75, 0.75, 0.25);
    push_surface_y_seed(&mut out, [-12.5, 3.25, 7.5, -2.0], 0.3, 0.7, 0.02);
    push_surface_y_seed(&mut out, [-12.5, 3.25, 7.5, -2.0], 0.3001, 0.7, 0.02);

    // AddFriction seeds: zero accel, partial damping, sign-flip clamp, same-sign add.
    push_friction_seed(&mut out, [0.0, 0.0, 0.0], [1.0, -2.0, 0.0]);
    push_friction_seed(&mut out, [5.0, -5.0, 3.0], [-2.0, 2.0, -3.0]);
    push_friction_seed(&mut out, [2.0, -2.0, 0.5], [-5.0, 5.0, -1.0]);
    push_friction_seed(&mut out, [2.0, -2.0, -0.5], [3.0, -3.0, -1.0]);

    // Animated texture phase wrap seeds: no wrap, exact 1.0, multi-wrap, negative, zero speed.
    push_anim_phase_seed(&mut out, 0.0, 0.0, 1.0);
    push_anim_phase_seed(&mut out, 0.25, 0.5, 1.0);
    push_anim_phase_seed(&mut out, 0.5, 0.5, 1.0);
    push_anim_phase_seed(&mut out, 0.25, 3.5, 1.0);
    push_anim_phase_seed(&mut out, 0.1, 0.3, 12.7);
    push_anim_phase_seed(&mut out, 0.25, -0.5, 1.0);
    push_anim_phase_seed(&mut out, 2.5, 1.0, 0.0);

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_bump(&mut cur, out),
        1 => run_surface_y(&mut cur, out),
        2 => run_friction(&mut cur, out),
        3 => run_anim_phase(&mut cur, out),
        _ => {}
    }
}

fn run_bump(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(b00),
        Some(b01),
        Some(b10),
        Some(b11),
        Some(x_frac),
        Some(z_frac),
        Some(roughness),
        Some(bumpy),
    ) = (
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
    )
    else {
        return;
    };
    let bump = calculate_bump(b00, b01, b10, b11, x_frac, z_frac, roughness, bumpy);
    out.int("bump_bits", i64::from(bump.to_bits()));
}

fn run_surface_y(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(y00), Some(y01), Some(y10), Some(y11), Some(x_in), Some(z_in), Some(inv_grid)) = (
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
    ) else {
        return;
    };
    let r = surface_y_cell(y00, y01, y10, y11, x_in, z_in, inv_grid);
    out.int("y_bits", i64::from(r.y.to_bits()));
    out.int("dx_bits", i64::from(r.dx.to_bits()));
    out.int("dy_bits", i64::from(r.dy.to_bits()));
}

fn run_friction(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(ax), Some(ay), Some(az), Some(fx), Some(fy), Some(fz)) = (
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
    ) else {
        return;
    };
    let r = add_friction([ax, ay, az], [fx, fy, fz]);
    out.int("rx_bits", i64::from(r[0].to_bits()));
    out.int("ry_bits", i64::from(r[1].to_bits()));
    out.int("rz_bits", i64::from(r[2].to_bits()));
}

fn run_anim_phase(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(phase), Some(delta_t), Some(anim_speed)) =
        (cur.read_f32(), cur.read_f32(), cur.read_f32())
    else {
        return;
    };
    // Guard against huge/non-finite inputs spinning in the `while phase >= 1.0` loop.
    let next = phase + delta_t * anim_speed;
    if !next.is_finite() || next > 50.0_f32 || next < -1.0e6_f32 {
        return;
    }
    let res = advance_anim_texture_phase(phase, delta_t, anim_speed);
    out.int("phase_bits", i64::from(res.to_bits()));
}
