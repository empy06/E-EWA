//! Difftest op for Round 13 `poseidon-world` slices:
//! - Entities: `Helicopter.cpp` (`helicopter_body_friction`, `helicopter_rotor_up_force`)
//! - Entities: `Airplane.cpp` (`airplane_up_force`)
//! - Entities: `Car.cpp` (`car_friction`)
//! - Entities: `Motorcycle.cpp` (`motorcycle_friction`)

use std::path::Path;

use poseidon_world::entities::{
    airplane_up_force, car_friction, helicopter_body_friction, helicopter_rotor_up_force,
    motorcycle_friction,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[WORLD_R13];

pub const WORLD_R13: Op = Op { name: "world_r13", extension: "bin", seeds, prepare: no_setup, run };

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

fn push_heli_friction(out: &mut Vec<Vec<u8>>, speed: [f32; 3], rotor_eff: f32, large: bool) {
    let mut b = Vec::new();
    b.push(0);
    for v in speed {
        push_f32(&mut b, v);
    }
    push_f32(&mut b, rotor_eff);
    b.push(u8::from(large));
    out.push(b);
}

fn push_heli_rotor(out: &mut Vec<Vec<u8>>, speed: [f32; 3], coef: f32, alt: f32) {
    let mut b = Vec::new();
    b.push(1);
    for v in speed {
        push_f32(&mut b, v);
    }
    push_f32(&mut b, coef);
    push_f32(&mut b, alt);
    out.push(b);
}

fn push_airplane_up(out: &mut Vec<Vec<u8>>, speed: f32, aoa: f32, max_speed: f32) {
    let mut b = Vec::new();
    b.push(2);
    push_f32(&mut b, speed);
    push_f32(&mut b, aoa);
    push_f32(&mut b, max_speed);
    out.push(b);
}

fn push_car_or_moto(out: &mut Vec<Vec<u8>>, tag: u8, speed: [f32; 3], mass: f32) {
    let mut b = Vec::new();
    b.push(tag);
    for v in speed {
        push_f32(&mut b, v);
    }
    push_f32(&mut b, mass);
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
    let mut rng = Rng(0x5eed_0013_cafe_babe);

    // Tag 0: helicopter_body_friction (both large=false and large=true)
    for &large in &[false, true] {
        push_heli_friction(&mut out, [0.0, 0.0, 0.0], 0.0, large);
        push_heli_friction(&mut out, [-0.0, 0.0, -0.0], 1.0, large);
        push_heli_friction(&mut out, [2.0, -3.0, 4.0], 0.5, large);
        push_heli_friction(&mut out, [-15.5, 8.25, -42.75], 0.9, large);
        push_heli_friction(&mut out, [1e-10, -1e-10, 1e-12], 0.25, large);
        push_heli_friction(&mut out, [1e4, -1e4, 500.0], 1.2, large);
        push_heli_friction(&mut out, [f32::NAN, 1.0, 2.0], 0.5, large);
        push_heli_friction(&mut out, [1.0, 2.0, 3.0], f32::NAN, large);
        for _ in 0..4 {
            push_heli_friction(
                &mut out,
                [rng.range(-80.0, 80.0), rng.range(-40.0, 40.0), rng.range(-120.0, 120.0)],
                rng.range(0.0, 1.5),
                large,
            );
        }
    }

    // Tag 1: helicopter_rotor_up_force (altitude thresholds, spd1 & force[1] clamp, fwdCoef saturation)
    push_heli_rotor(&mut out, [0.0, 0.0, 0.0], 0.0, 0.0);
    push_heli_rotor(&mut out, [0.0, 0.0, 0.0], 1.0, 500.0);
    push_heli_rotor(&mut out, [5.0, -2.0, 10.0], 0.5, 1000.0);
    push_heli_rotor(&mut out, [5.0, -2.0, 10.0], 0.5, 1000.5);
    push_heli_rotor(&mut out, [5.0, -2.0, 10.0], 0.5, 2000.0);
    push_heli_rotor(&mut out, [5.0, -2.0, 10.0], 0.5, 3000.0);
    push_heli_rotor(&mut out, [5.0, -2.0, 10.0], 0.5, 4000.0);
    push_heli_rotor(&mut out, [-10.0, -50.0, -40.0], 2.0, 800.0);
    push_heli_rotor(&mut out, [10.0, 50.0, 40.0], -1.0, 1500.0);
    push_heli_rotor(&mut out, [1e-12, 1e-12, 1e-12], 0.16, 1200.0);
    push_heli_rotor(&mut out, [f32::NAN, 0.0, 0.0], 0.5, 500.0);
    for _ in 0..8 {
        push_heli_rotor(
            &mut out,
            [rng.range(-50.0, 50.0), rng.range(-30.0, 30.0), rng.range(-60.0, 60.0)],
            rng.range(-0.5, 1.5),
            rng.range(-100.0, 3500.0),
        );
    }

    // Tag 2: airplane_up_force (iLow < 0, iLow >= maxI, AoA stall & clamping, table interpolation)
    push_airplane_up(&mut out, -10.0, 0.0, 100.0);
    push_airplane_up(&mut out, 0.0, 0.0, 100.0);
    push_airplane_up(&mut out, 100.0, 0.0, 200.0);
    push_airplane_up(&mut out, 200.0, 0.0, 100.0);
    push_airplane_up(&mut out, 128.57, 0.05, 100.0);
    push_airplane_up(&mut out, 128.58, 0.05, 100.0);
    push_airplane_up(&mut out, 100.0, 0.2, 200.0);
    push_airplane_up(&mut out, 100.0, 0.35, 200.0);
    push_airplane_up(&mut out, 100.0, 1.0, 200.0);
    push_airplane_up(&mut out, 100.0, -0.1, 200.0);
    push_airplane_up(&mut out, 100.0, -1.0, 200.0);
    push_airplane_up(&mut out, 1e-10, 0.0, 150.0);
    push_airplane_up(&mut out, 1e6, 0.1, 200.0);
    for _ in 0..8 {
        push_airplane_up(
            &mut out,
            rng.range(-20.0, 350.0),
            rng.range(-0.5, 0.8),
            rng.range(50.0, 300.0),
        );
    }

    // Tag 3: car_friction, Tag 4: motorcycle_friction
    for &tag in &[3u8, 4u8] {
        push_car_or_moto(&mut out, tag, [0.0, 0.0, 0.0], 1700.0);
        push_car_or_moto(&mut out, tag, [-0.0, 0.0, -0.0], 4500.0);
        push_car_or_moto(&mut out, tag, [1.0, 2.0, 3.0], 1700.0);
        push_car_or_moto(&mut out, tag, [-1.0, -2.0, -3.0], 4500.0);
        push_car_or_moto(&mut out, tag, [1e-10, -1e-10, 1e-20], 1200.0);
        push_car_or_moto(&mut out, tag, [1e5, -1e5, 1e5], 2500.0);
        push_car_or_moto(&mut out, tag, [10.0, -5.0, 2.0], 0.0);
        push_car_or_moto(&mut out, tag, [f32::NAN, 1.0, 2.0], 1500.0);
        for _ in 0..6 {
            push_car_or_moto(
                &mut out,
                tag,
                [rng.range(-60.0, 60.0), rng.range(-60.0, 60.0), rng.range(-60.0, 60.0)],
                rng.range(100.0, 8000.0),
            );
        }
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let (Some(sx), Some(sy), Some(sz), Some(rotor_eff), Some(large)) = (
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_u8(),
            ) else {
                return;
            };
            let res = helicopter_body_friction([sx, sy, sz], rotor_eff, large != 0);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        1 => {
            let (Some(sx), Some(sy), Some(sz), Some(coef), Some(alt)) = (
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
            ) else {
                return;
            };
            let res = helicopter_rotor_up_force([sx, sy, sz], coef, alt);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        2 => {
            let (Some(speed), Some(aoa), Some(max_speed)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32())
            else {
                return;
            };
            let res = airplane_up_force(speed, aoa, max_speed);
            push_f32_hex(out, "up", res);
        }
        3 => {
            let (Some(sx), Some(sy), Some(sz), Some(mass)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
            else {
                return;
            };
            let res = car_friction([sx, sy, sz], mass);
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
            let res = motorcycle_friction([sx, sy, sz], mass);
            push_f32_hex(out, "x", res[0]);
            push_f32_hex(out, "y", res[1]);
            push_f32_hex(out, "z", res[2]);
        }
        _ => {}
    }
}
