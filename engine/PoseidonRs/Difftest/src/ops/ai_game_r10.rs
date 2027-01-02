//! Difftest op for Round 10 Slice 2 (AI & Game):
//! `AILocker::LockPosition`/`UnlockPosition` grid cell enumeration,
//! `OperMap::GetCost` (all 20 directions), and `OperMap::IsIntersection`.

use std::path::Path;

use poseidon_game::ai;
use poseidon_game::mission;

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[AI_GAME_R10];

pub const AI_GAME_R10: Op =
    Op { name: "ai_game_r10", extension: "bin", seeds, prepare: no_setup, run };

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

fn dump_f32_hex(out: &mut Dump, key: &str, v: f32) {
    let bits = if v.is_nan() { 0x7fc0_0000_u32 } else { v.to_bits() };
    out.text(key, format!("{bits:08x}").as_bytes());
}

fn deterministic_field_cost(x: i32, z: i32, block_x: i32, block_z: i32, unacc: f32) -> f32 {
    if x == block_x && z == block_z {
        return unacc;
    }
    let h = (x.wrapping_mul(37).wrapping_add(z.wrapping_mul(91)) & 0xff) as f32;
    0.5_f32 + h * 0.125_f32
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    let grid = 3.125_f32;
    let inv_grid = 1.0_f32 / grid;

    // Seed 0: ai_locker_position_cells (zero, negative, exact cell center, fractional, negative pos).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let cases: &[(f32, f32, f32, f32, f32)] = &[
            (10.0, 20.0, 0.0, grid, inv_grid),
            (10.0, 20.0, -4.5, grid, inv_grid),
            ((10.5) * grid, (20.5) * grid, grid + 0.01, grid, inv_grid),
            ((10.5) * grid, (20.5) * grid, 2.3 * grid, grid, inv_grid),
            (-7.25, -13.75, 5.0, grid, inv_grid),
            (0.0, 0.0, 3.125, grid, inv_grid),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(px, pz, r, g, ig) in cases {
            push_f32(&mut b, px);
            push_f32(&mut b, pz);
            push_f32(&mut b, r);
            push_f32(&mut b, g);
            push_f32(&mut b, ig);
        }
        out.push(b);
    }

    // Seed 1: oper_map_get_cost (all 20 directions + out of range).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let origins: &[(i32, i32)] = &[(5, 5), (0, 0), (-3, 7)];
        push_i32(&mut b, origins.len() as i32);
        for &(xf, zf) in origins {
            push_i32(&mut b, xf);
            push_i32(&mut b, zf);
        }
        out.push(b);
    }

    // Seed 2: oper_map_is_intersection (same point, axis-aligned, diagonal, steep/shallow, blocked).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        let unacc = ai::GET_UNACCESSIBLE;
        // (xs, zs, xe, ze, block_x, block_z, unacc)
        let cases: &[(i32, i32, i32, i32, i32, i32, f32)] = &[
            (3, 4, 3, 4, 999, 999, unacc),
            (2, 0, 2, 7, 999, 999, unacc),
            (2, 7, 2, 0, 999, 999, unacc),
            (0, 2, 7, 2, 999, 999, unacc),
            (7, 2, 0, 2, 999, 999, unacc),
            (0, 0, 5, 5, 999, 999, unacc),
            (5, 5, 0, 0, 999, 999, unacc),
            (0, 0, 3, 8, 999, 999, unacc),
            (3, 8, 0, 0, 999, 999, unacc),
            (0, 0, 8, 3, 999, 999, unacc),
            (8, 3, 0, 0, 999, 999, unacc),
            (0, 0, 6, 0, 3, 0, unacc),
            (0, 0, 0, 6, 0, 4, unacc),
            (0, 0, 3, 8, 1, 3, unacc),
            (0, 0, 8, 3, 4, 1, unacc),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(xs, zs, xe, ze, bx, bz, u) in cases {
            push_i32(&mut b, xs);
            push_i32(&mut b, zs);
            push_i32(&mut b, xe);
            push_i32(&mut b, ze);
            push_i32(&mut b, bx);
            push_i32(&mut b, bz);
            push_f32(&mut b, u);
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
            if !(0..=32).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(px), Some(pz), Some(r), Some(g), Some(ig)) = (
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                ) else {
                    return;
                };
                if !px.is_finite()
                    || !pz.is_finite()
                    || !r.is_finite()
                    || !g.is_finite()
                    || !ig.is_finite()
                    || (r * ig).abs() > 32.0
                {
                    return;
                }
                let mut idx = 0_usize;
                ai::ai_locker_position_cells(px, pz, r, g, ig, |cx, cz| {
                    out.int(&format!("c{i}.p{idx}.x"), cx as i64);
                    out.int(&format!("c{i}.p{idx}.z"), cz as i64);
                    idx += 1;
                });
                out.int(&format!("c{i}.n"), idx as i64);
            }
        }
        1 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=16).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(xf), Some(zf)) = (cur.read_i32(), cur.read_i32()) else { return };
                for dir in -1..=20 {
                    let c = mission::oper_map_get_cost(xf, zf, dir, |x, z| {
                        deterministic_field_cost(x, z, 999, 999, ai::GET_UNACCESSIBLE)
                    });
                    dump_f32_hex(out, &format!("o{i}.d{dir}"), c);
                }
            }
        }
        2 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(xs), Some(zs), Some(xe), Some(ze), Some(bx), Some(bz), Some(u)) = (
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_f32(),
                ) else {
                    return;
                };
                if (xe as i64 - xs as i64).abs() > 256 || (ze as i64 - zs as i64).abs() > 256 {
                    return;
                }
                let (hit, cost, cpi) =
                    mission::oper_map_is_intersection(xs, zs, xe, ze, u, |x, z| {
                        deterministic_field_cost(x, z, bx, bz, u)
                    });
                out.int(&format!("c{i}.h"), if hit { 1 } else { 0 });
                dump_f32_hex(out, &format!("c{i}.c"), cost);
                if !hit {
                    dump_f32_hex(out, &format!("c{i}.p"), cpi);
                }
            }
        }
        _ => {}
    }
}
