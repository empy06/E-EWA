//! Difftest op for `poseidon_world::entities` (`GearBox`, `ManLipInfo`,
//! `TankNetworkStabilization`).

use std::path::Path;

use poseidon_core::math::{Matrix3, Matrix4, Vector3};
use poseidon_world::entities::{self, GearShiftStatus, ManLipInfoItem};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[ENTITIES_LEAF];

pub const ENTITIES_LEAF: Op =
    Op { name: "entities_leaf", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_vec3(&mut self) -> Option<Vector3> {
        Some(Vector3::new(self.read_f32()?, self.read_f32()?, self.read_f32()?))
    }

    fn read_mat3(&mut self) -> Option<Matrix3> {
        Some(Matrix3 {
            aside: self.read_vec3()?,
            up: self.read_vec3()?,
            direction: self.read_vec3()?,
        })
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

fn push_mat3(buf: &mut Vec<u8>, m: Matrix3) {
    push_vec3(buf, m.aside);
    push_vec3(buf, m.up);
    push_vec3(buf, m.direction);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 1: GearBox multi-step upshift/downshift, neutral/reverse/forward.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let gears = [-0.5_f32, 0.0, 0.25, 0.125, 0.0625, 0.03125];
        push_i32(&mut b, gears.len() as i32);
        for &g in &gears {
            push_f32(&mut b, g);
        }
        push_i32(&mut b, 2); // init gear
        let ops: &[(u8, i32, f32)] = &[
            (0, 1000, 12.0), // queue multi-step upshift
            (0, 1050, 12.0), // not yet due
            (0, 2500, 12.0), // commit upshift
            (0, 2600, 1.0),  // queue multi-step downshift
            (0, 4000, 1.0),  // commit downshift
            (1, 0, 0.0),     // neutral (found)
            (1, 0, 0.0),     // neutral (already neutral)
            (2, 0, 0.0),     // reverse (found)
            (2, 0, 0.0),     // reverse (already reverse)
            (3, 0, 0.0),     // forward (found)
            (3, 0, 0.0),     // forward (already forward)
            (0, 4500, 0.0),  // zero speed
            (0, 6000, 100.0),
        ];
        push_i32(&mut b, ops.len() as i32);
        for &(op, t, spd) in ops {
            push_u8(&mut b, op);
            if op == 0 {
                push_i32(&mut b, t);
                push_f32(&mut b, spd);
            }
        }
        out.push(b);
    }

    // Seed 2: ManLipInfo normal items, cursor at 0/middle/end/past-end, neg/zero/pos offsets.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let items = [
            (0.0_f32, 2_i32),
            (0.11_f32, 5_i32),
            (0.22_f32, 3_i32),
            (0.33_f32, 7_i32),
            (0.44_f32, 0_i32),
            (0.55_f32, -1_i32),
        ];
        push_i32(&mut b, items.len() as i32);
        for &(t, ph) in &items {
            push_f32(&mut b, t);
            push_i32(&mut b, ph);
        }
        let frame = 0.11_f32;
        let inv_frame = (1.0_f64 / f64::from(frame)) as f32;
        push_f32(&mut b, 1.0_f32); // freq
        push_i32(&mut b, 1000); // start_ms
        push_f32(&mut b, frame);
        push_f32(&mut b, inv_frame);
        push_i32(&mut b, 0); // init current
        let queries: &[(u8, i32)] = &[
            (0, 900),  // negative offset
            (0, 1000), // zero offset
            (0, 1150), // middle
            (1, 1150), // float middle
            (1, 1280), // float further
            (1, 1500), // near end
            (0, 2000), // past end time
            (1, 2000), // float past end time
        ];
        push_i32(&mut b, queries.len() as i32);
        for &(k, t) in queries {
            push_u8(&mut b, k);
            push_i32(&mut b, t);
        }
        out.push(b);
    }

    // Seed 3: ManLipInfo empty items + past-end cursor.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_i32(&mut b, 0); // empty
        let frame = 0.11_f32;
        let inv_frame = (1.0_f64 / f64::from(frame)) as f32;
        push_f32(&mut b, 1.0_f32);
        push_i32(&mut b, 500);
        push_f32(&mut b, frame);
        push_f32(&mut b, inv_frame);
        push_i32(&mut b, 2); // past-end
        push_i32(&mut b, 2);
        push_u8(&mut b, 0);
        push_i32(&mut b, 500);
        push_u8(&mut b, 1);
        push_i32(&mut b, 600);
        out.push(b);
    }

    // Seed 4: TankNetworkStabilization true/false matrix combinations.
    for &(sending, local_crew, on_main) in
        &[(true, true, true), (true, false, false), (false, true, true), (false, false, false)]
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_u8(&mut b, u8::from(sending));
        push_u8(&mut b, u8::from(local_crew));
        push_u8(&mut b, u8::from(on_main));
        push_mat3(&mut b, Matrix3::rotation_y(0.35));
        push_mat3(&mut b, Matrix3::rotation_x(-0.2) * Matrix3::rotation_y(0.9));
        push_vec3(&mut b, Vector3::new(1.5, 2.0, -3.25));
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_gearbox(&mut cur, out),
        1 => run_lip(&mut cur, out),
        2 => run_tank(&mut cur, out),
        _ => {}
    }
}

fn run_gearbox(cur: &mut Cursor<'_>, out: &mut Dump) {
    let Some(count) = cur.read_i32() else { return };
    if !(2..=16).contains(&count) {
        return;
    }
    let mut gears = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let Some(g) = cur.read_f32() else { return };
        gears.push(g);
    }
    let (Some(init_gear), Some(steps)) = (cur.read_i32(), cur.read_i32()) else { return };
    if init_gear < 0 || init_gear >= count || !(0..=32).contains(&steps) {
        return;
    }
    let mut gear = 0_i32;
    if init_gear > 0 && gears[init_gear as usize] > 0.0_f32 {
        entities::forward(&gears, &mut gear);
    } else if init_gear > 0 && gears[init_gear as usize] == 0.0_f32 {
        entities::neutral(&gears, &mut gear);
    }
    let mut wanted = 0_i32;
    let mut ch_time_ms = 0_i32;
    for i in 0..steps {
        let Some(op) = cur.read_u8() else { return };
        let key = format!("s{i}");
        match op % 4 {
            0 => {
                let (Some(glob_ms), Some(speed)) = (cur.read_i32(), cur.read_f32()) else {
                    return;
                };
                let ok = entities::change(
                    &gears,
                    &mut gear,
                    &mut wanted,
                    &mut ch_time_ms,
                    glob_ms,
                    speed,
                );
                out.int(&format!("{key}.ret"), i64::from(ok));
                out.int(&format!("{key}.gear"), i64::from(gear));
            }
            1 => {
                let st = entities::neutral(&gears, &mut gear);
                out.int(&format!("{key}.ret"), i64::from(st == GearShiftStatus::Changed));
                out.int(&format!("{key}.gear"), i64::from(gear));
            }
            2 => {
                let st = entities::reverse(&gears, &mut gear);
                out.int(&format!("{key}.ret"), i64::from(st == GearShiftStatus::Changed));
                out.int(&format!("{key}.gear"), i64::from(gear));
            }
            3 => {
                let st = entities::forward(&gears, &mut gear);
                out.int(&format!("{key}.ret"), i64::from(st == GearShiftStatus::Changed));
                out.int(&format!("{key}.gear"), i64::from(gear));
            }
            _ => unreachable!(),
        }
    }
}

fn run_lip(cur: &mut Cursor<'_>, out: &mut Dump) {
    let Some(count) = cur.read_i32() else { return };
    if !(0..=32).contains(&count) {
        return;
    }
    let mut items = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let (Some(time), Some(phase)) = (cur.read_f32(), cur.read_i32()) else { return };
        items.push(ManLipInfoItem { time, phase });
    }
    let (Some(freq), Some(start_ms), Some(frame), Some(inv_frame), Some(mut current), Some(qcount)) = (
        cur.read_f32(),
        cur.read_i32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_i32(),
        cur.read_i32(),
    ) else {
        return;
    };
    if current < 0 || current > count + 2 || !(0..=32).contains(&qcount) {
        return;
    }
    for i in 0..qcount {
        let (Some(kind), Some(now_ms)) = (cur.read_u8(), cur.read_i32()) else { return };
        let key = format!("q{i}");
        if kind % 2 == 0 {
            let mut phase = -999_i32;
            let ok = entities::lip_get_phase_int(
                &items,
                &mut current,
                freq,
                start_ms,
                now_ms,
                &mut phase,
            );
            out.int(&format!("{key}.ok"), i64::from(ok));
            out.int(&format!("{key}.phase"), i64::from(if ok { phase } else { -999 }));
            out.int(&format!("{key}.cur"), i64::from(current));
        } else {
            let v = entities::lip_get_phase_float(
                &items,
                &mut current,
                freq,
                start_ms,
                now_ms,
                frame,
                inv_frame,
            );
            out.float(&format!("{key}.val"), v);
            out.int(&format!("{key}.cur"), i64::from(current));
        }
    }
}

fn run_tank(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(sending), Some(local_crew), Some(on_main)) =
        (cur.read_u8(), cur.read_u8(), cur.read_u8())
    else {
        return;
    };
    let (Some(body), Some(turret_ori), Some(turret_pos)) =
        (cur.read_mat3(), cur.read_mat3(), cur.read_vec3())
    else {
        return;
    };
    let turret = Matrix4 { orientation: turret_ori, position: turret_pos };
    let transfer =
        entities::should_transfer_network_tank_turret_state(sending != 0, local_crew != 0);
    let frame =
        entities::build_commander_tank_turret_stabilization_frame(on_main != 0, &body, &turret);
    out.int("transfer", i64::from(transfer));
    out.floats(
        "frame",
        &[
            frame.aside.x,
            frame.aside.y,
            frame.aside.z,
            frame.up.x,
            frame.up.y,
            frame.up.z,
            frame.direction.x,
            frame.direction.y,
            frame.direction.z,
        ],
    );
}
