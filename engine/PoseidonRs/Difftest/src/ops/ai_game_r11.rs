//! Difftest op for Round 11 Slice 2 (AI & Game):
//! `AILocker::LockItem`/`UnlockItem` cell decomposition,
//! `OperMap::GetFieldCost` cell decomposition,
//! `OperMap::FindNearestEmpty` initial `nMax` + `< 160` guard, and
//! soldier house-distance `nMax` clamp.

use std::path::Path;

use poseidon_game::ai;
use poseidon_game::mission;

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[AI_GAME_R11];

pub const AI_GAME_R11: Op =
    Op { name: "ai_game_r11", extension: "bin", seeds, prepare: no_setup, run };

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

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 0: ai_locker_item_cell (valid corners, interior, negative, >= limit, non-positive range).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let cases: &[(i32, i32, i32, i32)] = &[
            (0, 0, 16, 256),
            (15, 16, 16, 256),
            (17, 31, 16, 256),
            (16 * 256 - 1, 16 * 256 - 1, 16, 256),
            (-1, 0, 16, 256),
            (0, -1, 16, 256),
            (16 * 256, 0, 16, 256),
            (0, 16 * 256, 16, 256),
            (0, 0, 0, 256),
            (0, 0, -16, 256),
            (0, 0, 16, 0),
            (0, 0, 16, -4),
            (7, 13, 8, 64),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(x, z, r, l) in cases {
            push_i32(&mut b, x);
            push_i32(&mut b, z);
            push_i32(&mut b, r);
            push_i32(&mut b, l);
        }
        out.push(b);
    }

    // Seed 1: oper_map_field_cell (same shape as locker item cell).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let cases: &[(i32, i32, i32, i32)] = &[
            (0, 0, 16, 256),
            (35, 19, 16, 256),
            (16 * 256 - 1, 0, 16, 256),
            (-1, 5, 16, 256),
            (5, -1, 16, 256),
            (16 * 256, 5, 16, 256),
            (5, 16 * 256, 16, 256),
            (0, 0, 0, 256),
            (0, 0, -4, 256),
            (0, 0, 16, 0),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(x, z, r, l) in cases {
            push_i32(&mut b, x);
            push_i32(&mut b, z);
            push_i32(&mut b, r);
            push_i32(&mut b, l);
        }
        out.push(b);
    }

    // Seed 2: oper_map_find_nearest_empty_nmax.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        let cases: &[(i32, i32, i32, i32, i32, i32)] = &[
            (15, 25, 10, 20, 10, 10),
            (10, 20, 10, 20, 10, 12),
            (-5, -2, 0, 0, 10, 10),
            (159, 0, 0, 0, 10, 10),
            (160, 0, 0, 0, 10, 10),
            (0, 159, 0, 0, 10, 10),
            (0, 160, 0, 0, 10, 10),
            (0, 0, 0, 0, 160, 10),
            (0, 0, 0, 0, 161, 10),
            (0, 0, 0, 0, 10, 161),
            (-10, -20, -15, -25, 30, 40),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(x, z, xb, zb, xs, zs) in cases {
            push_i32(&mut b, x);
            push_i32(&mut b, z);
            push_i32(&mut b, xb);
            push_i32(&mut b, zb);
            push_i32(&mut b, xs);
            push_i32(&mut b, zs);
        }
        out.push(b);
    }

    // Seed 3: oper_map_clamp_nmax_for_house_dist.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        let inv_grid = 1.0_f32 / 3.125_f32;
        let cases: &[(i32, f32, f32)] = &[
            (50, 1e9_f32, inv_grid),
            (50, 1e10_f32, inv_grid),
            (50, 0.0_f32, inv_grid),
            (-3, 0.0_f32, inv_grid),
            (10, 9.0_f32, inv_grid),
            (1, 9.0_f32, inv_grid),
            (100, 2500.0_f32, inv_grid),
            (100, 123.456_f32, inv_grid),
            (159, 999_999_900.0_f32, inv_grid),
            (40, 2.0_f32, 0.5_f32),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(n_max, d2, ig) in cases {
            push_i32(&mut b, n_max);
            push_f32(&mut b, d2);
            push_f32(&mut b, ig);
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
                let (Some(x), Some(z), Some(r), Some(l)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_i32(), cur.read_i32())
                else {
                    return;
                };
                match ai::ai_locker_item_cell(x, z, r, l) {
                    Some(c) => {
                        out.int(&format!("c{i}.ok"), 1);
                        out.int(&format!("c{i}.x0"), c.x0 as i64);
                        out.int(&format!("c{i}.z0"), c.z0 as i64);
                        out.int(&format!("c{i}.x1"), c.x1 as i64);
                        out.int(&format!("c{i}.z1"), c.z1 as i64);
                    }
                    None => out.int(&format!("c{i}.ok"), 0),
                }
            }
        }
        1 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(x), Some(z), Some(r), Some(l)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_i32(), cur.read_i32())
                else {
                    return;
                };
                match mission::oper_map_field_cell(x, z, r, l) {
                    Some(c) => {
                        out.int(&format!("c{i}.ok"), 1);
                        out.int(&format!("c{i}.x0"), c.x0 as i64);
                        out.int(&format!("c{i}.z0"), c.z0 as i64);
                        out.int(&format!("c{i}.x1"), c.x1 as i64);
                        out.int(&format!("c{i}.z1"), c.z1 as i64);
                    }
                    None => out.int(&format!("c{i}.ok"), 0),
                }
            }
        }
        2 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(x), Some(z), Some(xb), Some(zb), Some(xs), Some(zs)) = (
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                ) else {
                    return;
                };
                match mission::oper_map_find_nearest_empty_nmax(x, z, xb, zb, xs, zs) {
                    Some(n_max) => {
                        out.int(&format!("c{i}.ok"), 1);
                        out.int(&format!("c{i}.n"), n_max as i64);
                    }
                    None => out.int(&format!("c{i}.ok"), 0),
                }
            }
        }
        3 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(n_max), Some(d2), Some(ig)) =
                    (cur.read_i32(), cur.read_f32(), cur.read_f32())
                else {
                    return;
                };
                if !d2.is_finite() || d2 < 0.0 || !ig.is_finite() {
                    return;
                }
                let res = mission::oper_map_clamp_nmax_for_house_dist(n_max, d2, ig);
                out.int(&format!("c{i}.n"), res as i64);
            }
        }
        _ => {}
    }
}
