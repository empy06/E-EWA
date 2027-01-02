//! Difftest op for Round 14 `poseidon-world` slices:
//! - Entities: `Tank.cpp` (`tank_friction`, `tank_land_friction_force`,
//!   `tank_land_moved_friction_force`, `tank_add_friction`)
//! - Entities: `Ship.cpp` (`ship_drag_friction`, `ship_drag_force`)

use std::path::Path;

use poseidon_world::entities::{
    ship_drag_force, ship_drag_friction, tank_add_friction, tank_friction,
    tank_land_friction_force, tank_land_moved_friction_force,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[WORLD_R14];

pub const WORLD_R14: Op = Op { name: "world_r14", extension: "bin", seeds, prepare: no_setup, run };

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

fn push_vec_mass(out: &mut Vec<Vec<u8>>, tag: u8, speed: [f32; 3], mass: f32) {
    let mut b = Vec::new();
    b.push(tag);
    for v in speed {
        push_f32(&mut b, v);
    }
    push_f32(&mut b, mass);
    out.push(b);
}

fn push_tank_land_friction(out: &mut Vec<Vec<u8>>, f_speed: [f32; 3], brake: bool) {
    let mut b = Vec::new();
    b.push(1);
    for v in f_speed {
        push_f32(&mut b, v);
    }
    b.push(u8::from(brake));
    out.push(b);
}

fn push_tank_land_moved(
    out: &mut Vec<Vec<u8>>,
    speed: [f32; 3],
    has_texture: bool,
    roughness: f32,
    brake: bool,
) {
    let mut b = Vec::new();
    b.push(2);
    for v in speed {
        push_f32(&mut b, v);
    }
    b.push(u8::from(has_texture));
    push_f32(&mut b, roughness);
    b.push(u8::from(brake));
    out.push(b);
}

fn push_tank_add_friction(out: &mut Vec<Vec<u8>>, force: [f32; 3], friction: [f32; 3]) {
    let mut b = Vec::new();
    b.push(3);
    for v in force {
        push_f32(&mut b, v);
    }
    for v in friction {
        push_f32(&mut b, v);
    }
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
    let mut rng = Rng(0x5eed_0014_dead_beef);

    // Tag 0: tank_friction, Tag 4: ship_drag_friction, Tag 5: ship_drag_force
    for &tag in &[0u8, 4u8, 5u8] {
        push_vec_mass(&mut out, tag, [0.0, 0.0, 0.0], 60000.0);
        push_vec_mass(&mut out, tag, [-0.0, 0.0, -0.0], 45000.0);
        push_vec_mass(&mut out, tag, [1.0, 2.0, 3.0], 60000.0);
        push_vec_mass(&mut out, tag, [-1.0, -2.0, -3.0], 60000.0);
        push_vec_mass(&mut out, tag, [1e-10, -1e-10, 1e-20], 30000.0);
        push_vec_mass(&mut out, tag, [1e4, -1e4, 500.0], 85000.0);
        push_vec_mass(&mut out, tag, [10.0, -5.0, 2.0], 0.0);
        push_vec_mass(&mut out, tag, [f32::NAN, 1.0, 2.0], 60000.0);
        push_vec_mass(&mut out, tag, [1.0, f32::NAN, 2.0], 60000.0);
        for _ in 0..6 {
            push_vec_mass(
                &mut out,
                tag,
                [rng.range(-60.0, 60.0), rng.range(-40.0, 40.0), rng.range(-80.0, 80.0)],
                rng.range(1000.0, 120000.0),
            );
        }
    }

    // Tag 1: tank_land_friction_force
    for &brake in &[false, true] {
        push_tank_land_friction(&mut out, [0.0, 0.0, 0.0], brake);
        push_tank_land_friction(&mut out, [-0.0, 0.0, -0.0], brake);
        push_tank_land_friction(&mut out, [1.5, -2.5, 3.5], brake);
        push_tank_land_friction(&mut out, [-10.0, 20.0, -30.0], brake);
        push_tank_land_friction(&mut out, [f32::NAN, 1.0, -1.0], brake);
        for _ in 0..4 {
            push_tank_land_friction(
                &mut out,
                [rng.range(-40.0, 40.0), rng.range(-20.0, 20.0), rng.range(-60.0, 60.0)],
                brake,
            );
        }
    }

    // Tag 2: tank_land_moved_friction_force
    for &has_texture in &[false, true] {
        for &brake in &[false, true] {
            push_tank_land_moved(&mut out, [0.0, 0.0, 0.0], has_texture, 0.5, brake);
            push_tank_land_moved(&mut out, [10.0, 5.0, -4.0], has_texture, 0.5, brake);
            push_tank_land_moved(&mut out, [-8.0, 2.0, 12.0], has_texture, 2.5, brake);
            push_tank_land_moved(&mut out, [3.0, -1.0, -7.0], has_texture, f32::NAN, brake);
            push_tank_land_moved(&mut out, [f32::NAN, 0.0, 1.0], has_texture, 0.8, brake);
            for _ in 0..2 {
                push_tank_land_moved(
                    &mut out,
                    [rng.range(-50.0, 50.0), rng.range(-20.0, 20.0), rng.range(-50.0, 50.0)],
                    has_texture,
                    rng.range(-0.5, 2.0),
                    brake,
                );
            }
        }
    }

    // Tag 3: tank_add_friction (normal, reversal, zero force, -0.0, NaN)
    push_tank_add_friction(&mut out, [10.0, -10.0, 5.0], [-3.0, 4.0, -2.0]);
    push_tank_add_friction(&mut out, [10.0, -10.0, 0.0], [-15.0, 15.0, -5.0]);
    push_tank_add_friction(&mut out, [-0.0, 0.0, -0.0], [-0.0, -0.0, 1.0]);
    push_tank_add_friction(&mut out, [5.0, -5.0, 1.0], [-5.0, 5.0, -1.0]);
    push_tank_add_friction(&mut out, [f32::NAN, 1.0, 2.0], [1.0, f32::NAN, 0.0]);
    for _ in 0..8 {
        push_tank_add_friction(
            &mut out,
            [rng.range(-100.0, 100.0), rng.range(-100.0, 100.0), rng.range(-100.0, 100.0)],
            [rng.range(-120.0, 120.0), rng.range(-120.0, 120.0), rng.range(-120.0, 120.0)],
        );
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let (Some(sx), Some(sy), Some(sz), Some(mass)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
            else {
                return;
            };
            let res = tank_friction([sx, sy, sz], mass);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        1 => {
            let (Some(sx), Some(sy), Some(sz), Some(brake)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_u8())
            else {
                return;
            };
            let res = tank_land_friction_force([sx, sy, sz], brake != 0);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        2 => {
            let (Some(sx), Some(sy), Some(sz), Some(has_tex), Some(rough), Some(brake)) = (
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_u8(),
                cur.read_f32(),
                cur.read_u8(),
            ) else {
                return;
            };
            let res = tank_land_moved_friction_force([sx, sy, sz], has_tex != 0, rough, brake != 0);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        3 => {
            let (Some(fx), Some(fy), Some(fz), Some(rx), Some(ry), Some(rz)) = (
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
            ) else {
                return;
            };
            let res = tank_add_friction([fx, fy, fz], [rx, ry, rz]);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        4 => {
            let (Some(sx), Some(sy), Some(sz), Some(mass)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
            else {
                return;
            };
            let res = ship_drag_friction([sx, sy, sz], mass);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        5 => {
            let (Some(sx), Some(sy), Some(sz), Some(mass)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
            else {
                return;
            };
            let res = ship_drag_force([sx, sy, sz], mass);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        _ => {}
    }
}
