//! Difftest op for Round 13 Slice 2 (AI & Game):
//! `AIMap::ProcessChange` exposure dirty-cell enumeration and
//! `OperMap::ResultPath` straight-line run skipping & cost clamping.

use std::path::Path;

use poseidon_game::ai;
use poseidon_game::mission;

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[AI_GAME_R13];

pub const AI_GAME_R13: Op =
    Op { name: "ai_game_r13", extension: "bin", seeds, prepare: no_setup, run };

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

    // Seed 0: ai_exposure_dirty_cells (negative range, zero, boundary clipping, circular test).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let inv_grid = 1.0_f32 / 50.0_f32;
        let cases: &[(i32, i32, f32, f32, i32, i32)] = &[
            (10, 10, -1.0, inv_grid, 256, 255),
            (10, 10, -f32::MAX, inv_grid, 256, 255),
            (10, 20, 0.0, inv_grid, 256, 255),
            (10, 20, 50.0, inv_grid, 256, 255),
            (10, 20, 125.0, inv_grid, 256, 255),
            (0, 0, 150.0, inv_grid, 256, 255),
            (255, 255, 150.0, inv_grid, 256, 255),
            (-1, 0, 50.0, inv_grid, 256, 255),
            (256, 0, 50.0, inv_grid, 256, 255),
            (0, -1, 50.0, inv_grid, 256, 255),
            (0, 256, 50.0, inv_grid, 256, 255),
            (-5, 10, 100.0, inv_grid, 256, 255),
            (260, 10, 100.0, inv_grid, 256, 255),
            (50, 60, 150.0, inv_grid, 256, 255),
            (5, 5, 75.0, 1.0_f32 / 30.0_f32, 16, 15),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(x, z, max_range, inv_lg, lr, lm) in cases {
            push_i32(&mut b, x);
            push_i32(&mut b, z);
            push_f32(&mut b, max_range);
            push_f32(&mut b, inv_lg);
            push_i32(&mut b, lr);
            push_i32(&mut b, lm);
        }
        out.push(b);
    }

    // Seed 1: oper_result_path_next_index (straight run, bend, house, boundary).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let cases: &[(&[i32], &[i32], &[u8], i32)] = &[
            (&[0, 1, 2, 3, 4], &[0, 0, 0, 0, 0], &[0, 0, 0, 0, 0], 0),
            (&[0, 1, 2, 2, 2], &[0, 0, 0, 1, 2], &[0, 0, 0, 0, 0], 0),
            (&[0, 1, 2, 2, 2], &[0, 0, 0, 1, 2], &[0, 0, 0, 0, 0], 2),
            (&[0, 1, 2, 3, 4], &[0, 0, 0, 0, 0], &[0, 0, 1, 0, 0], 0),
            (&[0, 1, 2, 3, 4], &[0, 0, 0, 0, 0], &[0, 0, 1, 0, 0], 1),
            (&[0, 1, 2, 3, 4], &[0, 0, 0, 0, 0], &[0, 0, 1, 0, 0], 2),
            (&[0, 2, 4, 6, 8], &[0, 1, 2, 3, 5], &[0, 0, 0, 0, 0], 0),
            (&[0, 1], &[0, 0], &[0, 0], 0),
            (&[0, 1, 2], &[0, 0, 0], &[1, 0, 0], 0),
            (&[0, 1, 2], &[0, 0, 0], &[0, 0, 1], 0),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(xs, zs, h, last_idx) in cases {
            push_i32(&mut b, xs.len() as i32);
            for i in 0..xs.len() {
                push_i32(&mut b, xs[i]);
                push_i32(&mut b, zs[i]);
                push_u8(&mut b, h[i]);
            }
            push_i32(&mut b, last_idx);
        }
        out.push(b);
    }

    // Seed 2: oper_result_path_clamp_costs (low clamp, pass, high clamp, >1e5 flag, cap at 3.6).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        let cases: &[(&[[f32; 3]], &[f32], f32)] = &[
            (&[[0.0, 0.0, 0.0]], &[5.0], 0.25),
            (
                &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [20.0, 0.0, 0.0], [30.0, 0.0, 0.0]],
                &[0.0, 0.5, 10.5, 200_010.5],
                0.2,
            ),
            (
                &[[0.0, 0.0, 0.0], [3.0, 4.0, 0.0], [3.0, 4.0, 12.0]],
                &[1.0, 1.0, 100_001.0],
                0.05,
            ),
            (
                &[[1.0, 2.0, 3.0], [1.0, 2.0, 3.0], [4.5, 6.25, -2.0]],
                &[0.0, 10.0, 150_000.0],
                0.1,
            ),
            (
                &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [25.0, 5.0, -5.0]],
                &[0.0, 500_000.0, 500_001.0],
                0.5,
            ),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(pos, costs, min_cpm) in cases {
            push_i32(&mut b, pos.len() as i32);
            push_f32(&mut b, min_cpm);
            for i in 0..pos.len() {
                push_f32(&mut b, pos[i][0]);
                push_f32(&mut b, pos[i][1]);
                push_f32(&mut b, pos[i][2]);
                push_f32(&mut b, costs[i]);
            }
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
                let (Some(x), Some(z), Some(max_range), Some(inv_lg), Some(lr), Some(lm)) = (
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_i32(),
                    cur.read_i32(),
                ) else {
                    return;
                };
                let mut cells = Vec::new();
                ai::ai_exposure_dirty_cells(x, z, max_range, inv_lg, lr, lm, |cx, cz| {
                    cells.push((cx, cz));
                });
                let mut s = String::new();
                for (k, (cx, cz)) in cells.iter().enumerate() {
                    if k > 0 {
                        s.push(';');
                    }
                    s.push_str(&format!("{cx},{cz}"));
                }
                out.int(&format!("c{i}.n"), cells.len() as i64);
                out.text(&format!("c{i}.cells"), s.as_bytes());
            }
        }
        1 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let Some(len) = cur.read_i32() else { return };
                if !(0..=128).contains(&len) {
                    return;
                }
                let mut xs = Vec::with_capacity(len as usize);
                let mut zs = Vec::with_capacity(len as usize);
                let mut h = Vec::with_capacity(len as usize);
                for _ in 0..len {
                    let (Some(x), Some(z), Some(ih)) =
                        (cur.read_i32(), cur.read_i32(), cur.read_u8())
                    else {
                        return;
                    };
                    xs.push(x);
                    zs.push(z);
                    h.push(ih);
                }
                let Some(last_idx) = cur.read_i32() else { return };
                let next = mission::oper_result_path_next_index(&xs, &zs, &h, last_idx.max(0) as usize);
                out.int(&format!("c{i}.next"), next as i64);
            }
        }
        2 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(len), Some(min_cpm)) = (cur.read_i32(), cur.read_f32()) else { return };
                if !(0..=128).contains(&len) {
                    return;
                }
                let mut pos = Vec::with_capacity(len as usize);
                let mut costs = Vec::with_capacity(len as usize);
                for _ in 0..len {
                    let (Some(px), Some(py), Some(pz), Some(c)) =
                        (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
                    else {
                        return;
                    };
                    pos.push([px, py, pz]);
                    costs.push(c);
                }
                let mut flags = Vec::new();
                let high_count = mission::oper_result_path_clamp_costs(
                    &pos,
                    &mut costs,
                    min_cpm,
                    |idx| flags.push(idx),
                );
                out.int(&format!("c{i}.high"), high_count as i64);
                let mut flag_str = String::new();
                for (k, idx) in flags.iter().enumerate() {
                    if k > 0 {
                        flag_str.push(',');
                    }
                    flag_str.push_str(&idx.to_string());
                }
                out.text(&format!("c{i}.flags"), flag_str.as_bytes());
                for (k, &c) in costs.iter().enumerate() {
                    out.text(&format!("c{i}.c{k}"), canon_f32_hex(c).as_bytes());
                }
            }
        }
        _ => {}
    }
}
