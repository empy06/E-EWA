//! Difftest op for Round 8 Slice 2 (AI & Game):
//! `Heuristic`, `AIPathPlanner::Distance`, `AIPathPlanner::FindBestIndex`,
//! and `ASOCostFunction::operator()` turn-delta, step-cost, and door-step-cost helpers.

use std::path::Path;

use poseidon_game::ai;
use poseidon_game::mission;

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[AI_GAME_R8];

pub const AI_GAME_R8: Op =
    Op { name: "ai_game_r8", extension: "bin", seeds, prepare: no_setup, run };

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

fn push_vec3(buf: &mut Vec<u8>, v: [f32; 3]) {
    push_f32(buf, v[0]);
    push_f32(buf, v[1]);
    push_f32(buf, v[2]);
}

fn dump_f32_hex(out: &mut Dump, key: &str, v: f32) {
    let bits = if v.is_nan() { 0x7fc0_0000_u32 } else { v.to_bits() };
    out.text(key, format!("{bits:08x}").as_bytes());
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 0: PathPlanner Heuristic(dx, dz).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let cases: &[(f32, f32)] = &[
            (0.0, 0.0),
            (3.0, 0.0),
            (-3.0, 0.0),
            (0.0, -4.5),
            (2.0, 2.0),
            (-1.0, 4.0),
            (4.0, -1.0),
            (12.34, 56.78),
            (-0.125, -0.375),
            (1000.0, 999.5),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(dx, dz) in cases {
            push_f32(&mut b, dx);
            push_f32(&mut b, dz);
        }
        out.push(b);
    }

    // Seed 1: PathPlanner segment_dist2 (including Y dot-product and degenerate zero-XZ).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let cases: &[([f32; 3], [f32; 3], [f32; 3])] = &[
            ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [4.0, 5.0, 3.0]),
            ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [-3.0, 0.0, 4.0]),
            ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [13.0, 0.0, 4.0]),
            ([0.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 5.0, 0.0]),
            ([1.5, -2.0, 3.25], [7.5, 4.0, 9.25], [5.0, 1.0, 2.0]),
            ([1.0, 0.0, 2.0], [1.0, 5.0, 2.0], [1.0, 0.0, 2.0]),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(beg, end, pos) in cases {
            push_vec3(&mut b, beg);
            push_vec3(&mut b, end);
            push_vec3(&mut b, pos);
        }
        out.push(b);
    }

    // Seed 2: PathPlanner find_best_index (empty, single, normal, clamped, degenerate).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        type PlanCase<'a> = (&'a [[f32; 3]], &'a [[f32; 3]]);
        let plans: &[PlanCase<'_>] = &[
            (&[], &[[0.0, 0.0, 0.0]]),
            (&[[1.0, 0.0, 2.0]], &[[0.0, 0.0, 0.0], [5.0, 5.0, 5.0]]),
            (
                &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [20.0, 0.0, 0.0], [30.0, 0.0, 0.0]],
                &[[-5.0, 0.0, 0.0], [2.0, 0.0, 1.0], [15.0, 0.0, 1.0], [29.0, 0.0, 1.0]],
            ),
            (&[[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]], &[[0.0, 0.0, 0.0]]),
        ];
        push_i32(&mut b, plans.len() as i32);
        for &(positions, queries) in plans {
            push_i32(&mut b, positions.len() as i32);
            for &p in positions {
                push_vec3(&mut b, p);
            }
            push_i32(&mut b, queries.len() as i32);
            for &q in queries {
                push_vec3(&mut b, q);
            }
        }
        out.push(b);
    }

    // Seed 3: ASOCostFunction turn dir delta + step cost.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        let dir_pairs: &[(i32, i32)] = &[
            (0, 0),
            (0, 7),
            (0, 8),
            (0, 15),
            (15, 0),
            (10, 1),
            (9, 0),
            (8, 0),
            (3, 12),
            (12, 3),
        ];
        push_i32(&mut b, dir_pairs.len() as i32);
        for &(df, dt) in dir_pairs {
            push_i32(&mut b, df);
            push_i32(&mut b, dt);
        }
        let steps: &[(i32, i32, f32)] = &[
            (-2, -1, 0.0),
            (-2, 0, 1.5),
            (-1, -2, 0.25),
            (-1, -1, 0.0),
            (-1, 0, 2.25),
            (0, -2, 0.0),
            (0, 1, 3.0),
            (1, 1, 0.5),
            (2, 1, 1.25),
            (0, 0, 0.0),
        ];
        push_i32(&mut b, steps.len() as i32);
        for &(dx, dz, turn_cost) in steps {
            push_i32(&mut b, dx);
            push_i32(&mut b, dz);
            push_f32(&mut b, 1.25);
            push_f32(&mut b, 2.5);
            push_f32(&mut b, 3.75);
            push_f32(&mut b, 5.125);
            push_f32(&mut b, turn_cost);
        }
        out.push(b);
    }

    // Seed 4: ASOCostFunction door / inside-house step cost.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 4);
        let cases: &[(i32, i32, f32, f32, f32)] = &[
            (0, 0, 1.5, 3.125, 0.25),
            (3, 4, 1.0, 3.125, 0.25),
            (-1, 1, 2.5, 3.125, 0.4),
            (2, -3, 0.75, 1.5625, 1.2),
            (-5, -12, 1.0, 3.125, 0.8),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(dx, dz, coef, grid, min_cost) in cases {
            push_i32(&mut b, dx);
            push_i32(&mut b, dz);
            push_f32(&mut b, coef);
            push_f32(&mut b, grid);
            push_f32(&mut b, min_cost);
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
                let (Some(dx), Some(dz)) = (cur.read_f32(), cur.read_f32()) else { return };
                dump_f32_hex(out, &format!("h{i}"), ai::path_planner_heuristic(dx, dz));
            }
        }
        1 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(bx), Some(by), Some(bz)) =
                    (cur.read_f32(), cur.read_f32(), cur.read_f32())
                else {
                    return;
                };
                let (Some(ex), Some(ey), Some(ez)) =
                    (cur.read_f32(), cur.read_f32(), cur.read_f32())
                else {
                    return;
                };
                let (Some(px), Some(py), Some(pz)) =
                    (cur.read_f32(), cur.read_f32(), cur.read_f32())
                else {
                    return;
                };
                dump_f32_hex(
                    out,
                    &format!("d{i}"),
                    ai::path_planner_segment_dist2([bx, by, bz], [ex, ey, ez], [px, py, pz]),
                );
            }
        }
        2 => {
            let Some(np) = cur.read_i32() else { return };
            if !(0..=16).contains(&np) {
                return;
            }
            for p in 0..np {
                let Some(len) = cur.read_i32() else { return };
                if !(0..=64).contains(&len) {
                    return;
                }
                let mut positions = Vec::with_capacity(len as usize);
                for _ in 0..len {
                    let (Some(x), Some(y), Some(z)) =
                        (cur.read_f32(), cur.read_f32(), cur.read_f32())
                    else {
                        return;
                    };
                    positions.push([x, y, z]);
                }
                let Some(nq) = cur.read_i32() else { return };
                if !(0..=32).contains(&nq) {
                    return;
                }
                for q in 0..nq {
                    let (Some(x), Some(y), Some(z)) =
                        (cur.read_f32(), cur.read_f32(), cur.read_f32())
                    else {
                        return;
                    };
                    out.int(
                        &format!("p{p}.q{q}"),
                        ai::path_planner_find_best_index(&positions, [x, y, z]) as i64,
                    );
                }
            }
        }
        3 => {
            let Some(nd) = cur.read_i32() else { return };
            if !(0..=64).contains(&nd) {
                return;
            }
            for i in 0..nd {
                let (Some(df), Some(dt)) = (cur.read_i32(), cur.read_i32()) else { return };
                out.int(&format!("td{i}"), mission::aso_turn_dir_delta(df, dt) as i64);
            }
            let Some(ns) = cur.read_i32() else { return };
            if !(0..=64).contains(&ns) {
                return;
            }
            for i in 0..ns {
                let (Some(dx), Some(dz), Some(cf), Some(ct), Some(m1), Some(m2), Some(tc)) = (
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                ) else {
                    return;
                };
                dump_f32_hex(
                    out,
                    &format!("sc{i}"),
                    mission::aso_step_cost(dx, dz, cf, ct, m1, m2, tc),
                );
            }
        }
        4 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(dx), Some(dz), Some(coef), Some(grid), Some(min_cost)) = (
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                ) else {
                    return;
                };
                dump_f32_hex(
                    out,
                    &format!("dc{i}"),
                    mission::aso_door_step_cost(dx, dz, coef, grid, min_cost),
                );
            }
        }
        _ => {}
    }
}
