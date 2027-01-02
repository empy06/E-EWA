//! Difftest op for Round 12 Slice 2 (AI & Game):
//! `AITargetInfo::FadingSideAccuracy`, `FadingTypeAccuracy`, `FadingPositionAccuracy`,
//! and `OperField::Rasterize` bounds & overlap rejection.

use std::path::Path;

use poseidon_game::ai;
use poseidon_game::mission;

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[AI_GAME_R12];

pub const AI_GAME_R12: Op =
    Op { name: "ai_game_r12", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_f32(&mut self) -> Option<f32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(f32::from_le_bytes(slice.try_into().ok()?))
    }
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn canon_f32_hex(v: f32) -> String {
    let bits = if v.is_nan() { 0x7fc0_0000_u32 } else { v.to_bits() };
    format!("{bits:08x}")
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 0: ai_target_fading_position_accuracy (boundary, grace window, future, mid, negative).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let mut cases: Vec<(i32, i32)> = vec![
            (10_000_000, 10_000_000 - 7_202_001),
            (10_000_000, 10_000_000 - 7_202_000),
            (10_000_000, 10_000_000 - 7_201_999),
            (10_000_000, 10_000_000 - 3_602_000),
            (10_000_000, 10_000_000 - 2_001),
            (10_000_000, 10_000_000 - 2_000),
            (10_000_000, 10_000_000 - 1_999),
            (10_000, 10_000),
            (10_000, 15_000),
            (0, 0),
            (0, -2_000),
            (0, -7_202_000),
            (0, -7_202_001),
            (5_000_000, 1_234_567),
            (123_456_789, 120_000_000),
            (1_000_000_000, 999_999_999),
        ];
        // Deterministic pseudo-random cases.
        let mut rng: u64 = 0x51a7_c0de_1234_5678;
        for _ in 0..16 {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let glob_ms = ((rng >> 33) as i32) & 0x3fff_ffff;
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let delta = ((rng >> 33) % 8_000_000) as i32 - 10_000;
            cases.push((glob_ms, glob_ms - delta));
        }
        push_i32(&mut b, cases.len() as i32);
        for (g, t) in cases {
            push_i32(&mut b, g);
            push_i32(&mut b, t);
        }
        out.push(b);
    }

    // Seed 1: ai_target_fading_accuracy (normal, negative, zero, NaN, inf, boundary).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let cases: &[(i32, i32, f32)] = &[
            (10_000_000, 10_000_000 - 7_202_001, 4.0),
            (10_000_000, 10_000_000 - 7_202_000, 4.0),
            (10_000_000, 10_000_000 - 3_602_000, 2.5),
            (10_000_000, 10_000_000 - 3_602_000, -1.5),
            (10_000_000, 10_000_000 - 1_000, 4.0),
            (10_000, 15_000, 3.25),
            (10_000, 10_000, 0.0),
            (10_000, 10_000, -0.0),
            (10_000, 0, f32::NAN),
            (10_000_000, 0, f32::NAN),
            (10_000, 9_000, f32::INFINITY),
            (10_000, 9_000, f32::NEG_INFINITY),
            (4_000_000, 1_234_567, 1.333_333_4),
            (7_500_000, 500_000, 3.99),
            (7_500_000, 298_000, 3.99),
            (7_500_000, 297_999, 3.99),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(g, t, acc) in cases {
            push_i32(&mut b, g);
            push_i32(&mut b, t);
            push_f32(&mut b, acc);
        }
        out.push(b);
    }

    // Seed 2: oper_field_rasterize_bounds (overlap, edge rejections, ties, negative, NaN, random).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        let mut cases: Vec<([[f32; 2]; 4], i32, i32, i32)> = vec![
            ([[20.0, 40.0], [18.0, 35.0], [28.0, 33.0], [30.0, 45.0]], 1, 2, 16),
            ([[32.0, 35.0], [35.0, 35.0], [35.0, 40.0], [32.0, 40.0]], 1, 2, 16),
            ([[10.0, 35.0], [15.999, 35.0], [15.999, 40.0], [10.0, 40.0]], 1, 2, 16),
            ([[20.0, 48.0], [25.0, 48.0], [25.0, 50.0], [20.0, 50.0]], 1, 2, 16),
            ([[20.0, 20.0], [25.0, 20.0], [25.0, 31.999], [20.0, 31.999]], 1, 2, 16),
            ([[10.0, 20.0], [16.0, 20.0], [16.0, 32.0], [10.0, 32.0]], 1, 2, 16),
            ([[20.0, 40.0], [22.0, 34.0], [25.0, 34.0], [21.0, 42.0]], 1, 2, 16),
            ([[20.0, 33.0], [22.0, 33.0], [25.0, 33.0], [21.0, 33.0]], 1, 2, 16),
            ([[-5.0, -5.0], [-10.0, -12.0], [-2.0, -1.0], [-8.0, -3.0]], -1, -1, 16),
            ([[f32::NAN, f32::NAN], [20.0, 40.0], [25.0, 35.0], [30.0, 45.0]], 1, 2, 16),
            ([[20.0, 40.0], [f32::NAN, 35.0], [25.0, f32::NAN], [30.0, 45.0]], 1, 2, 16),
            ([[f32::NEG_INFINITY, 35.0], [20.0, 40.0], [25.0, 45.0], [30.0, 36.0]], 1, 2, 16),
        ];
        let mut rng: u64 = 0xdead_beef_cafe_babe;
        for _ in 0..16 {
            let mut corners = [[0.0_f32; 2]; 4];
            for c in &mut corners {
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                c[0] = ((rng >> 40) as i32 as f32) * 0.001_f32 - 32.0_f32;
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                c[1] = ((rng >> 40) as i32 as f32) * 0.001_f32 - 32.0_f32;
            }
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let fx = ((rng >> 60) as i32) - 4;
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let fz = ((rng >> 60) as i32) - 4;
            cases.push((corners, fx, fz, 16));
        }
        push_i32(&mut b, cases.len() as i32);
        for (corners, fx, fz, r) in cases {
            for c in corners {
                push_f32(&mut b, c[0]);
                push_f32(&mut b, c[1]);
            }
            push_i32(&mut b, fx);
            push_i32(&mut b, fz);
            push_i32(&mut b, r);
        }
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(g), Some(t)) = (cur.read_i32(), cur.read_i32()) else { return };
                let res = ai::ai_target_fading_position_accuracy(g, t);
                out.text(&format!("c{i}.v"), canon_f32_hex(res).as_bytes());
            }
        }
        1 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(g), Some(t), Some(acc)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_f32())
                else {
                    return;
                };
                let res = ai::ai_target_fading_accuracy(g, t, acc);
                out.text(&format!("c{i}.v"), canon_f32_hex(res).as_bytes());
            }
        }
        2 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let mut corners = [[0.0_f32; 2]; 4];
                for c in &mut corners {
                    let (Some(x), Some(z)) = (cur.read_f32(), cur.read_f32()) else { return };
                    *c = [x, z];
                }
                let (Some(fx), Some(fz), Some(r)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_i32())
                else {
                    return;
                };
                match mission::oper_field_rasterize_bounds(corners, fx, fz, r) {
                    Some(b) => {
                        out.int(&format!("c{i}.ok"), 1);
                        out.text(&format!("c{i}.xmin"), canon_f32_hex(b.x_min).as_bytes());
                        out.text(&format!("c{i}.xmax"), canon_f32_hex(b.x_max).as_bytes());
                        out.text(&format!("c{i}.zmin"), canon_f32_hex(b.z_min).as_bytes());
                        out.text(&format!("c{i}.zmax"), canon_f32_hex(b.z_max).as_bytes());
                        out.int(&format!("c{i}.jz"), b.jz_min as i64);
                    }
                    None => out.int(&format!("c{i}.ok"), 0),
                }
            }
        }
        _ => {}
    }
}
