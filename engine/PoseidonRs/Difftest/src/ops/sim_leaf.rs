//! Difftest ops for `poseidon_world::sim` (`RemoteInterp` and `ClothObject`).

use std::path::Path;

use poseidon_core::math::{Matrix3, Matrix4, Vector3};
use poseidon_world::sim::{ClothObject, ClothParams, RemoteInterp, RemoteInterpParams};

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const OPS: &[Op] = &[REMOTE_INTERP, CLOTH_OBJECT];

pub const REMOTE_INTERP: Op =
    Op { name: "remote_interp", extension: "bin", seeds: ri_seeds, prepare: no_setup, run: ri_run };

pub const CLOTH_OBJECT: Op =
    Op { name: "cloth_object", extension: "bin", seeds: co_seeds, prepare: no_setup, run: co_run };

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

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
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

fn ri_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 1: ease -> converge -> clear -> snap -> zero/neg dt.
    {
        let mut b = Vec::new();
        let p = RemoteInterpParams::default();
        for v in [
            p.ease_speed_abs,
            p.ease_speed_rel,
            p.snap_dist_abs,
            p.snap_dist_rel,
            p.max_speed_change,
            p.max_ang_vel,
            p.converge_pos,
        ] {
            push_f32(&mut b, v);
        }
        // op 0: set_target(pos, speed, orient)
        b.push(0);
        push_vec3(&mut b, Vector3::new(2.0, 0.5, -1.0));
        push_vec3(&mut b, Vector3::new(1.0, 0.0, 0.5));
        push_mat3(&mut b, Matrix3::rotation_y(0.4));
        // op 2: step with dt = 0 and dt = -0.05
        for dt in [0.0_f32, -0.05_f32] {
            b.push(2);
            push_f32(&mut b, dt);
            push_vec3(&mut b, Vector3::ZERO);
            push_vec3(&mut b, Vector3::ZERO);
            push_mat3(&mut b, Matrix3::IDENTITY);
        }
        // Multiple easing steps.
        for i in 0..8 {
            b.push(2);
            push_f32(&mut b, 0.05);
            push_vec3(&mut b, Vector3::new(i as f32 * 0.2, 0.0, 0.0));
            push_vec3(&mut b, Vector3::new(0.2, 0.0, 0.1));
            push_mat3(&mut b, Matrix3::rotation_y(0.05 * i as f32));
        }
        // op 1: clear
        b.push(1);
        // Step with no target
        b.push(2);
        push_f32(&mut b, 0.1);
        push_vec3(&mut b, Vector3::new(1.0, 2.0, 3.0));
        push_vec3(&mut b, Vector3::ZERO);
        push_mat3(&mut b, Matrix3::IDENTITY);
        // Far target => snap
        b.push(0);
        push_vec3(&mut b, Vector3::new(50.0, 0.0, 0.0));
        push_vec3(&mut b, Vector3::ZERO);
        push_mat3(&mut b, Matrix3::rotation_x(0.3));
        b.push(2);
        push_f32(&mut b, 0.1);
        push_vec3(&mut b, Vector3::ZERO);
        push_vec3(&mut b, Vector3::ZERO);
        push_mat3(&mut b, Matrix3::IDENTITY);
        out.push(b);
    }

    // Randomized sequences.
    let mut rng = Rng::new(0x5eed_5111);
    for _ in 0..6 {
        let mut b = Vec::new();
        let p = RemoteInterpParams::default();
        for v in [
            p.ease_speed_abs,
            p.ease_speed_rel,
            p.snap_dist_abs,
            p.snap_dist_rel,
            p.max_speed_change,
            p.max_ang_vel,
            p.converge_pos,
        ] {
            push_f32(&mut b, v);
        }
        let ops = 10 + rng.below(15);
        for _ in 0..ops {
            let op = (rng.below(3)) as u8;
            b.push(op);
            match op {
                0 => {
                    let pos = Vector3::new(
                        (rng.below(1000) as f32 - 500.0) * 0.02,
                        (rng.below(1000) as f32 - 500.0) * 0.02,
                        (rng.below(1000) as f32 - 500.0) * 0.02,
                    );
                    let speed = Vector3::new(
                        (rng.below(1000) as f32 - 500.0) * 0.02,
                        (rng.below(1000) as f32 - 500.0) * 0.02,
                        (rng.below(1000) as f32 - 500.0) * 0.02,
                    );
                    let orient = Matrix3::rotation_y((rng.below(628) as f32) * 0.01);
                    push_vec3(&mut b, pos);
                    push_vec3(&mut b, speed);
                    push_mat3(&mut b, orient);
                }
                1 => {}
                2 => {
                    let dt = (rng.below(20) as f32) * 0.01;
                    let pos = Vector3::new(
                        (rng.below(1000) as f32 - 500.0) * 0.01,
                        (rng.below(1000) as f32 - 500.0) * 0.01,
                        (rng.below(1000) as f32 - 500.0) * 0.01,
                    );
                    let speed = Vector3::new(
                        (rng.below(1000) as f32 - 500.0) * 0.01,
                        (rng.below(1000) as f32 - 500.0) * 0.01,
                        (rng.below(1000) as f32 - 500.0) * 0.01,
                    );
                    let orient = Matrix3::rotation_y((rng.below(628) as f32) * 0.01);
                    push_f32(&mut b, dt);
                    push_vec3(&mut b, pos);
                    push_vec3(&mut b, speed);
                    push_mat3(&mut b, orient);
                }
                _ => unreachable!(),
            }
        }
        out.push(b);
    }

    Ok(out)
}

fn ri_run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let (
        Some(ease_speed_abs),
        Some(ease_speed_rel),
        Some(snap_dist_abs),
        Some(snap_dist_rel),
        Some(max_speed_change),
        Some(max_ang_vel),
        Some(converge_pos),
    ) = (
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
    let p = RemoteInterpParams {
        ease_speed_abs,
        ease_speed_rel,
        snap_dist_abs,
        snap_dist_rel,
        max_speed_change,
        max_ang_vel,
        converge_pos,
    };

    let mut interp = RemoteInterp::new();
    let mut step = 0usize;
    while let Some(op) = cur.read_u8() {
        if step >= 64 {
            break;
        }
        let key = format!("op{step}");
        step += 1;
        match op % 3 {
            0 => {
                let (Some(pos), Some(speed), Some(orient)) =
                    (cur.read_vec3(), cur.read_vec3(), cur.read_mat3())
                else {
                    return;
                };
                interp.set_target(pos, speed, orient);
                out.int(&format!("{key}.has"), i64::from(interp.has_target()));
            }
            1 => {
                interp.clear();
                out.int(&format!("{key}.has"), i64::from(interp.has_target()));
            }
            2 => {
                let (Some(dt), Some(pos), Some(speed), Some(orient)) =
                    (cur.read_f32(), cur.read_vec3(), cur.read_vec3(), cur.read_mat3())
                else {
                    return;
                };
                let r = interp.step(dt, pos, speed, orient, &p);
                out.floats(&format!("{key}.pos"), &[r.position.x, r.position.y, r.position.z]);
                out.floats(&format!("{key}.spd"), &[r.speed.x, r.speed.y, r.speed.z]);
                out.floats(
                    &format!("{key}.ori"),
                    &[
                        r.orientation.aside.x,
                        r.orientation.aside.y,
                        r.orientation.aside.z,
                        r.orientation.up.x,
                        r.orientation.up.y,
                        r.orientation.up.z,
                        r.orientation.direction.x,
                        r.orientation.direction.y,
                        r.orientation.direction.z,
                    ],
                );
                out.int(&format!("{key}.active"), i64::from(r.active));
                out.int(&format!("{key}.snapped"), i64::from(r.snapped));
                out.int(&format!("{key}.has"), i64::from(interp.has_target()));
            }
            _ => unreachable!(),
        }
    }
}

fn co_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    let cases = [
        (
            4,
            3,
            -0.5_f32,
            0.0_f32,
            2.0_f32,
            1.0_f32,
            0.02_f32,
            50.0_f32,
            1.0_f32,
            0.5_f32,
            1.0_f32,
            0.05_f32,
            Vector3::new(0.0, 0.0, 5.0),
        ),
        (
            5,
            4,
            0.0_f32,
            -0.5_f32,
            1.5_f32,
            1.2_f32,
            0.01_f32,
            30.0_f32,
            2.0_f32,
            1.5_f32,
            0.8_f32,
            0.03_f32,
            Vector3::new(3.0, 1.0, -4.0),
        ),
        (
            3,
            3,
            0.0_f32,
            0.0_f32,
            1.0_f32,
            1.0_f32,
            0.01_f32,
            10.0_f32,
            0.5_f32,
            0.2_f32,
            1.0_f32,
            0.0_f32,
            Vector3::ZERO,
        ),
    ];
    for (w, h, xmin, ymin, xsize, ysize, max_step, stretch, fric, wind_c, grav_c, sim_t, wind) in
        cases
    {
        let mut b = Vec::new();
        push_i32(&mut b, w);
        push_i32(&mut b, h);
        for v in [xmin, ymin, xsize, ysize, max_step, stretch, fric, wind_c, grav_c, sim_t] {
            push_f32(&mut b, v);
        }
        push_vec3(&mut b, wind);
        push_vec3(&mut b, Vector3::new(1.0, 2.0, 3.0));
        push_vec3(&mut b, Vector3::new(0.5, 0.0, -0.25));
        out.push(b);
    }
    Ok(out)
}

fn co_run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let (Some(w), Some(h)) = (cur.read_i32(), cur.read_i32()) else { return };
    if !(2..=16).contains(&w) || !(2..=16).contains(&h) {
        return;
    }
    let (
        Some(x_min),
        Some(y_min),
        Some(x_size),
        Some(y_size),
        Some(max_step),
        Some(stretch_coef),
        Some(fric_coef),
        Some(wind_coef),
        Some(grav_coef),
        Some(sim_t),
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
    let (Some(wind), Some(origin), Some(vel)) = (cur.read_vec3(), cur.read_vec3(), cur.read_vec3())
    else {
        return;
    };

    let max_step = if !max_step.is_finite() || max_step < 0.005 { 0.02 } else { max_step };
    let sim_t = if !sim_t.is_finite() { 0.0 } else { sim_t.clamp(-1.0, 0.5) };
    let params = ClothParams {
        x_min,
        y_min,
        x_size,
        y_size,
        max_step,
        stretch_coef,
        fric_coef,
        wind_coef,
        grav_coef,
    };
    let mut cloth = ClothObject::new(w as usize, h as usize, params);
    let m = Matrix4::translation(origin);
    cloth.init_pos(&m, vel);

    out.int("c00", i64::from(cloth.is_constraint(0, 0)));
    out.int("c10", i64::from(cloth.is_constraint(1, 0)));

    cloth.simulate(&m, vel, sim_t, wind, Vector3::ZERO);

    for &(qx, qy) in &[(0.0_f32, 0.0_f32), (0.5, 0.5), (1.0, 0.0), (1.0, 1.0)] {
        let p = cloth.get_position(qx, qy);
        let n = cloth.get_normal(qx, qy);
        out.floats(&format!("p_{qx}_{qy}"), &[p.x, p.y, p.z]);
        out.floats(&format!("n_{qx}_{qy}"), &[n.x, n.y, n.z]);
    }
}
