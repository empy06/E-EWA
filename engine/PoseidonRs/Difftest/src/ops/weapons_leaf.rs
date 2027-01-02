//! Difftest op for `poseidon_world::weapons` (`RecoilFunction` and `Dammage` leaf math).

use std::path::Path;

use poseidon_core::math::Matrix4;
use poseidon_world::weapons::{
    self, calc_damage, calc_direct_avg_damage, calc_direct_damage_range, calc_indirect_avg_damage,
    damage_regions_repair, RecoilItem,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const WEAPONS_LEAF: Op =
    Op { name: "weapons_leaf", extension: "bin", seeds, prepare: no_setup, run };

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
        let bits = self.read_i32()? as u32;
        let v = f32::from_bits(bits);
        Some(if v.is_finite() { v } else { 0.0 })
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

fn push_mat4(buf: &mut Vec<u8>, m: &Matrix4) {
    for v in [
        m.orientation.aside.x,
        m.orientation.aside.y,
        m.orientation.aside.z,
        m.orientation.up.x,
        m.orientation.up.y,
        m.orientation.up.z,
        m.orientation.direction.x,
        m.orientation.direction.y,
        m.orientation.direction.z,
        m.position.x,
        m.position.y,
        m.position.z,
    ] {
        push_f32(buf, v);
    }
}

fn dump_mat4(out: &mut Dump, key: &str, m: &Matrix4) {
    out.floats(
        key,
        &[
            m.orientation.aside.x,
            m.orientation.aside.y,
            m.orientation.aside.z,
            m.orientation.up.x,
            m.orientation.up.y,
            m.orientation.up.z,
            m.orientation.direction.x,
            m.orientation.direction.y,
            m.orientation.direction.z,
            m.position.x,
            m.position.y,
            m.position.z,
        ],
    );
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 1: Empty queue + damage edge cases.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0); // 0 recoil items
        push_f32(&mut b, 0.0); // query time
        push_f32(&mut b, 0.5); // factor < 1
        push_mat4(&mut b, &Matrix4::IDENTITY);
        push_i32(&mut b, 0); // ff index
                             // Damage params
        push_f32(&mut b, 1.0); // distance2 <= val_range2
        push_f32(&mut b, 4.0); // val_range2
        push_f32(&mut b, 16.0); // direct val
        push_f32(&mut b, -1.0); // direct val_range
        push_f32(&mut b, 2.0); // obj_radius
        push_f32(&mut b, 1e-4); // indirect val (min_dmg * val <= 1e-3)
        push_f32(&mut b, 5.0); // indirect val_range
        push_f32(&mut b, 9.0); // dist2_to_center
        push_f32(&mut b, 0.2); // repair total
        push_f32(&mut b, 0.5); // repair amount (clamps to 0)
        out.push(b);
    }

    // Seed 2: 1-item queue + factor >= 1 + direct damage val_range == 0 + repair clamp to 1.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_f32(&mut b, 0.2);
        push_f32(&mut b, 0.05);
        push_f32(&mut b, 0.15);
        push_f32(&mut b, 0.1);
        push_f32(&mut b, 1.0);
        push_mat4(&mut b, &Matrix4::translation(poseidon_core::math::Vector3::new(1.0, 2.0, 3.0)));
        push_i32(&mut b, 0);
        push_f32(&mut b, 9.0); // distance2 > val_range2
        push_f32(&mut b, 4.0);
        push_f32(&mut b, 10.0); // direct val
        push_f32(&mut b, 0.0); // obsolete direct val_range == 0
        push_f32(&mut b, 3.0); // obj_radius
        push_f32(&mut b, 10.0); // indirect val
        push_f32(&mut b, 5.0); // indirect val_range
        push_f32(&mut b, 16.0); // dist2_to_center
        push_f32(&mut b, 0.6); // repair total
        push_f32(&mut b, -0.8); // repair amount (clamps to 1)
        out.push(b);
    }

    // Seed 3: Multi-item queue, time between keyframes, factor < 1.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 4);
        for (dt, off, ang) in [
            (0.0_f32, 0.0_f32, 0.0_f32),
            (0.05, 0.04, 0.12),
            (0.12, -0.01, -0.05),
            (0.25, 0.0, 0.0),
        ] {
            push_f32(&mut b, dt);
            push_f32(&mut b, off);
            push_f32(&mut b, ang);
        }
        push_f32(&mut b, 0.08); // between keyframe 1 and 2
        push_f32(&mut b, 0.35); // factor < 1
        push_mat4(
            &mut b,
            &Matrix4 {
                orientation: poseidon_core::math::Matrix3::rotation_y(0.25),
                position: poseidon_core::math::Vector3::new(0.5, -0.25, 1.5),
            },
        );
        push_i32(&mut b, 1);
        push_f32(&mut b, 4.0); // distance2 == val_range2
        push_f32(&mut b, 4.0);
        push_f32(&mut b, 1e-4); // direct avg_damage <= 1e-3
        push_f32(&mut b, -0.5);
        push_f32(&mut b, 2.0);
        push_f32(&mut b, 0.002); // indirect avg_damage edge near 1e-3
        push_f32(&mut b, 2.0);
        push_f32(&mut b, 25.0);
        push_f32(&mut b, 0.75);
        push_f32(&mut b, 0.3);
        out.push(b);
    }

    // Seed 4: Multi-item queue, time after last keyframe, factor >= 1.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        for (dt, off, ang) in [(0.0_f32, 0.0_f32, 0.0_f32), (0.1, 0.08, 0.3), (0.2, 0.0, 0.0)] {
            push_f32(&mut b, dt);
            push_f32(&mut b, off);
            push_f32(&mut b, ang);
        }
        push_f32(&mut b, 0.3); // at end
        push_f32(&mut b, 1.25); // factor >= 1
        push_mat4(&mut b, &Matrix4::IDENTITY);
        push_i32(&mut b, 2);
        push_f32(&mut b, 100.0);
        push_f32(&mut b, 2.5);
        push_f32(&mut b, 25.0);
        push_f32(&mut b, -1.5);
        push_f32(&mut b, 4.0);
        push_f32(&mut b, 50.0);
        push_f32(&mut b, 6.0);
        push_f32(&mut b, 4.0); // dist < obj_radius
        push_f32(&mut b, 0.9);
        push_f32(&mut b, 0.9);
        out.push(b);
    }

    // Seed 5: Multi-item queue, time at exact middle keyframe, factor == 1.0, out-of-range ff index.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        for (dt, off, ang) in [(0.0_f32, 0.0_f32, 0.0_f32), (0.1, 0.06, -0.2), (0.15, 0.0, 0.0)] {
            push_f32(&mut b, dt);
            push_f32(&mut b, off);
            push_f32(&mut b, ang);
        }
        push_f32(&mut b, 0.1); // exact keyframe 1
        push_f32(&mut b, 1.0); // factor == 1
        push_mat4(&mut b, &Matrix4::IDENTITY);
        push_i32(&mut b, 5); // past end
        push_f32(&mut b, 0.0);
        push_f32(&mut b, 1.0);
        push_f32(&mut b, 4.0);
        push_f32(&mut b, -0.25);
        push_f32(&mut b, 1.0);
        push_f32(&mut b, 0.0015); // triggers min_dmg * val > 1e-3, but avg_dmg may be <= 1e-3
        push_f32(&mut b, 1.0);
        push_f32(&mut b, 16.0);
        push_f32(&mut b, 0.1);
        push_f32(&mut b, 0.05);
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(n_raw) = cur.read_u8() else { return };
    let n = usize::from(n_raw.min(16));

    let mut queue: Vec<RecoilItem> = Vec::with_capacity(n);
    for _ in 0..n {
        let (Some(dt), Some(off), Some(ang)) = (cur.read_f32(), cur.read_f32(), cur.read_f32())
        else {
            return;
        };
        let dt_safe = if dt > 0.001 { dt } else { 0.01 };
        let prev = queue.last().map(|item| item.time);
        queue.push(weapons::recoil_make_item(prev, dt_safe, off, ang));
    }

    let (Some(q_time), Some(factor)) = (cur.read_f32(), cur.read_f32()) else { return };
    let mut mat_floats = [0.0_f32; 12];
    for slot in &mut mat_floats {
        let Some(v) = cur.read_f32() else { return };
        *slot = v;
    }
    let mut mat = Matrix4 {
        orientation: poseidon_core::math::Matrix3 {
            aside: poseidon_core::math::Vector3::new(mat_floats[0], mat_floats[1], mat_floats[2]),
            up: poseidon_core::math::Vector3::new(mat_floats[3], mat_floats[4], mat_floats[5]),
            direction: poseidon_core::math::Vector3::new(
                mat_floats[6],
                mat_floats[7],
                mat_floats[8],
            ),
        },
        position: poseidon_core::math::Vector3::new(mat_floats[9], mat_floats[10], mat_floats[11]),
    };

    let Some(ff_idx_raw) = cur.read_i32() else { return };
    let ff_idx = ff_idx_raw.clamp(0, 32) as usize;

    let (
        Some(dist2),
        Some(val_range2),
        Some(dir_val),
        Some(dir_val_range),
        Some(obj_radius_raw),
        Some(ind_val),
        Some(ind_val_range_raw),
        Some(dist2_to_center_raw),
        Some(repair_total),
        Some(repair_amount),
    ) = (
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
    )
    else {
        return;
    };

    // Guard against divide-by-zero / negative sqrt in fuzz-mutated inputs.
    let obj_radius = if obj_radius_raw.abs() < 1e-4 { 1.0 } else { obj_radius_raw.abs() };
    let ind_val_range = ind_val_range_raw.abs();
    let dist2_to_center = dist2_to_center_raw.abs();
    let dir_val_safe = dir_val.abs();

    out.int("q.len", queue.len() as i64);
    for (i, item) in queue.iter().enumerate() {
        let (t, amp) = weapons::recoil_get_ff_edge(&queue, i);
        out.float(&format!("q{i}.t"), t);
        out.float(&format!("q{i}.amp"), amp);
        let _ = item;
    }

    weapons::recoil_apply(&queue, q_time, &mut mat, factor);
    dump_mat4(out, "apply.mat", &mat);
    out.float("rot_x", weapons::recoil_get_rot_x(&queue, q_time));
    out.int("terminated", i64::from(weapons::recoil_get_terminated(&queue, q_time)));

    let (edge_t, edge_amp) = weapons::recoil_get_ff_edge(&queue, ff_idx);
    out.floats("ff_edge", &[edge_t, edge_amp]);

    let (ramp_ok, ramp) = weapons::recoil_get_ff_ramp(&queue, ff_idx);
    out.int("ff_ramp.ok", i64::from(ramp_ok));
    out.floats(
        "ff_ramp",
        &[ramp.start_time, ramp.duration, ramp.beg_amplitude, ramp.end_amplitude],
    );

    out.float("calc_damage", calc_damage(dist2, val_range2));
    out.float("direct_range", calc_direct_damage_range(dir_val_safe));
    out.float("direct_avg", calc_direct_avg_damage(dir_val, dir_val_range, obj_radius));
    out.float(
        "indirect_avg",
        calc_indirect_avg_damage(ind_val, ind_val_range, obj_radius, dist2_to_center),
    );
    out.float("repair", damage_regions_repair(repair_total, repair_amount));
}
