//! Difftest op for Round 8 `poseidon-world` slices:
//! - Terrain: `Roads.cpp` (`RoadLink::GetCenter`, `RoadLink::NearestConnectionDist2`,
//!   `RoadCost`, `RoadHeur`)
//! - Weapons: `Weapons.cpp` (`RandomSound::SelectSound` index selection)

use std::path::Path;

use poseidon_core::math::Vector3;
use poseidon_world::terrain::{
    road_cost, road_heur, road_link_center, road_link_nearest_connection_dist2,
};
use poseidon_world::weapons::select_random_sound_index;

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[WORLD_R8];

pub const WORLD_R8: Op = Op { name: "world_r8", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_vec3(&mut self) -> Option<Vector3> {
        Some(Vector3::new(self.read_f32()?, self.read_f32()?, self.read_f32()?))
    }
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_vec3(buf: &mut Vec<u8>, v: Vector3) {
    push_f32(buf, v.x);
    push_f32(buf, v.y);
    push_f32(buf, v.z);
}

fn push_f32_hex(out: &mut Dump, key: &str, v: f32) {
    let bits = if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() };
    out.text(key, format!("0x{bits:08x}").as_bytes());
}

fn push_center_seed(out: &mut Vec<Vec<u8>>, pts: &[Vector3]) {
    let mut b = Vec::new();
    push_u8(&mut b, 0);
    push_u8(&mut b, pts.len() as u8);
    for &p in pts {
        push_vec3(&mut b, p);
    }
    out.push(b);
}

fn push_nearest_seed(out: &mut Vec<Vec<u8>>, pts: &[Vector3], pos: Vector3) {
    let mut b = Vec::new();
    push_u8(&mut b, 1);
    push_u8(&mut b, pts.len() as u8);
    for &p in pts {
        push_vec3(&mut b, p);
    }
    push_vec3(&mut b, pos);
    out.push(b);
}

fn push_cost_heur_seed(out: &mut Vec<Vec<u8>>, from: Vector3, to: Vector3) {
    let mut b = Vec::new();
    push_u8(&mut b, 2);
    push_vec3(&mut b, from);
    push_vec3(&mut b, to);
    out.push(b);
}

fn push_sound_seed(out: &mut Vec<Vec<u8>>, probs: &[f32], probab: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 3);
    push_u8(&mut b, probs.len() as u8);
    for &p in probs {
        push_f32(&mut b, p);
    }
    push_f32(&mut b, probab);
    out.push(b);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Tag 0: RoadLink::GetCenter
    push_center_seed(&mut out, &[]);
    push_center_seed(&mut out, &[Vector3::new(-3.5, 2.0, 7.25)]);
    push_center_seed(&mut out, &[Vector3::new(1.0, 2.0, 3.0), Vector3::new(5.0, -2.0, 9.0)]);
    push_center_seed(
        &mut out,
        &[
            Vector3::new(1.0, 0.25, -4.0),
            Vector3::new(2.0, -1.5, 3.5),
            Vector3::new(3.0, 4.75, 1.25),
        ],
    );
    push_center_seed(
        &mut out,
        &[
            Vector3::new(100.5, 10.0, 200.25),
            Vector3::new(105.25, 10.5, 204.75),
            Vector3::new(110.0, 11.25, 210.5),
            Vector3::new(115.75, 12.0, 215.0),
        ],
    );

    // Tag 1: RoadLink::NearestConnectionDist2
    push_nearest_seed(&mut out, &[], Vector3::ZERO);
    push_nearest_seed(
        &mut out,
        &[
            Vector3::new(10.0, 999.0, 0.0),
            Vector3::new(3.0, -50.0, 4.0),
            Vector3::new(-100.0, 0.0, -100.0),
        ],
        Vector3::ZERO,
    );
    push_nearest_seed(&mut out, &[Vector3::new(1e6, 0.0, 0.0)], Vector3::ZERO);
    push_nearest_seed(
        &mut out,
        &[Vector3::new(3.0, 10.0, 4.0), Vector3::new(20.0, 0.0, 20.0)],
        Vector3::new(3.0, 123.0, 4.0),
    );
    push_nearest_seed(
        &mut out,
        &[
            Vector3::new(-12.5, 1.0, 8.25),
            Vector3::new(7.5, 2.0, -3.5),
            Vector3::new(0.25, 3.0, 0.75),
            Vector3::new(50.0, 4.0, 50.0),
        ],
        Vector3::new(1.0, -2.0, 1.0),
    );

    // Tag 2: RoadCost / RoadHeur
    push_cost_heur_seed(&mut out, Vector3::ZERO, Vector3::ZERO);
    push_cost_heur_seed(&mut out, Vector3::new(-1.0, 2.0, -3.0), Vector3::new(2.0, 6.0, -3.0));
    push_cost_heur_seed(&mut out, Vector3::new(10.0, 0.0, 10.0), Vector3::new(-15.5, 3.25, 42.75));
    push_cost_heur_seed(
        &mut out,
        Vector3::new(1234.5, -56.75, 890.125),
        Vector3::new(1235.0, -56.0, 891.5),
    );

    // Tag 3: RandomSound::SelectSound
    push_sound_seed(&mut out, &[], 0.0);
    push_sound_seed(&mut out, &[0.5], 0.99);
    push_sound_seed(&mut out, &[0.5], -1.0);
    push_sound_seed(&mut out, &[0.25, 0.5, 0.25], -0.1);
    push_sound_seed(&mut out, &[0.25, 0.5, 0.25], 0.0);
    push_sound_seed(&mut out, &[0.25, 0.5, 0.25], 0.25);
    push_sound_seed(&mut out, &[0.25, 0.5, 0.25], 0.26);
    push_sound_seed(&mut out, &[0.25, 0.5, 0.25], 0.75);
    push_sound_seed(&mut out, &[0.25, 0.5, 0.25], 0.76);
    push_sound_seed(&mut out, &[0.25, 0.5, 0.25], 5.0);
    push_sound_seed(&mut out, &[0.25, 0.5, 0.25], f32::NAN);
    push_sound_seed(&mut out, &[0.1, 0.2, 0.3, 0.15, 0.25], 0.6);

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let Some(n) = cur.read_u8() else { return };
            let mut pts = Vec::with_capacity(n as usize);
            for _ in 0..n {
                let Some(v) = cur.read_vec3() else { return };
                pts.push(v);
            }
            let c = road_link_center(&pts);
            push_f32_hex(out, "cx", c.x);
            push_f32_hex(out, "cy", c.y);
            push_f32_hex(out, "cz", c.z);
        }
        1 => {
            let Some(n) = cur.read_u8() else { return };
            let mut pts = Vec::with_capacity(n as usize);
            for _ in 0..n {
                let Some(v) = cur.read_vec3() else { return };
                pts.push(v);
            }
            let Some(pos) = cur.read_vec3() else { return };
            let d2 = road_link_nearest_connection_dist2(&pts, pos);
            push_f32_hex(out, "dist2", d2);
        }
        2 => {
            let (Some(from), Some(to)) = (cur.read_vec3(), cur.read_vec3()) else { return };
            push_f32_hex(out, "cost", road_cost(from, to));
            push_f32_hex(out, "heur", road_heur(from, to));
        }
        3 => {
            let Some(n) = cur.read_u8() else { return };
            let mut probs = Vec::with_capacity(n as usize);
            for _ in 0..n {
                let Some(p) = cur.read_f32() else { return };
                probs.push(p);
            }
            let Some(probab) = cur.read_f32() else { return };
            out.int("idx", i64::from(select_random_sound_index(&probs, probab)));
        }
        _ => {}
    }
}
