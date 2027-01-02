//! Difftest op for Round 5 `poseidon-world` slices:
//! - Terrain: `Geography.cpp` (`CalculateGradient`, `MaxGradient`), `Visibility.cpp` (`SensorUpdate::SetVisibility`)
//! - Simulation: `EnvTracker.cpp` (`SurroundTracker` density accumulation & movement threshold)
//! - Entities: `TankOrCar.cpp` (exhaust size & brake-light latch window)

use std::path::Path;

use poseidon_world::entities::{tank_brake_lights_on, tank_exhaust_size};
use poseidon_world::sim::{
    surround_tracker_density, surround_tracker_should_update, SurroundObstacle,
};
use poseidon_world::terrain::{calculate_gradient, max_gradient, sensor_set_visibility};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[WORLD_R5];

pub const WORLD_R5: Op = Op { name: "world_r5", extension: "bin", seeds, prepare: no_setup, run };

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
        Some(f32::from_bits(self.read_i32()? as u32))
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

fn push_terrain_seed(out: &mut Vec<Vec<u8>>, grad: f32, grad_x: f32, grad_z: f32, vis: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 0);
    push_f32(&mut b, grad);
    push_f32(&mut b, grad_x);
    push_f32(&mut b, grad_z);
    push_f32(&mut b, vis);
    out.push(b);
}

fn push_sim_seed(
    out: &mut Vec<Vec<u8>>,
    min_obstacle: f32,
    radius: f32,
    dist2_track: f32,
    obstacles: &[(f32, f32)],
) {
    let mut b = Vec::new();
    push_u8(&mut b, 1);
    push_f32(&mut b, min_obstacle);
    push_f32(&mut b, radius);
    push_f32(&mut b, dist2_track);
    push_i32(&mut b, obstacles.len() as i32);
    for &(obj_radius, dist2) in obstacles {
        push_f32(&mut b, obj_radius);
        push_f32(&mut b, dist2);
    }
    out.push(b);
}

fn push_entity_seed(out: &mut Vec<Vec<u8>>, mass: f32, last_pilot_brake_ms: i32, time_ms: i32) {
    let mut b = Vec::new();
    push_u8(&mut b, 2);
    push_f32(&mut b, mass);
    push_i32(&mut b, last_pilot_brake_ms);
    push_i32(&mut b, time_ms);
    out.push(b);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Terrain seeds: thresholds, negatives, diagonal max gradient, visibility clamps.
    for &(grad, gx, gz, vis) in &[
        (0.0, 0.0, 0.0, 0.0),
        (-0.049, 1.0, 0.0, -0.5),
        (0.05_f64 as f32, 0.0, 1.0, 0.25),
        (-0.10_f64 as f32, 1.0, 1.0, 0.5),
        (0.15_f64 as f32, 0.3, 0.7, 0.75),
        (0.25_f64 as f32, 0.5, 0.5, 1.0),
        (0.40_f64 as f32, 2.0, 0.1, 1.5),
        (0.60_f64 as f32, -1.0, -2.0, 10.0),
        (0.95_f64 as f32, 0.001, 0.002, -10.0),
    ] {
        push_terrain_seed(&mut out, grad, gx, gz, vis);
    }

    // Simulation seeds: empty, filtered, close dist2<=1, far InvSqrt, saturation at 0.90.
    push_sim_seed(&mut out, 1.0, 20.0, 0.0, &[]);
    push_sim_seed(&mut out, 1.0, 20.0, 4.0, &[(0.5, 0.0), (5.0, 400.1)]);
    push_sim_seed(&mut out, 1.0, 20.0, 4.01, &[(1.0, 0.5)]);
    push_sim_seed(&mut out, 0.5, 30.0, 9.0, &[(2.5, 16.0), (1.0, 9.0), (8.0, 100.0)]);
    push_sim_seed(&mut out, 1.0, 50.0, 25.01, &[(10.0, 0.0), (10.0, 2.0), (10.0, 4.0)]);

    // Entity seeds: exhaust size clamps & brake-light latch window boundaries.
    for &(mass, brake_ms, time_ms) in &[
        (0.0, 1000, 1000),
        (-5000.0, 601, 1000),
        (4800.0, 600, 1000),
        (16000.0, 599, 1000),
        (32000.0, 0, 1000),
        (48000.0, -500, 0),
        (100000.0, 5000, 5400),
    ] {
        push_entity_seed(&mut out, mass, brake_ms, time_ms);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_terrain(&mut cur, out),
        1 => run_sim(&mut cur, out),
        2 => run_entities(&mut cur, out),
        _ => {}
    }
}

fn run_terrain(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(grad), Some(gx), Some(gz), Some(vis)) =
        (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
    else {
        return;
    };
    out.int("grad_class", i64::from(calculate_gradient(grad)));
    let mg = max_gradient(gx, gz);
    out.floats("max_grad", &[mg]);
    out.int("max_grad_bits", i64::from(mg.to_bits()));
    let scaled = vis * 255.0_f32;
    if (-2_147_483_648.0_f32..2_147_483_648.0_f32).contains(&scaled) {
        out.int("vis8", i64::from(sensor_set_visibility(vis)));
    }
}

fn run_sim(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(min_obstacle), Some(radius), Some(dist2_track), Some(count)) =
        (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_i32())
    else {
        return;
    };
    if !(0..=64).contains(&count) {
        return;
    }
    let mut obs = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let (Some(obj_radius), Some(dist2)) = (cur.read_f32(), cur.read_f32()) else { return };
        obs.push(SurroundObstacle { obj_radius, dist2 });
    }
    let density = surround_tracker_density(min_obstacle, radius, &obs);
    out.floats("density", &[density]);
    out.int("density_bits", i64::from(density.to_bits()));
    out.int("should_update", i64::from(surround_tracker_should_update(dist2_track, radius)));
}

fn run_entities(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(mass), Some(brake_ms), Some(time_ms)) =
        (cur.read_f32(), cur.read_i32(), cur.read_i32())
    else {
        return;
    };
    let exhaust = tank_exhaust_size(mass);
    out.floats("exhaust", &[exhaust]);
    out.int("exhaust_bits", i64::from(exhaust.to_bits()));
    out.int("brake_on", i64::from(tank_brake_lights_on(brake_ms, time_ms)));
}
