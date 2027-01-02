//! Difftest op for `poseidon_game::ai` (`Path` steering leaf math and
//! `AIStatsCampaign` score points).

use std::path::Path;

use poseidon_game::ai::{self, PathNode, GET_UNACCESSIBLE};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[AI_LEAF];

pub const AI_LEAF: Op = Op { name: "ai_leaf", extension: "bin", seeds, prepare: no_setup, run };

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
        let v = f32::from_bits(self.read_i32()? as u32);
        Some(if v.is_finite() { v } else { 0.0 })
    }

    fn read_vec3(&mut self) -> Option<[f32; 3]> {
        Some([self.read_f32()?, self.read_f32()?, self.read_f32()?])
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

fn push_path_seed(out: &mut Vec<Vec<u8>>, nodes: &[PathNode], pos: [f32; 3], cost: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 0);
    push_i32(&mut b, nodes.len() as i32);
    for n in nodes {
        push_vec3(&mut b, n.pos);
        push_f32(&mut b, n.cost);
        push_u8(&mut b, u8::from(n.in_house));
    }
    push_vec3(&mut b, pos);
    push_f32(&mut b, cost);
    out.push(b);
}

fn push_score_seed(out: &mut Vec<Vec<u8>>, score: f32, min: f32, avg: f32, max: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 1);
    push_f32(&mut b, score);
    push_f32(&mut b, min);
    push_f32(&mut b, avg);
    push_f32(&mut b, max);
    out.push(b);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // 1-node path.
    push_path_seed(
        &mut out,
        &[PathNode { pos: [3.0, 1.0, 4.0], cost: 7.5, in_house: true }],
        [1.0, 2.0, 3.0],
        5.0,
    );

    // 2-node path with in-house transition.
    push_path_seed(
        &mut out,
        &[
            PathNode { pos: [0.0, 0.0, 0.0], cost: 0.0, in_house: false },
            PathNode { pos: [10.0, 0.0, 5.0], cost: 12.0, in_house: true },
        ],
        [4.0, 2.0, 3.0],
        6.0,
    );

    // Multi-node path with tie-breaking, negative cost query, out-of-range cost query.
    let multi = [
        PathNode { pos: [0.0, 0.0, 0.0], cost: 0.0, in_house: false },
        PathNode { pos: [10.0, 0.0, 0.0], cost: 10.0, in_house: true },
        PathNode { pos: [20.0, 0.0, 0.0], cost: 20.0, in_house: true },
        PathNode { pos: [25.0, 3.0, 8.0], cost: 35.0, in_house: false },
    ];
    push_path_seed(&mut out, &multi, [10.0, 1.5, 2.0], 15.0);
    push_path_seed(&mut out, &multi, [-5.0, 0.0, 4.0], -3.0);
    push_path_seed(&mut out, &multi, [30.0, 2.0, 9.0], 999.0);

    // Coincident nodes (singular eb.SquareSize < 1e-6 and denom == 0).
    push_path_seed(
        &mut out,
        &[
            PathNode { pos: [2.0, 3.0, 4.0], cost: 5.0, in_house: false },
            PathNode { pos: [2.0, 3.0, 4.0], cost: 5.0, in_house: false },
        ],
        [6.0, 7.0, 8.0],
        5.0,
    );

    // Vertical segment (plane_normal == 0).
    push_path_seed(
        &mut out,
        &[
            PathNode { pos: [0.0, 0.0, 0.0], cost: 0.0, in_house: false },
            PathNode { pos: [0.0, 10.0, 0.0], cost: 10.0, in_house: false },
        ],
        [1.0, 5.0, 2.0],
        5.0,
    );

    // GET_UNACCESSIBLE threshold (above and exact).
    push_path_seed(
        &mut out,
        &[
            PathNode { pos: [0.0, 0.0, 0.0], cost: 0.0, in_house: false },
            PathNode { pos: [10.0, 0.0, 0.0], cost: 2e20, in_house: false },
        ],
        [5.0, 0.0, 0.0],
        1.0,
    );
    push_path_seed(
        &mut out,
        &[
            PathNode { pos: [0.0, 0.0, 0.0], cost: 0.0, in_house: false },
            PathNode { pos: [10.0, 0.0, 0.0], cost: GET_UNACCESSIBLE, in_house: false },
        ],
        [5.0, 0.0, 0.0],
        1.0,
    );

    // Deterministic pseudo-random binary cases (LCG).
    let mut rng = 0x5eed_1234_u32;
    let next_u = |state: &mut u32| -> u32 {
        *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *state
    };
    let next_f = |state: &mut u32, scale: f32| -> f32 {
        let u = ((next_u(state) >> 8) as f32) / ((1u32 << 24) as f32);
        (u * 2.0 - 1.0) * scale
    };
    for _ in 0..8 {
        let count = 2 + (next_u(&mut rng) % 5) as usize;
        let mut nodes = Vec::with_capacity(count);
        let mut acc_cost = 0.0_f32;
        for i in 0..count {
            let pos = [next_f(&mut rng, 50.0), next_f(&mut rng, 10.0), next_f(&mut rng, 50.0)];
            if i > 0 {
                acc_cost += (next_f(&mut rng, 1.0).abs() + 0.1) * 10.0;
            }
            let in_house = (next_u(&mut rng) & 1) != 0;
            nodes.push(PathNode { pos, cost: acc_cost, in_house });
        }
        let qpos = [next_f(&mut rng, 60.0), next_f(&mut rng, 15.0), next_f(&mut rng, 60.0)];
        let qcost = (next_f(&mut rng, 1.0) * 0.5 + 0.5) * acc_cost;
        push_path_seed(&mut out, &nodes, qpos, qcost);
    }

    // Score points boundaries and ties-to-even cases.
    for &(score, min, avg, max) in &[
        (100.0, 0.0, 100.0, 200.0),
        (200.0, 0.0, 100.0, 200.0),
        (500.0, 0.0, 100.0, 200.0),
        (0.0, 0.0, 100.0, 200.0),
        (-500.0, 0.0, 100.0, 200.0),
        (112.5, 0.0, 100.0, 200.0),
        (137.5, 0.0, 100.0, 200.0),
        (83.333336, 0.0, 100.0, 200.0),
        (50.0, 0.0, 100.0, 200.0),
    ] {
        push_score_seed(&mut out, score, min, avg, max);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_path(&mut cur, out),
        1 => run_score(&mut cur, out),
        _ => {}
    }
}

fn run_path(cur: &mut Cursor<'_>, out: &mut Dump) {
    let Some(count) = cur.read_i32() else { return };
    if !(1..=32).contains(&count) {
        return;
    }
    let mut nodes = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let (Some(pos), Some(cost), Some(in_house)) =
            (cur.read_vec3(), cur.read_f32(), cur.read_u8())
        else {
            return;
        };
        nodes.push(PathNode { pos, cost, in_house: in_house != 0 });
    }
    let (Some(pos), Some(cost)) = (cur.read_vec3(), cur.read_f32()) else { return };

    out.int("find_nearest", i64::from(ai::find_nearest(&nodes, pos)));
    out.int("find_next", i64::from(ai::find_next(&nodes, pos)));
    if nodes.len() >= 2 {
        out.float("dist0", ai::distance(&nodes, 0, pos));
    }
    out.float("cost_at_pos", ai::cost_at_pos(&nodes, pos));
    out.floats("nearest_pos", &ai::nearest_pos(&nodes, pos));
    out.floats("pos_at_cost", &ai::pos_at_cost(&nodes, cost));
    out.int("in_house", i64::from(ai::in_house_at_cost(&nodes, cost)));
    out.floats("pos_at_cost_pt", &ai::pos_at_cost_point(&nodes, cost, pos));
    out.float("speed_at_cost", ai::speed_at_cost(&nodes, cost, GET_UNACCESSIBLE));
}

fn run_score(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(score), Some(min_score), Some(avg_score), Some(max_score)) =
        (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
    else {
        return;
    };
    out.int("points", i64::from(ai::campaign_score_points(score, min_score, avg_score, max_score)));
}
