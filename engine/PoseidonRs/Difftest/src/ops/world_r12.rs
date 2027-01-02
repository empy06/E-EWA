//! Difftest op for Round 12 `poseidon-world` slices:
//! - Entities: `Parachute.cpp` (`parachute_body_friction`)
//! - Entities: `SeaGull.cpp` (`seagull_body_friction`, `seagull_wing_up_force`)

use std::path::Path;

use poseidon_world::entities::{
    parachute_body_friction, seagull_body_friction, seagull_wing_up_force,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[WORLD_R12];

pub const WORLD_R12: Op = Op { name: "world_r12", extension: "bin", seeds, prepare: no_setup, run };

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

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32_hex(out: &mut Dump, key: &str, v: f32) {
    let bits = if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() };
    out.text(key, format!("0x{bits:08x}").as_bytes());
}

fn push_parachute(out: &mut Vec<Vec<u8>>, speed: [f32; 3], open: f32) {
    let mut b = Vec::new();
    b.push(0);
    for v in speed {
        push_f32(&mut b, v);
    }
    push_f32(&mut b, open);
    out.push(b);
}

fn push_seagull_friction(out: &mut Vec<Vec<u8>>, o_speed: [f32; 3]) {
    let mut b = Vec::new();
    b.push(1);
    for v in o_speed {
        push_f32(&mut b, v);
    }
    out.push(b);
}

fn push_seagull_wing(out: &mut Vec<Vec<u8>>, o_speed: [f32; 3], coef: f32, wing_dive: f32) {
    let mut b = Vec::new();
    b.push(2);
    for v in o_speed {
        push_f32(&mut b, v);
    }
    push_f32(&mut b, coef);
    push_f32(&mut b, wing_dive);
    out.push(b);
}

struct Rng(u64);

impl Rng {
    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 32) as u32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        let t = (self.next_u32() as f64) / (u32::MAX as f64);
        (f64::from(lo) + (f64::from(hi) - f64::from(lo)) * t) as f32
    }
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    let mut rng = Rng(0x5eed_0012_cafe_babe);

    // Tag 0: parachute_body_friction
    push_parachute(&mut out, [0.0, 0.0, 0.0], 0.0);
    push_parachute(&mut out, [1.0, 2.0, -3.0], 1.0);
    push_parachute(&mut out, [-2.5, -10.25, 4.75], 0.5);
    push_parachute(&mut out, [1e-10, -1e-10, 1e-20], 0.1);
    push_parachute(&mut out, [1e6, -1e6, 1e6], 0.99);
    push_parachute(&mut out, [f32::NAN, 1.0, 2.0], 0.5);
    push_parachute(&mut out, [1.0, 2.0, 3.0], f32::NAN);
    push_parachute(&mut out, [-0.0, 0.0, -0.0], 0.25);
    for _ in 0..8 {
        push_parachute(
            &mut out,
            [rng.range(-50.0, 50.0), rng.range(-50.0, 50.0), rng.range(-50.0, 50.0)],
            rng.range(0.0, 1.0),
        );
    }

    // Tag 1: seagull_body_friction
    push_seagull_friction(&mut out, [0.0, 0.0, 0.0]);
    push_seagull_friction(&mut out, [1.0, 2.0, 3.0]);
    push_seagull_friction(&mut out, [-1.0, -2.0, -3.0]);
    push_seagull_friction(&mut out, [1e-20, -1e-20, 1e-30]);
    push_seagull_friction(&mut out, [1e6, -1e6, 1e6]);
    push_seagull_friction(&mut out, [f32::NAN, 1.0, 0.0]);
    push_seagull_friction(&mut out, [-0.0, 0.0, -0.0]);
    for _ in 0..8 {
        push_seagull_friction(
            &mut out,
            [rng.range(-100.0, 100.0), rng.range(-100.0, 100.0), rng.range(-100.0, 100.0)],
        );
    }

    // Tag 2: seagull_wing_up_force
    push_seagull_wing(&mut out, [0.0, 0.0, 0.0], 0.0, 0.0);
    push_seagull_wing(&mut out, [1.0, -2.0, 5.0], 0.75, 0.3);
    push_seagull_wing(&mut out, [-3.0, 4.0, -6.0], -0.5, -0.4);
    push_seagull_wing(&mut out, [0.0, 1e-12, 2.0], 1.5, 0.0);
    push_seagull_wing(&mut out, [f32::NAN, 1.0, 2.0], 0.5, 0.1);
    push_seagull_wing(&mut out, [1.0, 2.0, 3.0], 0.5, f32::NAN);
    push_seagull_wing(&mut out, [0.0, 1e6, -1e6], 2.0, -0.35);
    for _ in 0..8 {
        push_seagull_wing(
            &mut out,
            [rng.range(-40.0, 40.0), rng.range(-40.0, 40.0), rng.range(-40.0, 40.0)],
            rng.range(0.0, 2.0),
            rng.range(-1.0, 1.0),
        );
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let (Some(sx), Some(sy), Some(sz), Some(open)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
            else {
                return;
            };
            let res = parachute_body_friction([sx, sy, sz], open);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        1 => {
            let (Some(sx), Some(sy), Some(sz)) = (cur.read_f32(), cur.read_f32(), cur.read_f32())
            else {
                return;
            };
            let res = seagull_body_friction([sx, sy, sz]);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        2 => {
            let (Some(sx), Some(sy), Some(sz), Some(coef), Some(wing_dive)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
            else {
                return;
            };
            let res = seagull_wing_up_force([sx, sy, sz], coef, wing_dive);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        _ => {}
    }
}
