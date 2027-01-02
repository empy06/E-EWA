//! Simulation leaf math: `RemoteInterp` and `ClothObject`.
//!
//! Exact bit-for-bit ports of:
//! - `engine/Poseidon/World/Simulation/RemoteInterp.{hpp,cpp}`
//! - `engine/Poseidon/World/Simulation/Cloth/ClothObject.{h,cpp}`

use poseidon_core::math::{inv_sqrt, round, saturate, smaller, Matrix3, Matrix4, Vector3};

/// Gravitational acceleration constant from `ClothObject.cpp` (`G_CONST`).
pub const G_CONST: f32 = 9.8066_f32;

/// Tunables for [`RemoteInterp`], matching `Poseidon::RemoteInterpParams`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemoteInterpParams {
    pub ease_speed_abs: f32,
    pub ease_speed_rel: f32,
    pub snap_dist_abs: f32,
    pub snap_dist_rel: f32,
    pub max_speed_change: f32,
    pub max_ang_vel: f32,
    pub converge_pos: f32,
}

impl Default for RemoteInterpParams {
    fn default() -> Self {
        Self {
            ease_speed_abs: 3.0_f32,
            ease_speed_rel: 0.33_f32,
            snap_dist_abs: 10.0_f32,
            snap_dist_rel: 0.5_f32,
            max_speed_change: 19.62_f32,
            max_ang_vel: 2.0_f32,
            converge_pos: 0.01_f32,
        }
    }
}

/// Output of [`RemoteInterp::step`], matching `Poseidon::RemoteInterpResult`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemoteInterpResult {
    pub position: Vector3,
    pub speed: Vector3,
    pub orientation: Matrix3,
    pub active: bool,
    pub snapped: bool,
}

impl Default for RemoteInterpResult {
    fn default() -> Self {
        Self {
            position: Vector3::ZERO,
            speed: Vector3::ZERO,
            orientation: Matrix3::default(),
            active: false,
            snapped: false,
        }
    }
}

/// Per-entity smoother matching `Poseidon::RemoteInterp`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemoteInterp {
    has_target: bool,
    target_pos: Vector3,
    target_speed: Vector3,
    target_orient: Matrix3,
}

impl Default for RemoteInterp {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoteInterp {
    pub const fn new() -> Self {
        Self {
            has_target: false,
            target_pos: Vector3::ZERO,
            target_speed: Vector3::ZERO,
            target_orient: Matrix3::IDENTITY,
        }
    }

    /// Record the latest authoritative state received from the server.
    pub fn set_target(&mut self, pos: Vector3, speed: Vector3, orient: Matrix3) {
        self.target_pos = pos;
        self.target_speed = speed;
        self.target_orient = orient;
        self.has_target = true;
    }

    /// Drop any pending correction.
    pub fn clear(&mut self) {
        self.has_target = false;
    }

    pub fn has_target(&self) -> bool {
        self.has_target
    }

    pub fn target_position(&self) -> Vector3 {
        self.target_pos
    }

    pub fn target_speed(&self) -> Vector3 {
        self.target_speed
    }

    pub fn target_orient(&self) -> Matrix3 {
        self.target_orient
    }

    /// Advance one simulation step, matching `RemoteInterp::Step` bit-for-bit.
    pub fn step(
        &mut self,
        delta_t: f32,
        cur_pos: Vector3,
        cur_speed: Vector3,
        cur_orient: Matrix3,
        p: &RemoteInterpParams,
    ) -> RemoteInterpResult {
        let mut r = RemoteInterpResult {
            position: cur_pos,
            speed: cur_speed,
            orientation: cur_orient,
            active: false,
            snapped: false,
        };

        if !self.has_target || delta_t <= 0.0_f32 {
            return r;
        }

        // Dead-reckon the target forward so the eased entity chases where the server
        // unit is now, not where it was when the packet was sent.
        self.target_pos += self.target_speed * delta_t;

        let err = self.target_pos - cur_pos;
        let dist = err.size();
        let obj_speed = cur_speed.size();

        let snap_dist = p.snap_dist_abs + p.snap_dist_rel * obj_speed;
        if dist > snap_dist {
            r.position = self.target_pos;
            r.speed = self.target_speed;
            r.orientation = self.target_orient;
            r.active = true;
            r.snapped = true;
            self.has_target = false;
            return r;
        }

        let mut converged = true;

        // Position: step toward the target, capped per frame.
        if dist > p.converge_pos {
            let max_step = (p.ease_speed_abs + p.ease_speed_rel * obj_speed) * delta_t;
            let move_dist = smaller(max_step, dist);
            r.position = cur_pos + err * (move_dist / dist);
            r.active = true;
            if move_dist < dist {
                converged = false;
            }
        } else {
            r.position = self.target_pos;
        }

        // Velocity: ease toward the target speed, capped.
        let mut s_dif = self.target_speed - cur_speed;
        let max_speed_step = p.max_speed_change * delta_t;
        if s_dif.square_size() > max_speed_step * max_speed_step {
            s_dif = s_dif.normalized() * max_speed_step;
            converged = false;
        }
        if s_dif.square_size() > 0.0_f32 {
            r.speed = cur_speed + s_dif;
            r.active = true;
        }

        // Orientation: ease toward the target, capped per frame.
        let mut o_change = self.target_orient - cur_orient;
        // Match Matrix3P::Distance2(M3ZeroP) addition order: dir + up + aside.
        let o_scale2 = (o_change.direction.distance2(Vector3::ZERO)
            + o_change.up.distance2(Vector3::ZERO))
            + o_change.aside.distance2(Vector3::ZERO);
        let min_ang_eps = 1e-3_f32;
        if o_scale2 > min_ang_eps * min_ang_eps {
            let max_ang_step = p.max_ang_vel * delta_t;
            if o_scale2 > max_ang_step * max_ang_step {
                o_change = o_change * (inv_sqrt(o_scale2) * max_ang_step);
                converged = false;
            }
            let new_orient = cur_orient + o_change;
            r.orientation = Matrix3::from_direction_and_up(new_orient.direction, new_orient.up);
            r.active = true;
        }

        if converged {
            self.has_target = false;
        }
        r
    }
}

/// Single cloth simulation vertex, matching `Poseidon::ClothKnot`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClothKnot {
    pub pos: Vector3,
    pub vel: Vector3,
    pub norm: Vector3,
}

/// Simulation parameters for [`ClothObject`] / free cloth helpers.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClothParams {
    pub x_min: f32,
    pub y_min: f32,
    pub x_size: f32,
    pub y_size: f32,
    pub max_step: f32,
    pub stretch_coef: f32,
    pub fric_coef: f32,
    pub wind_coef: f32,
    pub grav_coef: f32,
}

struct Neighbourh {
    dx: i32,
    dy: i32,
    factor: f32,
}

const NEIGHBOURHS: [Neighbourh; 8] = [
    Neighbourh { dx: -1, dy: 0, factor: 1.0_f32 },
    Neighbourh { dx: 1, dy: 0, factor: 1.0_f32 },
    Neighbourh { dx: 0, dy: -1, factor: 1.0_f32 },
    Neighbourh { dx: 0, dy: 1, factor: 1.0_f32 },
    Neighbourh { dx: -1, dy: -1, factor: 0.5_f32 },
    Neighbourh { dx: 1, dy: 1, factor: 0.5_f32 },
    Neighbourh { dx: -1, dy: 1, factor: 0.5_f32 },
    Neighbourh { dx: 1, dy: -1, factor: 0.5_f32 },
];

const NORM_NEIGHBOURHS: [(i32, i32, i32, i32); 4] =
    [(-1, 0, 0, 1), (0, 1, 1, 0), (1, 0, 0, -1), (0, -1, -1, 0)];

/// Exact port of `ClothObject::InitPos` operating on a raw knot grid (`y * w + x`).
#[allow(clippy::too_many_arguments)]
pub fn cloth_init_pos(
    knots: &mut [ClothKnot],
    w: usize,
    h: usize,
    x_min: f32,
    y_min: f32,
    x_size: f32,
    y_size: f32,
    pos: &Matrix4,
    vel: Vector3,
) {
    if w < 2 || h < 2 || knots.len() < w * h {
        return;
    }
    let x_grid = x_size / (w - 1) as f32;
    let y_grid = y_size / (h - 1) as f32;
    let norm = pos.rotate(Vector3::ASIDE);
    for y in 0..h {
        for x in 0..w {
            let rel_pos = Vector3::new(x as f32 * x_grid + x_min, y as f32 * y_grid + y_min, 0.0);
            let knot = &mut knots[y * w + x];
            knot.pos = pos.transform(rel_pos);
            knot.vel = vel;
            knot.norm = norm;
        }
    }
}

/// Exact port of the physics body of `ClothObject::Simulate` (after the `EnableVisualEffects`
/// gate) operating on a raw knot grid (`y * w + x`).
#[allow(clippy::too_many_arguments)]
pub fn cloth_simulate(
    knots: &mut [ClothKnot],
    w: usize,
    h: usize,
    params: &ClothParams,
    pos: &Matrix4,
    velocity: Vector3,
    mut time: f32,
    wind: Vector3,
    _inertia: Vector3,
) {
    if w < 2 || h < 2 || knots.len() < w * h || params.max_step <= 0.0_f32 {
        return;
    }
    let n_knots = w * h;
    let mut accel = vec![Vector3::ZERO; n_knots];
    let grav = Vector3::new(0.0, -G_CONST * params.grav_coef, 0.0);

    let x_grid = params.x_size / (w - 1) as f32;
    let y_grid = params.y_size / (h - 1) as f32;
    let w_i = w as i32;
    let h_i = h as i32;

    while time > 0.0_f32 {
        let max_step = params.max_step;
        let step = smaller(time, max_step);
        time -= max_step;

        accel.fill(grav);

        for y in 0..h_i {
            for x in 0..w_i {
                let offset = (y * w_i + x) as usize;
                let knot_pos = knots[offset].pos;
                let knot_vel = knots[offset].vel;
                let knot_norm = knots[offset].norm;

                for nb in &NEIGHBOURHS {
                    let xn = x + nb.dx;
                    let yn = y + nb.dy;
                    if xn < 0 || xn >= w_i || yn < 0 || yn >= h_i {
                        continue;
                    }
                    let xd_g = nb.dx as f32 * x_grid;
                    let yd_g = nb.dy as f32 * y_grid;
                    let reg_dist2 = xd_g * xd_g + yd_g * yd_g;
                    let n_knot = knots[(yn * w_i + xn) as usize];

                    let n_factor = nb.factor;
                    let dir = n_knot.pos - knot_pos;
                    let dist2 = dir.square_size();

                    let reg_dist = reg_dist2 * inv_sqrt(reg_dist2);
                    let min_dist = 1e-3_f32;
                    let inv_dist = if dist2 > min_dist * min_dist {
                        inv_sqrt(dist2)
                    } else {
                        1.0_f32 / min_dist
                    };
                    let dist = dist2 * inv_dist;

                    let mut diff = dist - reg_dist;
                    diff = saturate(diff, -reg_dist * 20.0_f32, reg_dist * 20.0_f32);
                    accel[offset] += dir * (inv_dist * diff * params.stretch_coef * n_factor);

                    let vel_diff = n_knot.vel - knot_vel;
                    accel[offset] += vel_diff * (params.fric_coef * n_factor);
                }

                let air_diff = wind - knot_vel;
                if f64::from(air_diff.square_size()) > 1e-3_f64 * 1e-3_f64 {
                    let air_diff_dir = air_diff.normalized();
                    let wind_cos_angle = air_diff_dir.dot(knot_norm);
                    accel[offset] += air_diff * (params.wind_coef * wind_cos_angle.abs());
                }
            }
        }

        for i in 0..n_knots {
            let knot = &mut knots[i];
            let vel_delta = accel[i] * step;
            let mid_vel = knot.vel + vel_delta * 0.5_f32;
            knot.vel += vel_delta;
            knot.pos += mid_vel * step;
        }

        // Constrained points are all with x == 0.
        for y in 0..h {
            let offset = y * w;
            let rel_pos = Vector3::new(params.x_min, y as f32 * y_grid + params.y_min, 0.0);
            let knot = &mut knots[offset];
            knot.pos = pos.transform(rel_pos);
            knot.vel = velocity;
            accel[offset] = Vector3::ZERO;
        }

        // Fixup / limit velocity loop.
        let min_dist_factor = 0.9_f32;
        let max_dist_factor = 1.1_f32;
        let max_velocity = 10.0_f32;
        let max_allowed = x_grid * max_dist_factor;
        let min_allowed = x_grid * min_dist_factor;
        let max_allowed2 = max_allowed * max_allowed;
        let min_allowed2 = min_allowed * min_allowed;
        let max_velocity2 = max_velocity * max_velocity;

        for y in 0..h {
            for x in 1..w {
                let offset = y * w + x;
                let p_pos = knots[offset - 1].pos;
                let knot = &mut knots[offset];
                let dir = knot.pos - p_pos;
                let dist2 = dir.square_size();

                if dist2 > max_allowed2 {
                    knot.pos = p_pos + dir * (x_grid * max_dist_factor * inv_sqrt(dist2));
                } else if dist2 < min_allowed2 {
                    knot.pos = p_pos + dir * (x_grid * min_dist_factor * inv_sqrt(dist2));
                }

                let dir_vel = knot.vel - velocity;
                let dist_vel2 = dir_vel.square_size();
                if dist_vel2 > max_velocity2 {
                    knot.vel = velocity + dir_vel * (inv_sqrt(dist_vel2) * max_velocity);
                }
            }
        }

        // Recalculate normals.
        let min_norm2 = 0.001_f64 * 0.001_f64;
        for y in 0..h_i {
            for x in 0..w_i {
                let offset = (y * w_i + x) as usize;
                let knot_pos = knots[offset].pos;
                let mut norm = Vector3::ZERO;
                for &(dx1, dy1, dx2, dy2) in &NORM_NEIGHBOURHS {
                    let nx1 = x + dx1;
                    let ny1 = y + dy1;
                    let nx2 = x + dx2;
                    let ny2 = y + dy2;
                    if nx1 < 0 || nx1 >= w_i || ny1 < 0 || ny1 >= h_i {
                        continue;
                    }
                    if nx2 < 0 || nx2 >= w_i || ny2 < 0 || ny2 >= h_i {
                        continue;
                    }
                    let n1_dif = knots[(ny1 * w_i + nx1) as usize].pos - knot_pos;
                    let n2_dif = knots[(ny2 * w_i + nx2) as usize].pos - knot_pos;
                    norm += n1_dif.cross(n2_dif);
                }
                knots[offset].norm = if f64::from(norm.square_size()) > min_norm2 {
                    norm.normalized()
                } else {
                    Vector3::UP
                };
            }
        }
    }
}

/// Exact port of `ClothObject::SetKnot`.
///
/// Note: C++ truncates `(int)x, (int)y` and does not assign `norm`.
#[allow(clippy::too_many_arguments)]
pub fn cloth_set_knot(
    knots: &mut [ClothKnot],
    w: usize,
    h: usize,
    x: f32,
    y: f32,
    pos: Vector3,
    vel: Vector3,
    _norm: Vector3,
) {
    let xi = x as i32;
    let yi = y as i32;
    if xi < 0 || yi < 0 || xi >= w as i32 || yi >= h as i32 {
        return;
    }
    let idx = yi as usize * w + xi as usize;
    if let Some(knot) = knots.get_mut(idx) {
        knot.pos = pos;
        knot.vel = vel;
    }
}

/// Exact port of `ClothObject::IsConstraint`.
#[inline]
pub fn cloth_is_constraint(x: i32, _y: i32) -> bool {
    x == 0
}

fn clamp_int(v: i32, min: i32, max: i32) -> i32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// Exact port of `ClothObject::GetPosition`.
pub fn cloth_get_position(knots: &[ClothKnot], w: usize, h: usize, x: f32, y: f32) -> Vector3 {
    if w == 0 || h == 0 || knots.len() < w * h {
        return Vector3::ZERO;
    }
    let x_int = clamp_int(round(x * (w - 1) as f32), 0, (w - 1) as i32) as usize;
    let y_int = clamp_int(round(y * (h - 1) as f32), 0, (h - 1) as i32) as usize;
    knots[y_int * w + x_int].pos
}

/// Port of `ClothObject::GetNormal`.
///
/// DIVERGENCE: C++ calls `saturate(yInt, 0, _knots.H())` which allows an out-of-bounds read at
/// `yInt == _knots.H()`; we clamp to `h - 1` so safe Rust cannot panic or read out of bounds.
pub fn cloth_get_normal(knots: &[ClothKnot], w: usize, h: usize, x: f32, y: f32) -> Vector3 {
    if w == 0 || h == 0 || knots.len() < w * h {
        return Vector3::ZERO;
    }
    let x_int = clamp_int(round(x * (w - 1) as f32), 0, (w - 1) as i32) as usize;
    let y_int = clamp_int(round(y * (h - 1) as f32), 0, (h - 1) as i32) as usize;
    knots[y_int * w + x_int].norm
}

/// Owned wrapper matching `Poseidon::ClothObject` for Rust callers and tests.
#[derive(Clone, Debug, PartialEq)]
pub struct ClothObject {
    knots: Vec<ClothKnot>,
    w: usize,
    h: usize,
    pub params: ClothParams,
}

impl ClothObject {
    pub fn new(w: usize, h: usize, params: ClothParams) -> Self {
        Self { knots: vec![ClothKnot::default(); w * h], w, h, params }
    }

    pub fn width(&self) -> usize {
        self.w
    }

    pub fn height(&self) -> usize {
        self.h
    }

    pub fn knots(&self) -> &[ClothKnot] {
        &self.knots
    }

    pub fn init_pos(&mut self, pos: &Matrix4, vel: Vector3) {
        cloth_init_pos(
            &mut self.knots,
            self.w,
            self.h,
            self.params.x_min,
            self.params.y_min,
            self.params.x_size,
            self.params.y_size,
            pos,
            vel,
        );
    }

    pub fn simulate(
        &mut self,
        pos: &Matrix4,
        velocity: Vector3,
        time: f32,
        wind: Vector3,
        inertia: Vector3,
    ) {
        cloth_simulate(
            &mut self.knots,
            self.w,
            self.h,
            &self.params,
            pos,
            velocity,
            time,
            wind,
            inertia,
        );
    }

    pub fn get_position(&self, x: f32, y: f32) -> Vector3 {
        cloth_get_position(&self.knots, self.w, self.h, x, y)
    }

    pub fn get_normal(&self, x: f32, y: f32) -> Vector3 {
        cloth_get_normal(&self.knots, self.w, self.h, x, y)
    }

    pub fn set_knot(&mut self, x: f32, y: f32, pos: Vector3, vel: Vector3, norm: Vector3) {
        cloth_set_knot(&mut self.knots, self.w, self.h, x, y, pos, vel, norm);
    }

    pub fn is_constraint(&self, x: i32, y: i32) -> bool {
        cloth_is_constraint(x, y)
    }
}

/// Obstacle entry for [`surround_tracker_density`], matching the per-object fields read in
/// `SurroundTracker::Update` (`engine/Poseidon/World/Simulation/EnvTracker.cpp`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurroundObstacle {
    pub obj_radius: f32,
    pub dist2: f32,
}

/// Single accumulation step of `SurroundTracker::Update` in
/// `engine/Poseidon/World/Simulation/EnvTracker.cpp`.
///
/// Exact C++ operation order and promotion rules:
/// - `obj_radius < min_obstacle` or `dist2 > radius2` skips the obstacle.
/// - `saturateMax(objRadius, minObstacle * 4)` in `f32`.
/// - `invDist = dist2 > 1 ? InvSqrt(dist2) : 1` in `f32`.
/// - `total = (f64(total) + f64(objRadius * invDist) * 0.2) as f32`.
#[inline]
pub fn surround_tracker_accumulate_step(
    total: f32,
    mut obj_radius: f32,
    dist2: f32,
    radius2: f32,
    min_obstacle: f32,
) -> f32 {
    if obj_radius < min_obstacle || dist2 > radius2 {
        return total;
    }
    let min_scaled = min_obstacle * 4.0_f32;
    if obj_radius < min_scaled {
        obj_radius = min_scaled;
    }
    let inv_dist = if dist2 > 1.0_f32 { inv_sqrt(dist2) } else { 1.0_f32 };
    let rel_size = obj_radius * inv_dist;
    (f64::from(total) + f64::from(rel_size) * 0.2_f64) as f32
}

/// Full density accumulation and final `saturateMin(total, 0.90)` clamp matching
/// `SurroundTracker::Update` in `engine/Poseidon/World/Simulation/EnvTracker.cpp`.
pub fn surround_tracker_density(
    min_obstacle: f32,
    radius: f32,
    obstacles: &[SurroundObstacle],
) -> f32 {
    let radius2 = radius * radius;
    let mut total = 0.0_f32;
    for obs in obstacles {
        total = surround_tracker_accumulate_step(
            total,
            obs.obj_radius,
            obs.dist2,
            radius2,
            min_obstacle,
        );
    }
    if total > 0.90_f32 {
        total = 0.90_f32;
    }
    total
}

/// Movement threshold check matching `SurroundTracker::Track` in
/// `engine/Poseidon/World/Simulation/EnvTracker.cpp`:
/// `dist2 > Square(radius * 0.1)`.
#[inline]
pub fn surround_tracker_should_update(dist2: f32, radius: f32) -> bool {
    let thresh = f64::from(radius) * 0.1_f64;
    f64::from(dist2) > thresh * thresh
}

/// Apply friction to acceleration vector without reversing sign on any axis, matching
/// `AddFriction` in `engine/Poseidon/World/Simulation/Simul.cpp`.
#[inline]
pub fn add_friction(accel: [f32; 3], friction: [f32; 3]) -> [f32; 3] {
    let mut res = [accel[0] + friction[0], accel[1] + friction[1], accel[2] + friction[2]];
    for i in 0..3 {
        if res[i] * accel[i] < 0.0_f32 {
            res[i] = 0.0_f32;
        }
    }
    res
}

/// Advance animated texture phase and wrap `[1.0, inf)` back into `[0.0, 1.0)`, matching the
/// loop in `Entity::Simulate` (`engine/Poseidon/World/Simulation/Simul.cpp`).
#[inline]
pub fn advance_anim_texture_phase(mut phase: f32, delta_t: f32, anim_speed: f32) -> f32 {
    phase += delta_t * anim_speed;
    while phase >= 1.0_f32 {
        phase -= 1.0_f32;
    }
    phase
}

/// Grid-cell bounds returned by [`obj_radius_rectangle`] and [`obj_radius_rectangle_moving`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObjGridRect {
    pub x_min: i32,
    pub x_max: i32,
    pub z_min: i32,
    pub z_max: i32,
}

#[inline]
fn float_min(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

#[inline]
fn float_max(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

#[inline]
fn clamp_obj_range(v: i32, obj_range: i32) -> i32 {
    let mut r = v;
    if r < 0 {
        r = 0;
    }
    let max_idx = obj_range.wrapping_sub(1);
    if r > max_idx {
        r = max_idx;
    }
    r
}

/// Swept object-grid bounding rectangle matching the 7-argument overload of
/// `ObjRadiusRectangle` in `engine/Poseidon/World/Simulation/Collisions.cpp`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn obj_radius_rectangle_moving(
    o_pos_x: f32,
    o_pos_z: f32,
    n_pos_x: f32,
    n_pos_z: f32,
    mut radius: f32,
    inv_obj_grid: f32,
    obj_range: i32,
) -> ObjGridRect {
    const MAX_OBJ_RADIUS: f32 = 25.0_f32;
    radius += MAX_OBJ_RADIUS;
    let x_min_f = float_min(n_pos_x, o_pos_x) - radius;
    let x_max_f = float_max(n_pos_x, o_pos_x) + radius;
    let z_min_f = float_min(n_pos_z, o_pos_z) - radius;
    let z_max_f = float_max(n_pos_z, o_pos_z) + radius;
    ObjGridRect {
        x_min: clamp_obj_range(crate::terrain::to_int_floor(x_min_f * inv_obj_grid), obj_range),
        x_max: clamp_obj_range(crate::terrain::to_int_floor(x_max_f * inv_obj_grid), obj_range),
        z_min: clamp_obj_range(crate::terrain::to_int_floor(z_min_f * inv_obj_grid), obj_range),
        z_max: clamp_obj_range(crate::terrain::to_int_floor(z_max_f * inv_obj_grid), obj_range),
    }
}

/// Static object-grid bounding rectangle matching the 6-argument overload of
/// `ObjRadiusRectangle` in `engine/Poseidon/World/Simulation/Collisions.cpp`.
#[inline]
pub fn obj_radius_rectangle(
    o_pos_x: f32,
    o_pos_z: f32,
    radius: f32,
    inv_obj_grid: f32,
    obj_range: i32,
) -> ObjGridRect {
    let x_min_f = o_pos_x - radius;
    let x_max_f = o_pos_x + radius;
    let z_min_f = o_pos_z - radius;
    let z_max_f = o_pos_z + radius;
    ObjGridRect {
        x_min: clamp_obj_range(crate::terrain::to_int_floor(x_min_f * inv_obj_grid), obj_range),
        x_max: clamp_obj_range(crate::terrain::to_int_floor(x_max_f * inv_obj_grid), obj_range),
        z_min: clamp_obj_range(crate::terrain::to_int_floor(z_min_f * inv_obj_grid), obj_range),
        z_max: clamp_obj_range(crate::terrain::to_int_floor(z_max_f * inv_obj_grid), obj_range),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_interp_inactive_and_non_positive_dt() {
        let mut interp = RemoteInterp::new();
        let p = RemoteInterpParams::default();
        let cur_pos = Vector3::new(1.0, 2.0, 3.0);
        let cur_speed = Vector3::new(4.0, 5.0, 6.0);
        let cur_orient = Matrix3::IDENTITY;

        // No target yet.
        let r = interp.step(0.1, cur_pos, cur_speed, cur_orient, &p);
        assert!(!r.active && !r.snapped);
        assert_eq!(r.position, cur_pos);
        assert_eq!(r.speed, cur_speed);
        assert_eq!(r.orientation, cur_orient);

        // With target, zero and negative deltaT must be no-ops without consuming target.
        interp.set_target(Vector3::new(2.0, 2.0, 3.0), Vector3::ZERO, cur_orient);
        for dt in [0.0, -0.01, -5.0] {
            let r = interp.step(dt, cur_pos, cur_speed, cur_orient, &p);
            assert!(!r.active && !r.snapped);
            assert_eq!(r.position, cur_pos);
            assert!(interp.has_target());
        }
    }

    #[test]
    fn remote_interp_snap_vs_ease() {
        let p = RemoteInterpParams::default();
        let mut interp = RemoteInterp::new();

        // Distance 20 > snapDistAbs (10) at rest => snap.
        interp.set_target(Vector3::new(20.0, 0.0, 0.0), Vector3::ZERO, Matrix3::IDENTITY);
        let r = interp.step(0.1, Vector3::ZERO, Vector3::ZERO, Matrix3::IDENTITY, &p);
        assert!(r.active && r.snapped);
        assert_eq!(r.position, Vector3::new(20.0, 0.0, 0.0));
        assert!(!interp.has_target());

        // Same distance 20 with objSpeed 30 => snapDist = 10 + 0.5*30 = 25 => ease.
        interp.set_target(
            Vector3::new(20.0, 0.0, 0.0),
            Vector3::new(30.0, 0.0, 0.0),
            Matrix3::IDENTITY,
        );
        let r =
            interp.step(0.1, Vector3::ZERO, Vector3::new(30.0, 0.0, 0.0), Matrix3::IDENTITY, &p);
        assert!(r.active && !r.snapped);
        assert!(r.position.x > 0.0 && r.position.x < 23.0);
        assert!(interp.has_target());
    }

    #[test]
    fn remote_interp_convergence_and_orthogonalize() {
        let p = RemoteInterpParams::default();
        let mut interp = RemoteInterp::new();
        let target_orient = Matrix3::rotation_y(0.5);
        interp.set_target(Vector3::new(2.0, 0.0, 0.0), Vector3::ZERO, target_orient);

        let mut pos = Vector3::ZERO;
        let mut speed = Vector3::ZERO;
        let mut orient = Matrix3::IDENTITY;

        let mut steps = 0;
        while interp.has_target() && steps < 200 {
            let r = interp.step(0.05, pos, speed, orient, &p);
            pos = r.position;
            speed = r.speed;
            orient = r.orientation;
            // Orientation stays orthonormal after every step.
            assert!((orient.direction.size() - 1.0).abs() < 1e-4);
            assert!((orient.up.size() - 1.0).abs() < 1e-4);
            assert!((orient.aside.size() - 1.0).abs() < 1e-4);
            assert!(orient.direction.dot(orient.up).abs() < 1e-4);
            assert!(orient.aside.dot(orient.direction).abs() < 1e-4);
            steps += 1;
        }
        assert!(!interp.has_target(), "failed to converge in 200 steps");
        assert!(pos.distance(Vector3::new(2.0, 0.0, 0.0)) <= p.converge_pos);
        assert!(orient.direction.distance(target_orient.direction) < 2e-3);
    }

    #[test]
    fn cloth_init_constraints_and_zero_time() {
        let params = ClothParams {
            x_min: -0.5,
            y_min: 0.0,
            x_size: 2.0,
            y_size: 1.0,
            max_step: 0.02,
            stretch_coef: 50.0,
            fric_coef: 1.0,
            wind_coef: 0.5,
            grav_coef: 1.0,
        };
        let mut cloth = ClothObject::new(4, 3, params);
        let m = Matrix4::translation(Vector3::new(10.0, 20.0, 30.0));
        cloth.init_pos(&m, Vector3::new(1.0, 0.0, 0.0));

        assert!(cloth.is_constraint(0, 0));
        assert!(cloth.is_constraint(0, 2));
        assert!(!cloth.is_constraint(1, 0));
        assert!(!cloth.is_constraint(3, 2));

        let before = cloth.knots().to_vec();
        cloth.simulate(&m, Vector3::ZERO, 0.0, Vector3::new(5.0, 0.0, 0.0), Vector3::ZERO);
        assert_eq!(cloth.knots(), before.as_slice());

        cloth.simulate(&m, Vector3::ZERO, -0.1, Vector3::new(5.0, 0.0, 0.0), Vector3::ZERO);
        assert_eq!(cloth.knots(), before.as_slice());

        // SetKnot truncates float coordinates and leaves normal untouched.
        let orig_norm = cloth.knots()[6].norm;
        cloth.set_knot(
            2.9,
            1.8,
            Vector3::new(1.0, 2.0, 3.0),
            Vector3::new(4.0, 5.0, 6.0),
            Vector3::new(0.0, 0.0, 1.0),
        );
        let k = cloth.knots()[6];
        assert_eq!(k.pos, Vector3::new(1.0, 2.0, 3.0));
        assert_eq!(k.vel, Vector3::new(4.0, 5.0, 6.0));
        assert_eq!(k.norm, orig_norm);

        // Out-of-range queries clamp instead of panicking.
        let _ = cloth.get_position(-1.0, 2.0);
        let _ = cloth.get_normal(-1.0, 2.0);
    }

    #[test]
    fn cloth_simulate_respects_pinned_column_and_moves_free_knots() {
        let params = ClothParams {
            x_min: 0.0,
            y_min: 0.0,
            x_size: 1.5,
            y_size: 1.0,
            max_step: 0.01,
            stretch_coef: 40.0,
            fric_coef: 2.0,
            wind_coef: 1.0,
            grav_coef: 1.0,
        };
        let mut cloth = ClothObject::new(4, 3, params);
        let m = Matrix4::IDENTITY;
        cloth.init_pos(&m, Vector3::ZERO);
        let pinned_before: Vec<Vector3> = (0..3).map(|y| cloth.knots()[y * 4].pos).collect();

        cloth.simulate(&m, Vector3::ZERO, 0.05, Vector3::new(0.0, 0.0, 6.0), Vector3::ZERO);

        for (y, &expected) in pinned_before.iter().enumerate() {
            assert_eq!(cloth.knots()[y * 4].pos, expected);
            assert_eq!(cloth.knots()[y * 4].vel, Vector3::ZERO);
        }
        // Free corner should have moved downward (gravity) and in +z (wind).
        let corner = cloth.get_position(1.0, 1.0);
        assert!(corner.y < 1.0);
        assert!(corner.z > 0.0);
        // All normals remain finite unit vectors.
        for k in cloth.knots() {
            assert!(k.norm.x.is_finite() && k.norm.y.is_finite() && k.norm.z.is_finite());
            assert!((k.norm.size() - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn surround_tracker_density_and_threshold() {
        // Empty slice yields 0.
        assert_eq!(surround_tracker_density(1.0, 20.0, &[]), 0.0);

        // Obstacles below min_obstacle or beyond radius^2 are skipped.
        let skipped = [
            SurroundObstacle { obj_radius: 0.5, dist2: 0.0 },
            SurroundObstacle { obj_radius: 5.0, dist2: 400.01 },
        ];
        assert_eq!(surround_tracker_density(1.0, 20.0, &skipped), 0.0);

        // obj_radius is raised to min_obstacle * 4, and dist2 <= 1 uses invDist = 1.
        let close = [SurroundObstacle { obj_radius: 1.0, dist2: 0.5 }];
        let d = surround_tracker_density(1.0, 20.0, &close);
        assert_eq!(d.to_bits(), ((4.0_f64 * 0.2_f64) as f32).to_bits());

        // Density clamps at 0.90f.
        let many = [
            SurroundObstacle { obj_radius: 10.0, dist2: 0.0 },
            SurroundObstacle { obj_radius: 10.0, dist2: 0.0 },
        ];
        assert_eq!(surround_tracker_density(1.0, 20.0, &many).to_bits(), 0.90_f32.to_bits());

        // Movement threshold check: dist2 > Square(radius * 0.1).
        assert!(!surround_tracker_should_update(0.0, 10.0));
        assert!(!surround_tracker_should_update(1.0, 10.0));
        assert!(surround_tracker_should_update(1.0001, 10.0));
        assert!(!surround_tracker_should_update(f32::NAN, 10.0));
        assert!(!surround_tracker_should_update(1.0, f32::NAN));
    }

    #[test]
    fn add_friction_clamps_sign_reversal() {
        // Zero accel passes friction through (0 * friction == 0, not < 0).
        assert_eq!(add_friction([0.0, 0.0, 0.0], [1.0, -2.0, 0.0]), [1.0, -2.0, 0.0]);
        // Friction partially reduces accel without flipping sign.
        assert_eq!(add_friction([5.0, -5.0, 3.0], [-2.0, 2.0, -3.0]), [3.0, -3.0, 0.0]);
        // Friction exceeding accel clamps to 0.0.
        assert_eq!(add_friction([2.0, -2.0, 0.5], [-5.0, 5.0, -1.0]), [0.0, 0.0, 0.0]);
        // Same-sign friction adds normally.
        assert_eq!(add_friction([2.0, -2.0, 0.0], [3.0, -3.0, 0.0]), [5.0, -5.0, 0.0]);
        // NaN does not trigger `< 0.0` clamp.
        let r = add_friction([f32::NAN, 1.0, -1.0], [1.0, f32::NAN, 0.0]);
        assert!(r[0].is_nan());
        assert!(r[1].is_nan());
        assert_eq!(r[2], -1.0);
    }

    #[test]
    fn advance_anim_texture_phase_wraps_and_handles_edge_cases() {
        assert_eq!(advance_anim_texture_phase(0.0, 0.0, 1.0), 0.0);
        assert_eq!(advance_anim_texture_phase(0.25, 0.5, 1.0), 0.75);
        // Exact boundary 1.0 wraps to 0.0.
        assert_eq!(advance_anim_texture_phase(0.5, 0.5, 1.0), 0.0);
        // Multiple wraps.
        assert_eq!(advance_anim_texture_phase(0.25, 3.5, 1.0), 0.75);
        // Negative delta_t / speed does not wrap upward (matches C++ while loop).
        assert_eq!(advance_anim_texture_phase(0.25, -0.5, 1.0), -0.25);
        // Zero anim_speed with phase already >= 1.0 still wraps down.
        assert_eq!(advance_anim_texture_phase(2.5, 1.0, 0.0), 0.5);
        // NaN exits the while loop immediately.
        assert!(advance_anim_texture_phase(f32::NAN, 0.5, 1.0).is_nan());
    }

    #[test]
    fn obj_radius_rectangle_both_overloads() {
        let inv_grid = 1.0_f32 / 50.0_f32;
        let obj_range = 256;

        // Static overload: basic centered query (toIntFloor uses round-ties-even on x - 0.5).
        let r = obj_radius_rectangle(500.0, 1000.0, 50.0, inv_grid, obj_range);
        assert_eq!(r, ObjGridRect { x_min: 8, x_max: 10, z_min: 18, z_max: 20 });

        // Static overload: clamped to [0, obj_range - 1].
        let r_low = obj_radius_rectangle(-200.0, -50.0, 10.0, inv_grid, obj_range);
        assert_eq!(r_low, ObjGridRect { x_min: 0, x_max: 0, z_min: 0, z_max: 0 });
        let r_high = obj_radius_rectangle(20000.0, 20000.0, 100.0, inv_grid, obj_range);
        assert_eq!(r_high, ObjGridRect { x_min: 255, x_max: 255, z_min: 255, z_max: 255 });

        // Moving overload: adds maxObjRadius (25) and spans [min(o,n)-r, max(o,n)+r].
        let rm = obj_radius_rectangle_moving(100.0, 200.0, 300.0, 50.0, 25.0, inv_grid, obj_range);
        // x: [50, 350] => [1.0, 7.0] => toInt([0.5, 6.5]) = [0, 6]
        // z: [0, 250] => [0.0, 5.0] => toInt([-0.5, 4.5]) = [0, 4]
        assert_eq!(rm, ObjGridRect { x_min: 0, x_max: 6, z_min: 0, z_max: 4 });

        // Moving overload: reversed order (nPos < oPos) and zero radius.
        let rm_rev =
            obj_radius_rectangle_moving(300.0, 200.0, 100.0, 50.0, 0.0, inv_grid, obj_range);
        // x: [75, 325] => [1.5, 6.5] => toInt([1.0, 6.0]) = [1, 6]
        // z: [25, 225] => [0.5, 4.5] => toInt([0.0, 4.0]) = [0, 4]
        assert_eq!(rm_rev, ObjGridRect { x_min: 1, x_max: 6, z_min: 0, z_max: 4 });
    }
}
