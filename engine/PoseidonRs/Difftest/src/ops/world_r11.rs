//! Difftest op for Round 11 `poseidon-world` slices:
//! - Entities: `TankOrCar.cpp` (`tank_steer_ahead`, `tank_precision`, `tank_exhaust_params`)
//! - Entities: `Tracks.cpp` (`track_step_sim_precision`, `track_step_flip_quad_winding`)
//! - Weapons: `Dammage.cpp` (`damage_has_geometry`, `damage_set_total_action`)

use std::path::Path;

use poseidon_world::entities::{
    tank_exhaust_params, tank_precision, tank_steer_ahead, track_step_flip_quad_winding,
    track_step_sim_precision,
};
use poseidon_world::weapons::{damage_has_geometry, damage_set_total_action};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[WORLD_R11];

pub const WORLD_R11: Op = Op { name: "world_r11", extension: "bin", seeds, prepare: no_setup, run };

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

fn push_f32_hex(out: &mut Dump, key: &str, v: f32) {
    let bits = if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() };
    out.text(key, format!("0x{bits:08x}").as_bytes());
}

fn push_steer_ahead(
    out: &mut Vec<Vec<u8>>,
    base_val: f32,
    can_float: bool,
    water_contact: bool,
    land_contact: bool,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 0);
    push_f32(&mut b, base_val);
    push_u8(&mut b, u8::from(can_float));
    push_u8(&mut b, u8::from(water_contact));
    push_u8(&mut b, u8::from(land_contact));
    out.push(b);
}

fn push_precision(
    out: &mut Vec<Vec<u8>>,
    base_val: f32,
    can_float: bool,
    water_contact: bool,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 1);
    push_f32(&mut b, base_val);
    push_u8(&mut b, u8::from(can_float));
    push_u8(&mut b, u8::from(water_contact));
    out.push(b);
}

fn push_exhaust(
    out: &mut Vec<Vec<u8>>,
    thrust: f32,
    thrust_wanted: f32,
    dammage: f32,
    gear_sound: bool,
    exhaust_size: f32,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 2);
    push_f32(&mut b, thrust);
    push_f32(&mut b, thrust_wanted);
    push_f32(&mut b, dammage);
    push_u8(&mut b, u8::from(gear_sound));
    push_f32(&mut b, exhaust_size);
    out.push(b);
}

fn push_track_sim_prec(out: &mut Vec<Vec<u8>>, ttl: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 3);
    push_f32(&mut b, ttl);
    out.push(b);
}

fn push_track_flip(out: &mut Vec<Vec<u8>>, normal_y: f32, verts: [i32; 4]) {
    let mut b = Vec::new();
    push_u8(&mut b, 4);
    push_f32(&mut b, normal_y);
    for v in verts {
        push_i32(&mut b, v);
    }
    out.push(b);
}

fn push_has_geometry(out: &mut Vec<Vec<u8>>, is_destroyed: bool, destr_type: i32) {
    let mut b = Vec::new();
    push_u8(&mut b, 5);
    push_u8(&mut b, u8::from(is_destroyed));
    push_i32(&mut b, destr_type);
    out.push(b);
}

fn push_set_total_action(out: &mut Vec<Vec<u8>>, current: f32, val: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 6);
    push_f32(&mut b, current);
    push_f32(&mut b, val);
    out.push(b);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Tag 0: tank_steer_ahead
    push_steer_ahead(&mut out, 2.5, true, true, false);
    push_steer_ahead(&mut out, 2.5, true, true, true);
    push_steer_ahead(&mut out, 2.5, true, false, false);
    push_steer_ahead(&mut out, 2.5, false, true, false);
    push_steer_ahead(&mut out, 0.0, true, true, false);
    push_steer_ahead(&mut out, f32::NAN, true, true, false);

    // Tag 1: tank_precision
    push_precision(&mut out, 1.5, true, true);
    push_precision(&mut out, 1.5, true, false);
    push_precision(&mut out, 1.5, false, true);
    push_precision(&mut out, 1.5, false, false);
    push_precision(&mut out, -0.75, true, true);

    // Tag 2: tank_exhaust_params
    push_exhaust(&mut out, 0.0, 0.0, 0.0, false, 1.0);
    push_exhaust(&mut out, 0.5, 0.9, 0.25, false, 0.6);
    push_exhaust(&mut out, 0.8, 0.2, 0.5, false, 0.3);
    push_exhaust(&mut out, 0.3, 0.4, 0.75, true, 2.5);
    push_exhaust(&mut out, 1.0, 1.2, 1.0, false, 1.0);
    push_exhaust(&mut out, 0.1, 0.15, 0.05, true, 0.99);
    push_exhaust(&mut out, 0.0, 0.0, 0.0, false, f32::NAN);

    // Tag 3: track_step_sim_precision
    push_track_sim_prec(&mut out, 0.0);
    push_track_sim_prec(&mut out, 1.0);
    push_track_sim_prec(&mut out, 2.0);
    push_track_sim_prec(&mut out, 2.0001);
    push_track_sim_prec(&mut out, 10.0);
    push_track_sim_prec(&mut out, 120.0);
    push_track_sim_prec(&mut out, -5.0);
    push_track_sim_prec(&mut out, f32::NAN);

    // Tag 4: track_step_flip_quad_winding
    push_track_flip(&mut out, 0.5, [1, 0, 2, 3]);
    push_track_flip(&mut out, 0.0, [1, 0, 2, 3]);
    push_track_flip(&mut out, -0.5, [1, 0, 2, 3]);
    push_track_flip(&mut out, 1e-7, [10, 20, 30, 40]);
    push_track_flip(&mut out, f32::NAN, [1, 0, 2, 3]);

    // Tag 5: damage_has_geometry
    for dt in 0..=6 {
        push_has_geometry(&mut out, false, dt);
        push_has_geometry(&mut out, true, dt);
    }

    // Tag 6: damage_set_total_action
    push_set_total_action(&mut out, 0.0, 0.0);
    push_set_total_action(&mut out, 0.5, 0.5);
    push_set_total_action(&mut out, 0.5, 0.5 + 5e-7);
    push_set_total_action(&mut out, 0.5, 0.5 + 2e-6);
    push_set_total_action(&mut out, 0.5, 0.0);
    push_set_total_action(&mut out, 0.5, -0.2);
    push_set_total_action(&mut out, 0.0, 1e-5);
    push_set_total_action(&mut out, 0.0, 1e-7);
    push_set_total_action(&mut out, 0.5, f32::NAN);

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let (Some(base_val), Some(can_float), Some(water_contact), Some(land_contact)) =
                (cur.read_f32(), cur.read_u8(), cur.read_u8(), cur.read_u8())
            else {
                return;
            };
            push_f32_hex(
                out,
                "val",
                tank_steer_ahead(base_val, can_float != 0, water_contact != 0, land_contact != 0),
            );
        }
        1 => {
            let (Some(base_val), Some(can_float), Some(water_contact)) =
                (cur.read_f32(), cur.read_u8(), cur.read_u8())
            else {
                return;
            };
            push_f32_hex(out, "val", tank_precision(base_val, can_float != 0, water_contact != 0));
        }
        2 => {
            let (
                Some(thrust),
                Some(thrust_wanted),
                Some(dammage),
                Some(gear_sound),
                Some(exhaust_size),
            ) = (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_u8(), cur.read_f32())
            else {
                return;
            };
            let res =
                tank_exhaust_params(thrust, thrust_wanted, dammage, gear_sound != 0, exhaust_size);
            push_f32_hex(out, "alpha", res.alpha);
            push_f32_hex(out, "density", res.density);
            push_f32_hex(out, "speed_scale", res.speed_scale);
            push_f32_hex(out, "color_scale", res.color_scale);
        }
        3 => {
            let Some(ttl) = cur.read_f32() else { return };
            push_f32_hex(out, "prec", track_step_sim_precision(ttl));
        }
        4 => {
            let (Some(normal_y), Some(v0), Some(v1), Some(v2), Some(v3)) =
                (cur.read_f32(), cur.read_i32(), cur.read_i32(), cur.read_i32(), cur.read_i32())
            else {
                return;
            };
            let mut verts = [v0, v1, v2, v3];
            let flipped = track_step_flip_quad_winding(normal_y, &mut verts);
            out.int("flipped", i64::from(flipped));
            out.int("v0", i64::from(verts[0]));
            out.int("v1", i64::from(verts[1]));
            out.int("v2", i64::from(verts[2]));
            out.int("v3", i64::from(verts[3]));
        }
        5 => {
            let (Some(is_destroyed), Some(destr_type)) = (cur.read_u8(), cur.read_i32()) else {
                return;
            };
            out.int("has_geom", i64::from(damage_has_geometry(is_destroyed != 0, destr_type)));
        }
        6 => {
            let (Some(current), Some(val)) = (cur.read_f32(), cur.read_f32()) else { return };
            out.int("action", i64::from(damage_set_total_action(current, val)));
        }
        _ => {}
    }
}
