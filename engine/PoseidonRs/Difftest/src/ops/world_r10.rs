//! Difftest op for Round 10 `poseidon-world` slices:
//! - Scene: `ObjTrash.cpp` (`make_destroyed_vertex`, `make_tree_destroyed_vertex`,
//!   `clip_land_keep_flags`)
//! - Terrain: `Roads.cpp` (`select_road_list_cell`)
//! - Detection: `Target.cpp` (`target_extrapolated_aiming_pos`)

use std::path::Path;

use poseidon_world::detection::target_extrapolated_aiming_pos;
use poseidon_world::scene::{
    clip_land_keep_flags, make_destroyed_vertex, make_tree_destroyed_vertex,
};
use poseidon_world::terrain::select_road_list_cell;

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[WORLD_R10];

pub const WORLD_R10: Op =
    Op { name: "world_r10", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_u32(&mut self) -> Option<u32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(u32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_f32(&mut self) -> Option<f32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(f32::from_bits(u32::from_le_bytes(slice.try_into().ok()?)))
    }

    fn read_vec3(&mut self) -> Option<[f32; 3]> {
        Some([self.read_f32()?, self.read_f32()?, self.read_f32()?])
    }
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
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

fn push_f32_hex(out: &mut Dump, key: &str, v: f32) {
    let bits = if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() };
    out.text(key, format!("0x{bits:08x}").as_bytes());
}

fn build_random_table(table_seed: u32) -> [f32; 1024] {
    let mut table = [0.0_f32; 1024];
    let mut state = table_seed;
    for slot in &mut table {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let top16 = (state >> 16) & 0x7fff;
        *slot = (top16 as f32) * (1.0_f32 / 32768.0_f32);
    }
    table
}

fn push_destroyed_seed(
    out: &mut Vec<Vec<u8>>,
    tag: u8,
    pos: [f32; 3],
    y_offset: f32,
    seed: i32,
    coef: f32,
    table_seed: u32,
) {
    let mut b = Vec::new();
    push_u8(&mut b, tag);
    push_vec3(&mut b, pos);
    push_f32(&mut b, y_offset);
    push_i32(&mut b, seed);
    push_f32(&mut b, coef);
    push_u32(&mut b, table_seed);
    out.push(b);
}

fn push_clip_seed(out: &mut Vec<Vec<u8>>, clip: u32, land_mask: u32, land_keep: u32) {
    let mut b = Vec::new();
    push_u8(&mut b, 2);
    push_u32(&mut b, clip);
    push_u32(&mut b, land_mask);
    push_u32(&mut b, land_keep);
    out.push(b);
}

fn push_road_cell_seed(
    out: &mut Vec<Vec<u8>>,
    x: f32,
    z: f32,
    inv_land_grid: f32,
    land_range_mask: i32,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 3);
    push_f32(&mut b, x);
    push_f32(&mut b, z);
    push_f32(&mut b, inv_land_grid);
    push_i32(&mut b, land_range_mask);
    out.push(b);
}

fn push_extrap_seed(
    out: &mut Vec<Vec<u8>>,
    position: [f32; 3],
    speed: [f32; 3],
    time_from_seen: f32,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 4);
    push_vec3(&mut b, position);
    push_vec3(&mut b, speed);
    push_f32(&mut b, time_from_seen);
    out.push(b);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Tag 0: MakeDestroyed vertex
    push_destroyed_seed(&mut out, 0, [0.0, 0.0, 0.0], 0.0, 0, 1.0, 1);
    push_destroyed_seed(&mut out, 0, [1.5, 2.25, -3.75], 0.5, 42, 1.0, 12345);
    push_destroyed_seed(&mut out, 0, [-10.0, -5.0, 4.0], 1.0, 7, 0.5, 999);
    // Precedence quirk test: 1024 & (0x3ff + 1) = 1024 vs (1024 & 0x3ff) + 1 = 1
    push_destroyed_seed(&mut out, 0, [1024.0, 1.0, 0.0], 0.0, 1, 1.0, 777);
    push_destroyed_seed(&mut out, 0, [5.0, 10.0, 15.0], -100.0, 2047, 2.5, 0xdead_beef);
    push_destroyed_seed(&mut out, 0, [3.0, 4.0, 5.0], 0.25, -1, 0.0, 555);
    push_destroyed_seed(&mut out, 0, [f32::NAN, 1.0, 2.0], 0.0, 0, 1.0, 1);

    // Tag 1: MakeTreeDestroyed vertex
    push_destroyed_seed(&mut out, 1, [0.0, 0.0, 0.0], 0.0, 0, 1.0, 1);
    push_destroyed_seed(&mut out, 1, [1.5, 2.25, -3.75], 0.5, 42, 1.0, 12345);
    push_destroyed_seed(&mut out, 1, [-10.0, -5.0, 4.0], 1.0, 7, 0.5, 999);
    push_destroyed_seed(&mut out, 1, [1024.0, 1.0, 0.0], 0.0, 1, 1.0, 777);
    push_destroyed_seed(&mut out, 1, [5.0, 10.0, 15.0], -100.0, 2047, 2.5, 0xdead_beef);
    push_destroyed_seed(&mut out, 1, [0.5, 1.0, -1.0], 0.0, 0, 1.0, 42);

    // Tag 2: clip_land_keep_flags
    push_clip_seed(&mut out, 0x0000, 0x0f00, 0x0800);
    push_clip_seed(&mut out, 0x0300, 0x0f00, 0x0800);
    push_clip_seed(&mut out, 0x1f03, 0x0f00, 0x0800);
    push_clip_seed(&mut out, 0xffff_ffff, 0x0f00, 0x0800);
    push_clip_seed(&mut out, 0x1234_5678, 0x00ff_0000, 0x00ab_0000);

    // Tag 3: select_road_list_cell
    push_road_cell_seed(&mut out, 0.0, 0.0, 1.0 / 50.0, 255);
    push_road_cell_seed(&mut out, 125.0, 275.0, 1.0 / 50.0, 255);
    push_road_cell_seed(&mut out, -100.0, -0.1, 1.0 / 50.0, 255);
    push_road_cell_seed(&mut out, 99999.0, 12800.0, 1.0 / 50.0, 255);
    push_road_cell_seed(&mut out, -50.0, 50000.0, 1.0 / 50.0, 255);
    push_road_cell_seed(&mut out, 255.0 * 50.0, 254.99 * 50.0, 1.0 / 50.0, 255);
    push_road_cell_seed(&mut out, 100.0, 200.0, 0.0, 127);

    // Tag 4: target_extrapolated_aiming_pos
    push_extrap_seed(&mut out, [0.0, 0.0, 0.0], [1.0, 2.0, 3.0], 0.0);
    push_extrap_seed(&mut out, [10.0, 20.0, 30.0], [1.5, -2.0, 0.5], 2.0);
    push_extrap_seed(&mut out, [10.0, 20.0, 30.0], [1.5, -2.0, 0.5], 10.0);
    push_extrap_seed(&mut out, [10.0, 20.0, 30.0], [1.5, -2.0, 0.5], 99.0);
    push_extrap_seed(&mut out, [10.0, 20.0, 30.0], [1.5, -2.0, 0.5], -2.0);
    push_extrap_seed(&mut out, [10.0, 20.0, 30.0], [1.5, -2.0, 0.5], f32::NAN);

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let (Some(pos), Some(y_offset), Some(seed), Some(coef), Some(table_seed)) = (
                cur.read_vec3(),
                cur.read_f32(),
                cur.read_i32(),
                cur.read_f32(),
                cur.read_u32(),
            ) else {
                return;
            };
            let table = build_random_table(table_seed);
            let res = make_destroyed_vertex(pos, y_offset, seed, coef, &table);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        1 => {
            let (Some(pos), Some(y_offset), Some(seed), Some(coef), Some(table_seed)) = (
                cur.read_vec3(),
                cur.read_f32(),
                cur.read_i32(),
                cur.read_f32(),
                cur.read_u32(),
            ) else {
                return;
            };
            let table = build_random_table(table_seed);
            let res = make_tree_destroyed_vertex(pos, y_offset, seed, coef, &table);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        2 => {
            let (Some(clip), Some(land_mask), Some(land_keep)) =
                (cur.read_u32(), cur.read_u32(), cur.read_u32())
            else {
                return;
            };
            out.int("clip", i64::from(clip_land_keep_flags(clip, land_mask, land_keep)));
        }
        3 => {
            let (Some(x), Some(z), Some(inv_land_grid), Some(land_range_mask)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_i32())
            else {
                return;
            };
            let (cx, cz) = select_road_list_cell(x, z, inv_land_grid, land_range_mask);
            out.int("x", i64::from(cx));
            out.int("z", i64::from(cz));
        }
        4 => {
            let (Some(pos), Some(speed), Some(time_from_seen)) =
                (cur.read_vec3(), cur.read_vec3(), cur.read_f32())
            else {
                return;
            };
            let res = target_extrapolated_aiming_pos(pos, speed, time_from_seen);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        _ => {}
    }
}
