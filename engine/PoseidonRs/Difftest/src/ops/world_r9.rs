//! Difftest op for Round 9 `poseidon-world` slices:
//! - Terrain: `Geography.cpp` (`AvoidSteepChange`, `CmpMountains`)
//! - Terrain: `Visibility.cpp` (`SensorList::Unimportance` distance-scaled tail)
//! - Entities: `Tracks.cpp` (`TrackStep::Simulate` alpha decay, `TrackStep::UpdateAlpha` byte)

use std::path::Path;

use poseidon_core::math::Vector3;
use poseidon_world::entities::{step_track_alpha, track_alpha_to_byte};
use poseidon_world::terrain::{avoid_steep_change, cmp_mountains, sensor_unimportance};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[WORLD_R9];

pub const WORLD_R9: Op = Op { name: "world_r9", extension: "bin", seeds, prepare: no_setup, run };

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
        Some(f32::from_bits(u32::from_le_bytes(slice.try_into().ok()?)))
    }

    fn read_vec3(&mut self) -> Option<Vector3> {
        Some(Vector3::new(self.read_f32()?, self.read_f32()?, self.read_f32()?))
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

fn push_vec3(buf: &mut Vec<u8>, v: Vector3) {
    push_f32(buf, v.x);
    push_f32(buf, v.y);
    push_f32(buf, v.z);
}

fn push_f32_hex(out: &mut Dump, key: &str, v: f32) {
    let bits = if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() };
    out.text(key, format!("0x{bits:08x}").as_bytes());
}

fn push_avoid_seed(out: &mut Vec<Vec<u8>>, val: i32, x: i32, init_change: bool) {
    let mut b = Vec::new();
    push_u8(&mut b, 0);
    push_i32(&mut b, val);
    push_i32(&mut b, x);
    push_u8(&mut b, u8::from(init_change));
    out.push(b);
}

fn push_cmp_seed(out: &mut Vec<Vec<u8>>, v0_y: f32, v1_y: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 1);
    push_f32(&mut b, v0_y);
    push_f32(&mut b, v1_y);
    out.push(b);
}

fn push_unimp_seed(out: &mut Vec<Vec<u8>>, visible_size: f32, from: Vector3, to: Vector3) {
    let mut b = Vec::new();
    push_u8(&mut b, 2);
    push_f32(&mut b, visible_size);
    push_vec3(&mut b, from);
    push_vec3(&mut b, to);
    out.push(b);
}

fn push_step_track_seed(
    out: &mut Vec<Vec<u8>>,
    alpha: f32,
    is_shadow: bool,
    delta_t: f32,
    inv_ttl: f32,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 3);
    push_f32(&mut b, alpha);
    push_u8(&mut b, u8::from(is_shadow));
    push_f32(&mut b, delta_t);
    push_f32(&mut b, inv_ttl);
    out.push(b);
}

fn push_track_byte_seed(out: &mut Vec<Vec<u8>>, alpha: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 4);
    push_f32(&mut b, alpha);
    out.push(b);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Tag 0: AvoidSteepChange
    push_avoid_seed(&mut out, 0, 0, false);
    push_avoid_seed(&mut out, 3, 5, false);
    push_avoid_seed(&mut out, -3, -4, false);
    push_avoid_seed(&mut out, 5, 5, false);
    push_avoid_seed(&mut out, 5, 5, true);
    push_avoid_seed(&mut out, 4, 2, false);
    push_avoid_seed(&mut out, -4, -2, false);
    push_avoid_seed(&mut out, 10, 2, false);
    push_avoid_seed(&mut out, -10, -2, false);
    push_avoid_seed(&mut out, 0, 1, false);
    push_avoid_seed(&mut out, 100, -10, false);

    // Tag 1: CmpMountains
    push_cmp_seed(&mut out, 0.0, 0.0);
    push_cmp_seed(&mut out, 10.0, 20.0);
    push_cmp_seed(&mut out, 20.0, 10.0);
    push_cmp_seed(&mut out, -5.0, -2.0);
    push_cmp_seed(&mut out, -2.0, -5.0);
    push_cmp_seed(&mut out, f32::NAN, 1.0);
    push_cmp_seed(&mut out, 1.0, f32::NAN);
    push_cmp_seed(&mut out, f32::INFINITY, f32::INFINITY);
    push_cmp_seed(&mut out, f32::NEG_INFINITY, f32::INFINITY);

    // Tag 2: SensorList::Unimportance distance-scaled tail
    let z = Vector3::ZERO;
    push_unimp_seed(&mut out, 0.0, z, z);
    push_unimp_seed(&mut out, -5.0, z, z);
    push_unimp_seed(&mut out, 2.0, z, z);
    push_unimp_seed(&mut out, 3.5, z, z);
    push_unimp_seed(&mut out, 3.0, z, Vector3::new(200.0, 0.0, 0.0));
    push_unimp_seed(&mut out, 3.0, z, Vector3::new(200.01, 0.0, 0.0));
    push_unimp_seed(&mut out, 3.0, z, Vector3::new(600.0, 0.0, 0.0));
    push_unimp_seed(&mut out, 3.0, z, Vector3::new(600.01, 0.0, 0.0));
    push_unimp_seed(
        &mut out,
        4.25,
        Vector3::new(10.0, 20.0, 30.0),
        Vector3::new(500.0, 100.0, 400.0),
    );
    push_unimp_seed(&mut out, f32::NAN, z, z);
    push_unimp_seed(&mut out, 1.0, z, Vector3::new(f32::INFINITY, 0.0, 0.0));

    // Tag 3: TrackStep::Simulate alpha decay
    push_step_track_seed(&mut out, 1.0, true, 0.2, 1.0);
    push_step_track_seed(&mut out, 0.05_f32, true, 0.0, 1.0);
    push_step_track_seed(&mut out, 0.049_999_99_f32, true, 0.0, 1.0);
    push_step_track_seed(&mut out, 1.0, false, 0.0, 1.0);
    push_step_track_seed(&mut out, 1.0, false, -0.5, 1.0);
    push_step_track_seed(&mut out, 0.5, true, 0.45, 1.0);
    push_step_track_seed(&mut out, f32::NAN, true, 0.1, 1.0);

    // Tag 4: TrackStep::UpdateAlpha byte conversion
    push_track_byte_seed(&mut out, 0.0);
    push_track_byte_seed(&mut out, -1.0);
    push_track_byte_seed(&mut out, 0.002);
    push_track_byte_seed(&mut out, 0.5);
    push_track_byte_seed(&mut out, 0.999);
    push_track_byte_seed(&mut out, 1.0);
    push_track_byte_seed(&mut out, 2.0);
    push_track_byte_seed(&mut out, f32::INFINITY);
    push_track_byte_seed(&mut out, f32::NEG_INFINITY);

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let (Some(val), Some(x), Some(init)) = (cur.read_i32(), cur.read_i32(), cur.read_u8())
            else {
                return;
            };
            // Avoid C++ signed-overflow / abs(INT_MIN) UB in the oracle.
            if val == i32::MIN || x == i32::MIN {
                return;
            }
            let diff64 = i64::from(val) - i64::from(x);
            if diff64 > i64::from(i32::MAX) || diff64 < i64::from(i32::MIN) {
                return;
            }
            let mut some_change = init != 0;
            let res = avoid_steep_change(val, x, &mut some_change);
            out.int("val", i64::from(res));
            out.int("changed", i64::from(some_change));
        }
        1 => {
            let (Some(v0_y), Some(v1_y)) = (cur.read_f32(), cur.read_f32()) else { return };
            out.int("cmp", i64::from(cmp_mountains(v0_y, v1_y)));
        }
        2 => {
            let (Some(vis), Some(from), Some(to)) =
                (cur.read_f32(), cur.read_vec3(), cur.read_vec3())
            else {
                return;
            };
            push_f32_hex(out, "unimp", sensor_unimportance(vis, from, to));
        }
        3 => {
            let (Some(alpha), Some(shadow), Some(dt), Some(inv_ttl)) =
                (cur.read_f32(), cur.read_u8(), cur.read_f32(), cur.read_f32())
            else {
                return;
            };
            let (next_alpha, should_delete) = step_track_alpha(alpha, shadow != 0, dt, inv_ttl);
            push_f32_hex(out, "alpha", next_alpha);
            out.int("delete", i64::from(should_delete));
        }
        4 => {
            let Some(alpha) = cur.read_f32() else { return };
            out.int("byte", i64::from(track_alpha_to_byte(alpha)));
        }
        _ => {}
    }
}
