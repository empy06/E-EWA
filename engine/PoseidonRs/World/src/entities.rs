//! Infantry & vehicle leaf math: `GearBox`, `ManLipInfo`, and `TankNetworkStabilization`.
//!
//! Exact bit-for-bit ports of:
//! - `engine/Poseidon/World/Entities/Vehicles/GearBox.{hpp,cpp}`
//! - `engine/Poseidon/World/Entities/Infantry/Head.{hpp,cpp}` (`ManLipInfo::GetPhase`)
//! - `engine/Poseidon/World/Entities/Vehicles/Ground/TankNetworkStabilization.hpp`

use poseidon_core::math::{Matrix3, Matrix4};

/// Result of `GearBox::{Neutral,Reverse,Forward}`.
///
/// C++ calls `Fail(...)` on [`GearShiftStatus::NotFound`] and returns `false`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GearShiftStatus {
    /// No matching gear exists in the gearbox (`Fail(...)` in C++, return `false`).
    NotFound = -1,
    /// Already in a matching gear (or no shift needed; return `false`).
    Unchanged = 0,
    /// Shifted to a new matching gear (return `true`).
    Changed = 1,
}

/// Item in `ManLipInfo::_items`, matching `Poseidon::ManLipInfoItem`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ManLipInfoItem {
    pub time: f32,
    pub phase: i32,
}

/// Matches `::toLargeInt(float)` in `engine/Poseidon/Foundation/Common/FltOpts.hpp`.
#[inline]
fn to_large_int(f: f32) -> i32 {
    let r = f.round_ties_even();
    if r >= 2_147_483_648.0_f32 {
        i32::MAX
    } else if r < -2_147_483_648.0_f32 {
        i32::MIN
    } else {
        r as i32
    }
}

/// Matches `Foundation::Time::operator+(float)` (NDEBUG inline in `Time.hpp`).
#[inline]
pub fn time_add_secs(time_ms: i32, diff_secs: f32) -> i32 {
    time_ms.wrapping_add(to_large_int(1e3_f32 * diff_secs))
}

/// Matches `Foundation::Time::operator-(const Time&)` (NDEBUG inline in `Time.hpp`).
#[inline]
pub fn time_sub(a_ms: i32, b_ms: i32) -> f32 {
    1e-3_f32 * a_ms.wrapping_sub(b_ms) as f32
}

/// Matches `fastFloor(x)` macro (`fastRound((x) - Inv2)`) in `FltOpts.hpp`.
#[inline]
fn fast_floor(x: f32) -> f32 {
    (x - 0.5_f32).round_ties_even()
}

/// Matches `GearBox::ChangeGearUp`.
pub fn change_gear_up(
    gear_wanted: &mut i32,
    gear_change_time_ms: &mut i32,
    glob_time_ms: i32,
    gear: i32,
    time: f32,
) {
    let ch_time = time_add_secs(glob_time_ms, time);
    if *gear_wanted >= gear {
        if *gear_change_time_ms > ch_time {
            *gear_change_time_ms = ch_time;
        }
        return;
    }
    *gear_wanted = gear;
    *gear_change_time_ms = ch_time;
}

/// Matches `GearBox::ChangeGearDown`.
pub fn change_gear_down(
    gear_wanted: &mut i32,
    gear_change_time_ms: &mut i32,
    glob_time_ms: i32,
    gear: i32,
    time: f32,
) {
    let ch_time = time_add_secs(glob_time_ms, time);
    if *gear_wanted <= gear {
        if *gear_change_time_ms > ch_time {
            *gear_change_time_ms = ch_time;
        }
        return;
    }
    *gear_wanted = gear;
    *gear_change_time_ms = ch_time;
}

/// Matches `GearBox::Change`.
pub fn change(
    gears: &[f32],
    gear: &mut i32,
    gear_wanted: &mut i32,
    gear_change_time_ms: &mut i32,
    glob_time_ms: i32,
    speed_size: f32,
) -> bool {
    let mut sel_gear = *gear;
    if sel_gear < 1 {
        sel_gear = 1;
    }
    let size = gears.len() as i32;
    if sel_gear < 0 || sel_gear >= size {
        return false;
    }
    let mut spd_gear = speed_size * gears[sel_gear as usize];
    while sel_gear < size - 1 && spd_gear >= 1.0_f32 {
        sel_gear += 1;
        let sel_rpm = spd_gear;
        let mut time = 1.0_f32;
        if sel_rpm > 1.0_f32 {
            time = 1.0_f32 / (1.0_f32 + (sel_rpm - 1.0_f32) * 4.0_f32);
        }
        change_gear_up(gear_wanted, gear_change_time_ms, glob_time_ms, sel_gear, time);
        spd_gear = speed_size * gears[sel_gear as usize];
    }
    while sel_gear > 1 && f64::from(spd_gear) <= 0.6_f64 {
        sel_gear -= 1;
        let sel_rpm = (1.5_f64 - f64::from(spd_gear)) as f32;
        let mut time = 1.0_f32;
        if sel_rpm > 1.0_f32 {
            time = 1.0_f32 / (1.0_f32 + (sel_rpm - 1.0_f32) * 4.0_f32);
        }
        change_gear_down(gear_wanted, gear_change_time_ms, glob_time_ms, sel_gear, time);
        spd_gear = speed_size * gears[sel_gear as usize];
    }
    if *gear_wanted != *gear && glob_time_ms >= *gear_change_time_ms {
        *gear = *gear_wanted;
        return true;
    }
    false
}

/// Matches `GearBox::Neutral`.
pub fn neutral(gears: &[f32], gear: &mut i32) -> GearShiftStatus {
    let cur = *gear;
    if cur < 0 || (cur as usize) >= gears.len() {
        return GearShiftStatus::Unchanged;
    }
    if f64::from(gears[cur as usize].abs()) < 1e-3_f64 {
        return GearShiftStatus::Unchanged;
    }
    for (sel_gear, &ratio) in gears.iter().enumerate() {
        if f64::from(ratio.abs()) < 1e-3_f64 {
            *gear = sel_gear as i32;
            return GearShiftStatus::Changed;
        }
    }
    GearShiftStatus::NotFound
}

/// Matches `GearBox::Reverse`.
pub fn reverse(gears: &[f32], gear: &mut i32) -> GearShiftStatus {
    let cur = *gear;
    if cur < 0 || (cur as usize) >= gears.len() {
        return GearShiftStatus::Unchanged;
    }
    if gears[cur as usize] < 0.0_f32 {
        return GearShiftStatus::Unchanged;
    }
    for (sel_gear, &ratio) in gears.iter().enumerate() {
        if ratio < 0.0_f32 {
            *gear = sel_gear as i32;
            return GearShiftStatus::Changed;
        }
    }
    GearShiftStatus::NotFound
}

/// Matches `GearBox::Forward`.
pub fn forward(gears: &[f32], gear: &mut i32) -> GearShiftStatus {
    let cur = *gear;
    if cur < 0 || (cur as usize) >= gears.len() {
        return GearShiftStatus::Unchanged;
    }
    if gears[cur as usize] > 0.0_f32 {
        return GearShiftStatus::Unchanged;
    }
    for (sel_gear, &ratio) in gears.iter().enumerate() {
        if ratio > 0.0_f32 {
            if cur == sel_gear as i32 {
                return GearShiftStatus::Unchanged;
            }
            *gear = sel_gear as i32;
            return GearShiftStatus::Changed;
        }
    }
    GearShiftStatus::NotFound
}

/// Matches `ManLipInfo::GetPhase(int& phase)`.
pub fn lip_get_phase_int(
    items: &[ManLipInfoItem],
    current: &mut i32,
    freq: f32,
    start_ms: i32,
    now_ms: i32,
    phase: &mut i32,
) -> bool {
    let offset = freq * time_sub(now_ms, start_ms);
    let size = items.len() as i32;
    while *current >= 0 && *current < size && items[*current as usize].time < offset {
        *current += 1;
    }
    if *current > size {
        return false;
    }
    if *current <= 0 {
        *phase = -1;
    } else {
        *phase = items[(*current - 1) as usize].phase;
    }
    true
}

/// Matches `ManLipInfo::GetPhase()`.
pub fn lip_get_phase_float(
    items: &[ManLipInfoItem],
    current: &mut i32,
    freq: f32,
    start_ms: i32,
    now_ms: i32,
    frame: f32,
    inv_frame: f32,
) -> f32 {
    let offset = freq * time_sub(now_ms, start_ms);
    let floor = fast_floor(offset * inv_frame) * frame;
    let size = items.len() as i32;

    while *current >= 0 && *current < size && items[*current as usize].time < floor {
        *current += 1;
    }
    if *current > size {
        return -1.0_f32;
    }

    let old_phase =
        if *current > 0 { items[(*current - 1) as usize].phase as f32 } else { 0.0_f32 };

    let mut c = *current;
    while c >= 0 && c < size && items[c as usize].time < floor + frame {
        c += 1;
    }

    let new_phase = if c > 0 && c < size { items[(c - 1) as usize].phase as f32 } else { 0.0_f32 };

    let dif = offset - floor;
    let scale = (1.0_f64 / 7.0_f64) * f64::from(inv_frame);
    let interp = dif * new_phase + (frame - dif) * old_phase;
    (scale * f64::from(interp)) as f32
}

/// Matches `ShouldTransferNetworkTankTurretState`.
#[inline]
pub fn should_transfer_network_tank_turret_state(
    sending: bool,
    local_crew_controls_turret: bool,
) -> bool {
    sending || !local_crew_controls_turret
}

/// Matches `BuildCommanderTankTurretStabilizationFrame`.
#[inline]
pub fn build_commander_tank_turret_stabilization_frame(
    commander_turret_on_main_turret: bool,
    new_body_frame: &Matrix3,
    main_turret_transform: &Matrix4,
) -> Matrix3 {
    if commander_turret_on_main_turret {
        *new_body_frame * main_turret_transform.orientation
    } else {
        *new_body_frame
    }
}

/// Matches `TankOrCar::TankOrCar` exhaust size calculation in
/// `engine/Poseidon/World/Entities/Vehicles/TankOrCar.cpp`:
/// `float exhaustSize = GetMass() * (1.0 / 16000); saturate(exhaustSize, 0.3, 3);`
#[inline]
pub fn tank_exhaust_size(mass: f32) -> f32 {
    let size = (f64::from(mass) * (1.0_f64 / 16000.0_f64)) as f32;
    size.clamp(0.3_f32, 3.0_f32)
}

/// Matches `TankOrCar::Animate` brake-light latch window in
/// `engine/Poseidon/World/Entities/Vehicles/TankOrCar.cpp`:
/// `_lastPilotBrake > Glob.time - 0.4`
#[inline]
pub fn tank_brake_lights_on(last_pilot_brake_ms: i32, time_ms: i32) -> bool {
    let threshold_ms = time_ms.wrapping_sub(to_large_int(1e3_f32 * 0.4_f32));
    last_pilot_brake_ms > threshold_ms
}

/// Matches `TrackStep::Simulate` alpha decay and deletion check in
/// `engine/Poseidon/World/Entities/Vehicles/Tracks.cpp`.
///
/// Exact C++ promotion: `if (_alpha <= 0.05)` compares `f64::from(alpha)` against the `double`
/// literal `0.05_f64` (so `0.05_f32` is strictly greater than `0.05_f64` and is NOT deleted).
#[inline]
pub fn step_track_alpha(
    mut alpha: f32,
    is_shadow_vehicle: bool,
    delta_t: f32,
    inv_ttl: f32,
) -> (f32, bool) {
    if !is_shadow_vehicle {
        alpha = 0.0_f32;
    }
    alpha -= delta_t * inv_ttl;
    if f64::from(alpha) <= 0.05_f64 {
        (0.0_f32, true)
    } else {
        (alpha, false)
    }
}

/// Matches `TrackStep::UpdateAlpha` byte conversion in
/// `engine/Poseidon/World/Entities/Vehicles/Tracks.cpp`.
///
/// Uses `toIntFloor(_alpha * 255)` (`toInt(x - 0.5f)` with round-to-nearest ties-to-even)
/// clamped to `[0, 255]`. NaN maps to `0`.
#[inline]
pub fn track_alpha_to_byte(alpha: f32) -> u8 {
    crate::terrain::to_int_floor(alpha * 255.0_f32).clamp(0, 255) as u8
}

/// Pure exhaust smoke parameters computed in `TankOrCar::SimulateExhaust`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TankExhaustParams {
    pub alpha: f32,
    pub density: f32,
    pub speed_scale: f32,
    pub color_scale: f32,
}

/// Matches `TankOrCar::GetSteerAheadSimul()` and `TankOrCar::GetSteerAheadPlan()` in
/// `engine/Poseidon/World/Entities/Vehicles/TankOrCar.cpp`.
#[inline]
pub fn tank_steer_ahead(
    mut base_val: f32,
    can_float: bool,
    water_contact: bool,
    land_contact: bool,
) -> f32 {
    if can_float && water_contact && !land_contact {
        base_val *= 8.0_f32;
    }
    base_val
}

/// Matches `TankOrCar::GetPrecision()` in
/// `engine/Poseidon/World/Entities/Vehicles/TankOrCar.cpp`.
#[inline]
pub fn tank_precision(mut base_val: f32, can_float: bool, water_contact: bool) -> f32 {
    if can_float && water_contact {
        base_val *= 3.0_f32;
    }
    base_val
}

/// Matches the pure smoke-parameter math in `TankOrCar::SimulateExhaust` in
/// `engine/Poseidon/World/Entities/Vehicles/TankOrCar.cpp`.
///
/// Preserves exact C++ `double` literal promotions (`0.2`, `0.3`, `0.1`, `0.5`, `0.05`)
/// and `floatMin` / `saturate` NaN behavior.
#[inline]
pub fn tank_exhaust_params(
    thrust: f32,
    thrust_wanted: f32,
    dammage: f32,
    gear_sound: bool,
    exhaust_size: f32,
) -> TankExhaustParams {
    let mut more_thrust = thrust_wanted - thrust;
    more_thrust = more_thrust.clamp(0.0_f32, 0.2_f32);
    let mut intensity =
        (f64::from(thrust) * 0.3_f64 + f64::from(more_thrust * 3.0_f32) + 0.1_f64) as f32;
    if gear_sound {
        intensity = 1.0_f32;
    }
    intensity = (f64::from(intensity) + f64::from(dammage) * 0.2_f64) as f32;
    intensity *= 1.0_f32 + dammage;
    let alpha = (f64::from(intensity) * 0.3_f64) as f32;
    let density = (f64::from(intensity) * 0.5_f64 + 0.05_f64) as f32;
    let min_size = if 1.0_f32 < exhaust_size { 1.0_f32 } else { exhaust_size };
    let speed_scale = 9.0_f32 * min_size;
    let color_scale = 1.0_f32 - dammage;
    TankExhaustParams { alpha, density, speed_scale, color_scale }
}

/// Matches `TrackStep::TrackStep` simulation precision in
/// `engine/Poseidon/World/Entities/Vehicles/Tracks.cpp`:
/// `float timeDelta = trackTimeToLive * 0.05; floatMax(0.1, timeDelta);`
#[inline]
pub fn track_step_sim_precision(track_time_to_live: f32) -> f32 {
    let time_delta = (f64::from(track_time_to_live) * 0.05_f64) as f32;
    if 0.1_f32 > time_delta {
        0.1_f32
    } else {
        time_delta
    }
}

/// Matches `TrackStep::Change` quad face-winding flip in
/// `engine/Poseidon/World/Entities/Vehicles/Tracks.cpp`.
///
/// If `normal_y > 0.0`, swaps `(verts[0], verts[1])` and `(verts[2], verts[3])` and returns `true`.
#[inline]
pub fn track_step_flip_quad_winding(normal_y: f32, verts: &mut [i32; 4]) -> bool {
    if normal_y > 0.0_f32 {
        verts.swap(0, 1);
        verts.swap(2, 3);
        true
    } else {
        false
    }
}

/// Matches `Poseidon::Foundation::fSign` in
/// `engine/Poseidon/Foundation/Math/MathOpt.hpp`.
#[inline]
fn f_sign(x: f32) -> f32 {
    if x > 0.0_f32 {
        1.0_f32
    } else if x < 0.0_f32 {
        -1.0_f32
    } else {
        0.0_f32
    }
}

/// Matches `Parachute.cpp::BodyFriction`.
///
/// Preserves exact C++ `double` literal promotions (`0.75`, `0.25`, `0.95`, `0.05`).
#[inline]
pub fn parachute_body_friction(speed: [f32; 3], open: f32) -> [f32; 3] {
    let open_factor = (f64::from(open * open) * 0.75_f64 + f64::from(open) * 0.25_f64) as f32;
    let lin_coef = (f64::from(open_factor) * 0.95_f64 + 0.05_f64) as f32;
    let quad_coef = (f64::from(open_factor) * 0.95_f64 + 0.05_f64) as f32;
    [
        speed[0] * speed[0].abs() * 10.0_f32 * quad_coef + speed[0] * 30.0_f32 * lin_coef,
        speed[1] * speed[1].abs() * 30.0_f32 * quad_coef + speed[1] * 100.0_f32 * lin_coef,
        speed[2] * speed[2].abs() * 10.0_f32 * quad_coef + speed[2] * 30.0_f32 * lin_coef,
    ]
}

const SEAGULL_MASS_CORRECT: f32 = 1.0_f32;
const SEAGULL_SPEED_CORRECT: f32 = (1.0_f64 / 7.5_f64) as f32;
const SEAGULL_INV_SPEED_CORRECT: f32 = (1.0_f64 / SEAGULL_SPEED_CORRECT as f64) as f32;

/// Matches `SeaGull.cpp::BodyFriction`.
///
/// Preserves exact C++ `double` promotion for `2.5` (which promotes the entire
/// `friction[2]` sum to `f64` before narrowing back to `f32`).
#[inline]
pub fn seagull_body_friction(o_speed: [f32; 3]) -> [f32; 3] {
    let s0 = o_speed[0] * SEAGULL_INV_SPEED_CORRECT;
    let s1 = o_speed[1] * SEAGULL_INV_SPEED_CORRECT;
    let s2 = o_speed[2] * SEAGULL_INV_SPEED_CORRECT;
    let f0 = s0 * s0.abs() * 25.0_f32 + s0 * 1500.0_f32 + f_sign(s0) * 40.0_f32;
    let f1 = s1 * s1.abs() * 12.0_f32 + s1 * 700.0_f32 + f_sign(s1) * 20.0_f32;
    let f2 = (f64::from(s2 * s2.abs()) * 2.5_f64
        + f64::from(s2 * 100.0_f32)
        + f64::from(f_sign(s2) * 6.0_f32)) as f32;
    [f0 * SEAGULL_MASS_CORRECT, f1 * SEAGULL_MASS_CORRECT, f2 * SEAGULL_MASS_CORRECT]
}

/// Matches `SeaGull.cpp::WingUpForce`.
///
/// Preserves exact C++ promotions:
/// - `c = 1 - angle * angle * 0.5` (`f64` promotion)
/// - `0.04 * oSpeed` calls `operator*(Coord, Vector3PPar)` where `Coord = float`
/// - `wingRotInv * (0.04 * oSpeed)` evaluates `(0 * x + c * y + s * z)` for `speed[1]`
/// - `wingRot.DirectionUp() * (forceUp * MassCorrect * 1.2)` (`f64` promotion for `1.2`)
#[inline]
pub fn seagull_wing_up_force(o_speed: [f32; 3], coef: f32, wing_dive: f32) -> [f32; 3] {
    let angle = -wing_dive;
    let s = angle;
    let c = (1.0_f64 - f64::from(angle * angle) * 0.5_f64) as f32;

    let scaled0 = o_speed[0] * 0.04_f32;
    let scaled1 = o_speed[1] * 0.04_f32;
    let scaled2 = o_speed[2] * 0.04_f32;
    let speed1 = 0.0_f32 * scaled0 + c * scaled1 + s * scaled2;

    let mut force_up = 0.0_f32;
    let z_speed = o_speed[2].abs() - 2.0_f32;
    let spd1 = speed1 + 6.0_f32 - 36.0_f32 * coef;
    force_up += spd1 * spd1.abs() * -50.0_f32 + spd1 * -5000.0_f32;
    force_up += z_speed * 20000.0_f32;

    let scale = (f64::from(force_up * SEAGULL_MASS_CORRECT) * 1.2_f64) as f32;
    [0.0_f32 * scale, c * scale, s * scale]
}

/// Matches `Helicopter.cpp::BodyFriction`.
///
/// Preserves exact C++ `double` literal promotions (`0.9`, `0.1`) and `float` literal (`0.05f`).
#[inline]
pub fn helicopter_body_friction(speed: [f32; 3], rotor_eff: f32, large: bool) -> [f32; 3] {
    let stab_xy = (f64::from(rotor_eff) * 0.9_f64 + 0.1_f64) as f32;
    let mut f0 =
        speed[0] * speed[0].abs() * 25.0_f32 + speed[0] * 1500.0_f32 + f_sign(speed[0]) * 40.0_f32;
    let (mut f1, f2) = if !large {
        (
            speed[1] * speed[1].abs() * 3.0_f32
                + speed[1] * 500.0_f32
                + f_sign(speed[1]) * 15.0_f32,
            speed[2] * speed[2].abs() * 1.0_f32 + speed[2] * 100.0_f32 + f_sign(speed[2]) * 6.0_f32,
        )
    } else {
        (
            speed[1] * speed[1].abs() * 4.0_f32
                + speed[1] * 500.0_f32
                + f_sign(speed[1]) * 15.0_f32,
            speed[2] * speed[2].abs() * 1.0_f32
                + speed[2] * 100.0_f32
                + f_sign(speed[2]) * 6.0_f32
                + speed[2] * speed[2] * speed[2] * 0.05_f32,
        )
    };
    f0 *= stab_xy;
    f1 *= stab_xy;
    [f0, f1, f2]
}

/// Matches `Helicopter.cpp::RotorUpForce`.
///
/// Preserves exact C++ `double` literal promotions (`1.0 / 20`, `0.1`), `saturateMax` / `saturate`
/// NaN-preserving semantics, and `float` altitude scaling.
#[inline]
pub fn helicopter_rotor_up_force(speed: [f32; 3], coef: f32, alt: f32) -> [f32; 3] {
    let mut force = [0.0_f32; 3];
    let mut spd1 = speed[1] + 6.0_f32 - 36.0_f32 * coef;
    if spd1 < -5.0_f32 {
        spd1 = -5.0_f32;
    }
    force[1] += speed[0] * speed[0] * -4.0_f32 + speed[0].abs() * 660.0_f32;
    force[1] += spd1 * spd1.abs() * -400.0_f32 + spd1 * -14000.0_f32;
    force[1] += speed[2] * speed[2] * -4.0_f32 + speed[2].abs() * 660.0_f32;
    if force[1] < -7000.0_f32 {
        force[1] = -7000.0_f32;
    }

    let mut fwd_coef = (f64::from(speed[2]) * (1.0_f64 / 20.0_f64)) as f32;
    fwd_coef = fwd_coef.clamp(-1.0_f32, 1.0_f32);
    force[2] = (f64::from(force[2]) + f64::from(force[1]) * 0.1_f64 * f64::from(fwd_coef)) as f32;

    const ALT_FULL_FORCE: f32 = 1000.0_f32;
    const ALT_NO_FORCE: f32 = 3000.0_f32;
    if alt > ALT_FULL_FORCE {
        let alt_coef =
            1.0_f32 - (alt - ALT_FULL_FORCE) * (1.0_f32 / (ALT_NO_FORCE - ALT_FULL_FORCE));
        force[0] *= alt_coef;
        force[1] *= alt_coef;
        force[2] *= alt_coef;
    }
    force
}

/// Matches `Airplane.cpp::UpForce`.
///
/// Preserves exact C++ `H_PI` (`f32`), `double` literal promotion (`0.7`), `toIntFloor`
/// semantics, and stall/clamping branches.
#[inline]
pub fn airplane_up_force(speed: f32, mut aoa: f32, max_speed: f32) -> f32 {
    const MAX_G: [f32; 10] = [0.0, 0.1, 0.4, 2.2, 3.3, 3.5, 3.2, 2.5, 1.0, 0.0];
    const MAX_I: i32 = (MAX_G.len() - 1) as i32;
    const MAX_AOA: f32 = 16.0_f32 * std::f32::consts::PI / 180.0_f32;
    const MIN_AOA: f32 = -3.0_f32 * std::f32::consts::PI / 180.0_f32;
    const NEUTRAL_AOA: f32 = 5.0_f32 * std::f32::consts::PI / 180.0_f32;
    aoa += NEUTRAL_AOA;

    if aoa > MAX_AOA {
        aoa = 2.0_f32 * MAX_AOA - aoa;
        if aoa < 0.0_f32 {
            aoa = 0.0_f32;
        }
    }
    if aoa < MIN_AOA {
        aoa = MIN_AOA;
    }
    aoa *= 1.0_f32 / MAX_AOA;
    let f_speed = (f64::from(MAX_I) * (f64::from(speed) * 0.7_f64 / f64::from(max_speed))) as f32;
    let i_low = crate::terrain::to_int_floor(f_speed);
    let frac = f_speed - i_low as f32;
    if !(0..MAX_I).contains(&i_low) {
        return 0.0_f32;
    }
    let f_low = MAX_G[i_low as usize];
    let f_high = MAX_G[(i_low + 1) as usize];
    let speed_coef = f_low + (f_high - f_low) * frac;
    speed_coef * aoa
}

const CAR_INV_MASS_SCALE: f32 = (1.0_f64 / 1700.0_f64) as f32;
const MOTORCYCLE_INV_MASS_SCALE: f32 = (1.0_f64 / 4500.0_f64) as f32;

/// Matches `Car::Friction` in `Car.cpp`.
///
/// Matches left-to-right `Vector3::operator*(Coord)` (`f32`) multiplication with `mass`
/// followed by `Coord(1.0 / 1700)`.
#[inline]
pub fn car_friction(speed: [f32; 3], mass: f32) -> [f32; 3] {
    let f0 =
        speed[0] * speed[0].abs() * 10.0_f32 + speed[0] * 20.0_f32 + f_sign(speed[0]) * 10.0_f32;
    let f1 =
        speed[1] * speed[1].abs() * 7.0_f32 + speed[1] * 20.0_f32 + f_sign(speed[1]) * 10.0_f32;
    let f2 =
        speed[2] * speed[2].abs() * 5.0_f32 + speed[2] * 20.0_f32 + f_sign(speed[2]) * 10.0_f32;
    [
        (f0 * mass) * CAR_INV_MASS_SCALE,
        (f1 * mass) * CAR_INV_MASS_SCALE,
        (f2 * mass) * CAR_INV_MASS_SCALE,
    ]
}

/// Matches `Motorcycle::Friction` in `Motorcycle.cpp`.
///
/// Matches left-to-right `Vector3::operator*(Coord)` (`f32`) multiplication with `mass`
/// followed by `Coord(1.0 / 4500)`.
#[inline]
pub fn motorcycle_friction(speed: [f32; 3], mass: f32) -> [f32; 3] {
    let f0 =
        speed[0] * speed[0].abs() * 10.0_f32 + speed[0] * 20.0_f32 + f_sign(speed[0]) * 10.0_f32;
    let f1 =
        speed[1] * speed[1].abs() * 7.0_f32 + speed[1] * 20.0_f32 + f_sign(speed[1]) * 10.0_f32;
    let f2 =
        speed[2] * speed[2].abs() * 5.0_f32 + speed[2] * 20.0_f32 + f_sign(speed[2]) * 10.0_f32;
    [
        (f0 * mass) * MOTORCYCLE_INV_MASS_SCALE,
        (f1 * mass) * MOTORCYCLE_INV_MASS_SCALE,
        (f2 * mass) * MOTORCYCLE_INV_MASS_SCALE,
    ]
}

const TANK_INV_MASS_SCALE: f32 = 1.0_f32 / 60000.0_f32;
const SHIP_INV_MASS_SCALE: f32 = (1.0_f64 / 60000.0_f64) as f32;

/// Matches `Tank::Friction` in `Tank.cpp`.
///
/// Preserves exact C++ `f32` arithmetic and left-to-right `Vector3::operator*(Coord)`
/// multiplication with `mass` followed by `1.0f / 60000`.
#[inline]
pub fn tank_friction(speed: [f32; 3], mass: f32) -> [f32; 3] {
    let f0 =
        speed[0] * speed[0].abs() * 50.0_f32 + speed[0] * 1500.0_f32 + f_sign(speed[0]) * 300.0_f32;
    let f1 =
        speed[1] * speed[1].abs() * 50.0_f32 + speed[1] * 1100.0_f32 + f_sign(speed[1]) * 60.0_f32;
    let f2 =
        speed[2] * speed[2].abs() * 15.0_f32 + speed[2] * 100.0_f32 + f_sign(speed[2]) * 10.0_f32;
    [
        (f0 * mass) * TANK_INV_MASS_SCALE,
        (f1 * mass) * TANK_INV_MASS_SCALE,
        (f2 * mass) * TANK_INV_MASS_SCALE,
    ]
}

/// Matches the pure local-space land friction force `pForce` in `Tank::LandFriction`
/// (`Tank.cpp`).
#[inline]
pub fn tank_land_friction_force(f_speed: [f32; 3], brake_friction: bool) -> [f32; 3] {
    let f0 = f_speed[0] * 2000.0_f32 + f_sign(f_speed[0]) * 30000.0_f32;
    let f1 = f_speed[1] * 8000.0_f32 + f_sign(f_speed[1]) * 5000.0_f32;
    let f2 = if brake_friction {
        f_speed[2] * 200.0_f32 + f_sign(f_speed[2]) * 40000.0_f32
    } else {
        f_speed[2] * 100.0_f32 + f_sign(f_speed[2]) * 2000.0_f32
    };
    [f0, f1, f2]
}

/// Matches the soft-surface land-moved friction force `pForce` in `Tank::LandFriction`
/// (`Tank.cpp`).
///
/// Uses `if soft > 1.0 { soft = 1.0; }` to preserve `saturateMin(soft, 1)` NaN behavior.
#[inline]
pub fn tank_land_moved_friction_force(
    speed: [f32; 3],
    has_texture: bool,
    roughness: f32,
    brake_friction: bool,
) -> [f32; 3] {
    let mut soft = 0.0_f32;
    if has_texture {
        soft = roughness * 0.7_f32;
        if soft > 1.0_f32 {
            soft = 1.0_f32;
        }
    }
    let mut land_moved = 0.01_f32 * soft;
    if brake_friction {
        land_moved *= 2.0_f32;
    }
    [speed[0] * 35.0_f32 * land_moved, 0.0_f32, speed[2] * 6.0_f32 * land_moved]
}

/// Matches static `AddFriction(Vector3Val force, Vector3Val friction)` in `Tank.cpp`.
///
/// Differs from `poseidon_world::sim::add_friction`: `Tank.cpp` clamps when
/// `res[i] * force[i] <= 0` (so zero products yield `+0.0`), whereas `Simul.cpp` uses `< 0`.
#[inline]
pub fn tank_add_friction(force: [f32; 3], friction: [f32; 3]) -> [f32; 3] {
    let mut res = [force[0] + friction[0], force[1] + friction[1], force[2] + friction[2]];
    for i in 0..3 {
        if res[i] * force[i] <= 0.0_f32 {
            res[i] = 0.0_f32;
        }
    }
    res
}

/// Matches `Ship::DragFriction` in `Ship.cpp`.
///
/// Matches left-to-right `Vector3::operator*(Coord)` (`f32`) multiplication with `mass`
/// followed by `Coord(1.0 / 60000)`.
#[inline]
pub fn ship_drag_friction(speed: [f32; 3], mass: f32) -> [f32; 3] {
    let f0 = f_sign(speed[0]) * 50.0_f32;
    let f1 =
        speed[1] * speed[1].abs() * 70.0_f32 + speed[1] * 1100.0_f32 + f_sign(speed[1]) * 20.0_f32;
    let f2 = f_sign(speed[2]) * 5.0_f32;
    [
        (f0 * mass) * SHIP_INV_MASS_SCALE,
        (f1 * mass) * SHIP_INV_MASS_SCALE,
        (f2 * mass) * SHIP_INV_MASS_SCALE,
    ]
}

/// Matches `Ship::DragForce` in `Ship.cpp`.
///
/// Matches left-to-right `Vector3::operator*(Coord)` (`f32`) multiplication with `mass`
/// followed by `Coord(1.0 / 60000)`.
#[inline]
pub fn ship_drag_force(speed: [f32; 3], mass: f32) -> [f32; 3] {
    let f0 = -speed[0] * speed[0].abs() * 3000.0_f32 - speed[0] * 30000.0_f32;
    let f1 = 0.0_f32;
    let f2 = -speed[2] * speed[2].abs() * 70.0_f32 - speed[2] * 50.0_f32;
    [
        (f0 * mass) * SHIP_INV_MASS_SCALE,
        (f1 * mass) * SHIP_INV_MASS_SCALE,
        (f2 * mass) * SHIP_INV_MASS_SCALE,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use poseidon_core::math::Vector3;

    #[test]
    fn gearbox_shift_helpers() {
        let mut wanted = 0;
        let mut ch_time = 0;
        change_gear_up(&mut wanted, &mut ch_time, 1000, 2, 0.5);
        assert_eq!((wanted, ch_time), (2, 1500));
        // Higher or equal gear_wanted only lowers change time.
        change_gear_up(&mut wanted, &mut ch_time, 1000, 2, 0.25);
        assert_eq!((wanted, ch_time), (2, 1250));
        change_gear_up(&mut wanted, &mut ch_time, 1000, 1, 2.0);
        assert_eq!((wanted, ch_time), (2, 1250));

        change_gear_down(&mut wanted, &mut ch_time, 2000, 1, 0.5);
        assert_eq!((wanted, ch_time), (1, 2500));
        change_gear_down(&mut wanted, &mut ch_time, 2000, 1, 0.2);
        assert_eq!((wanted, ch_time), (1, 2200));
        change_gear_down(&mut wanted, &mut ch_time, 2000, 3, 2.0);
        assert_eq!((wanted, ch_time), (1, 2200));
    }

    #[test]
    fn gearbox_change_and_modes() {
        let gears = [-0.5_f32, 0.0, 0.2, 0.1, 0.05];
        let mut gear = 2;
        let mut wanted = 2;
        let mut ch_time = 0;

        // Upshift queued at t=1000, committed once glob_time >= ch_time.
        assert!(!change(&gears, &mut gear, &mut wanted, &mut ch_time, 1000, 20.0));
        assert_eq!(wanted, 4);
        let due = ch_time;
        assert!(change(&gears, &mut gear, &mut wanted, &mut ch_time, due, 20.0));
        assert_eq!(gear, 4);

        assert_eq!(neutral(&gears, &mut gear), GearShiftStatus::Changed);
        assert_eq!(gear, 1);
        assert_eq!(neutral(&gears, &mut gear), GearShiftStatus::Unchanged);

        assert_eq!(reverse(&gears, &mut gear), GearShiftStatus::Changed);
        assert_eq!(gear, 0);
        assert_eq!(reverse(&gears, &mut gear), GearShiftStatus::Unchanged);

        assert_eq!(forward(&gears, &mut gear), GearShiftStatus::Changed);
        assert_eq!(gear, 2);
        assert_eq!(forward(&gears, &mut gear), GearShiftStatus::Unchanged);

        let no_special = [0.2_f32, 0.1];
        let mut g = 0;
        assert_eq!(neutral(&no_special, &mut g), GearShiftStatus::NotFound);
        assert_eq!(reverse(&no_special, &mut g), GearShiftStatus::NotFound);

        let no_fwd = [-0.2_f32, 0.0];
        let mut g2 = 0;
        assert_eq!(forward(&no_fwd, &mut g2), GearShiftStatus::NotFound);
    }

    #[test]
    fn lip_phase_int_and_float() {
        let items = [
            ManLipInfoItem { time: 0.0, phase: 2 },
            ManLipInfoItem { time: 0.11, phase: 5 },
            ManLipInfoItem { time: 0.22, phase: 3 },
            ManLipInfoItem { time: 0.33, phase: 0 },
        ];
        let mut cur = 0;
        let mut phase = 99;
        assert!(lip_get_phase_int(&items, &mut cur, 1.0, 0, 0, &mut phase));
        assert_eq!((cur, phase), (0, -1));
        assert!(lip_get_phase_int(&items, &mut cur, 1.0, 0, 150, &mut phase));
        assert_eq!((cur, phase), (2, 5));
        assert!(lip_get_phase_int(&items, &mut cur, 1.0, 0, 500, &mut phase));
        assert_eq!((cur, phase), (4, 0));

        // Float interpolation with frame = 0.11
        let frame = 0.11_f32;
        let inv_frame = (1.0_f64 / f64::from(frame)) as f32;
        let mut cur_f = 0;
        let p = lip_get_phase_float(&items, &mut cur_f, 1.0, 1000, 1150, frame, inv_frame);
        assert!(p.is_finite());
        assert_eq!(cur_f, 1);

        // Empty items at offset 0.
        let mut cur_e = 0;
        assert_eq!(lip_get_phase_float(&[], &mut cur_e, 1.0, 0, 0, frame, inv_frame), 0.0);
        let mut phase_e = 7;
        assert!(lip_get_phase_int(&[], &mut cur_e, 1.0, 0, 0, &mut phase_e));
        assert_eq!(phase_e, -1);

        // Past-end cursor.
        let mut past = (items.len() + 1) as i32;
        assert!(!lip_get_phase_int(&items, &mut past, 1.0, 0, 0, &mut phase));
        assert_eq!(lip_get_phase_float(&items, &mut past, 1.0, 0, 0, frame, inv_frame), -1.0);
    }

    #[test]
    fn tank_turret_stabilization() {
        assert!(should_transfer_network_tank_turret_state(true, true));
        assert!(should_transfer_network_tank_turret_state(true, false));
        assert!(should_transfer_network_tank_turret_state(false, false));
        assert!(!should_transfer_network_tank_turret_state(false, true));

        let body = Matrix3::rotation_y(0.3);
        let turret = Matrix4 {
            orientation: Matrix3::rotation_y(0.7),
            position: Vector3::new(1.0, 2.0, 3.0),
        };
        assert_eq!(build_commander_tank_turret_stabilization_frame(false, &body, &turret), body);
        assert_eq!(
            build_commander_tank_turret_stabilization_frame(true, &body, &turret),
            body * turret.orientation
        );
    }

    #[test]
    fn tank_exhaust_and_brake_lights() {
        assert_eq!(tank_exhaust_size(0.0).to_bits(), 0.3_f32.to_bits());
        assert_eq!(tank_exhaust_size(-5000.0).to_bits(), 0.3_f32.to_bits());
        assert_eq!(tank_exhaust_size(16000.0).to_bits(), 1.0_f32.to_bits());
        assert_eq!(tank_exhaust_size(48000.0).to_bits(), 3.0_f32.to_bits());
        assert_eq!(tank_exhaust_size(100000.0).to_bits(), 3.0_f32.to_bits());
        assert_eq!(tank_exhaust_size(f32::INFINITY).to_bits(), 3.0_f32.to_bits());
        assert_eq!(tank_exhaust_size(f32::NEG_INFINITY).to_bits(), 0.3_f32.to_bits());
        assert!(tank_exhaust_size(f32::NAN).is_nan());

        assert!(tank_brake_lights_on(1000, 1000));
        assert!(tank_brake_lights_on(601, 1000));
        assert!(!tank_brake_lights_on(600, 1000));
        assert!(!tank_brake_lights_on(0, 1000));
        // Wrapping subtraction matches C++ Time::operator-.
        assert!(!tank_brake_lights_on(i32::MIN, i32::MIN));
    }

    #[test]
    fn track_alpha_step_and_byte() {
        // Normal decay staying above 0.05.
        let (a, del) = step_track_alpha(1.0, true, 0.2, 1.0);
        assert_eq!(a.to_bits(), 0.8_f32.to_bits());
        assert!(!del);

        // Exact f32 literal 0.05_f32 is > 0.05_f64 in double precision, so NOT deleted!
        let (a_eq, del_eq) = step_track_alpha(0.05_f32, true, 0.0, 1.0);
        assert_eq!(a_eq.to_bits(), 0.05_f32.to_bits());
        assert!(!del_eq);

        // Just below 0.05_f64 is deleted and zeroed.
        let below = 0.04999999_f32;
        assert_eq!(step_track_alpha(below, true, 0.0, 1.0), (0.0, true));

        // Non-shadow vehicle resets alpha to 0 before decay, triggering deletion.
        assert_eq!(step_track_alpha(1.0, false, 0.0, 1.0), (0.0, true));
        // Unless negative delta_t * inv_ttl raises it back above 0.05.
        let (a_rev, del_rev) = step_track_alpha(1.0, false, -0.5, 1.0);
        assert_eq!(a_rev.to_bits(), 0.5_f32.to_bits());
        assert!(!del_rev);

        // NaN fails `<= 0.05`, stays NaN and not deleted.
        let (a_nan, del_nan) = step_track_alpha(f32::NAN, true, 0.1, 1.0);
        assert!(a_nan.is_nan());
        assert!(!del_nan);

        // track_alpha_to_byte matches toIntFloor(alpha * 255) clamped to [0, 255].
        assert_eq!(track_alpha_to_byte(0.0), 0);
        assert_eq!(track_alpha_to_byte(-1.0), 0);
        assert_eq!(track_alpha_to_byte(f32::NEG_INFINITY), 0);
        assert_eq!(track_alpha_to_byte(f32::NAN), 0);
        // toIntFloor(255.0) = toInt(254.5) = 254 (round-to-nearest, ties-to-even).
        assert_eq!(track_alpha_to_byte(1.0), 254);
        assert_eq!(track_alpha_to_byte(2.0), 255);
        assert_eq!(track_alpha_to_byte(f32::INFINITY), 255);
        // 0.5 * 255 = 127.5; toInt(127.5 - 0.5) = toInt(127.0) = 127.
        assert_eq!(track_alpha_to_byte(0.5), 127);
    }

    #[test]
    fn tank_steer_precision_and_exhaust() {
        assert_eq!(tank_steer_ahead(2.5, true, true, false).to_bits(), 20.0_f32.to_bits());
        assert_eq!(tank_steer_ahead(2.5, true, true, true).to_bits(), 2.5_f32.to_bits());
        assert_eq!(tank_steer_ahead(2.5, true, false, false).to_bits(), 2.5_f32.to_bits());
        assert_eq!(tank_steer_ahead(2.5, false, true, false).to_bits(), 2.5_f32.to_bits());

        assert_eq!(tank_precision(1.5, true, true).to_bits(), 4.5_f32.to_bits());
        assert_eq!(tank_precision(1.5, true, false).to_bits(), 1.5_f32.to_bits());
        assert_eq!(tank_precision(1.5, false, true).to_bits(), 1.5_f32.to_bits());

        let p = tank_exhaust_params(0.5, 0.9, 0.25, false, 0.6);
        let more_thrust = 0.2_f32;
        let intensity = (((f64::from(0.5_f32) * 0.3_f64
            + f64::from(more_thrust * 3.0_f32)
            + 0.1_f64) as f32) as f64
            + f64::from(0.25_f32) * 0.2_f64) as f32
            * 1.25_f32;
        assert_eq!(p.alpha.to_bits(), ((f64::from(intensity) * 0.3_f64) as f32).to_bits());
        assert_eq!(
            p.density.to_bits(),
            ((f64::from(intensity) * 0.5_f64 + 0.05_f64) as f32).to_bits()
        );
        assert_eq!(p.speed_scale.to_bits(), (9.0_f32 * 0.6_f32).to_bits());
        assert_eq!(p.color_scale.to_bits(), 0.75_f32.to_bits());

        // gear_sound overrides base intensity to 1.0 before damage scaling.
        let pg = tank_exhaust_params(0.0, 0.0, 0.5, true, 2.5);
        assert_eq!(pg.speed_scale.to_bits(), 9.0_f32.to_bits());
        assert_eq!(pg.color_scale.to_bits(), 0.5_f32.to_bits());
        let g_int = ((1.0_f64 + f64::from(0.5_f32) * 0.2_f64) as f32) * 1.5_f32;
        assert_eq!(pg.alpha.to_bits(), ((f64::from(g_int) * 0.3_f64) as f32).to_bits());

        // NaN exhaust_size propagates through floatMin(1, exhaust_size).
        let pn = tank_exhaust_params(0.0, 0.0, 0.0, false, f32::NAN);
        assert!(pn.speed_scale.is_nan());
    }

    #[test]
    fn track_step_precision_and_winding() {
        assert_eq!(track_step_sim_precision(0.0).to_bits(), 0.1_f32.to_bits());
        assert_eq!(track_step_sim_precision(1.0).to_bits(), 0.1_f32.to_bits());
        assert_eq!(track_step_sim_precision(2.0).to_bits(), 0.1_f32.to_bits());
        assert_eq!(
            track_step_sim_precision(10.0).to_bits(),
            ((10.0_f64 * 0.05_f64) as f32).to_bits()
        );
        assert!(track_step_sim_precision(f32::NAN).is_nan());

        let mut v = [1, 0, 2, 3];
        assert!(track_step_flip_quad_winding(0.5, &mut v));
        assert_eq!(v, [0, 1, 3, 2]);
        assert!(!track_step_flip_quad_winding(0.0, &mut v));
        assert_eq!(v, [0, 1, 3, 2]);
        assert!(!track_step_flip_quad_winding(-1.0, &mut v));
        assert_eq!(v, [0, 1, 3, 2]);
        assert!(!track_step_flip_quad_winding(f32::NAN, &mut v));
        assert_eq!(v, [0, 1, 3, 2]);
    }

    #[test]
    fn parachute_body_friction_cases() {
        assert_eq!(parachute_body_friction([0.0, 0.0, 0.0], 0.0), [0.0, 0.0, 0.0]);
        assert_eq!(parachute_body_friction([1.0, 2.0, -3.0], 1.0), [40.0, 320.0, -180.0]);
        let neg = parachute_body_friction([-2.0, -1.0, 4.0], 0.5);
        assert!(neg[0] < 0.0 && neg[1] < 0.0 && neg[2] > 0.0);
        let tiny = parachute_body_friction([1e-10, -1e-10, 1e-20], 0.0);
        assert!(tiny.iter().all(|v| v.is_finite()));
        let big = parachute_body_friction([1e10, -1e10, 1e10], 1.0);
        assert!(big[0] > 0.0 && big[1] < 0.0 && big[2] > 0.0);
        let nan_out = parachute_body_friction([f32::NAN, 1.0, 2.0], 0.5);
        assert!(nan_out[0].is_nan());
        assert!(nan_out[1].is_finite());
        let nan_open = parachute_body_friction([1.0, 2.0, 3.0], f32::NAN);
        assert!(nan_open.iter().all(|v| v.is_nan()));
    }

    #[test]
    fn seagull_body_friction_cases() {
        assert_eq!(seagull_body_friction([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
        let pos = seagull_body_friction([1.0, 2.0, 3.0]);
        assert!(pos[0] > 0.0 && pos[1] > 0.0 && pos[2] > 0.0);
        let neg = seagull_body_friction([-1.0, -2.0, -3.0]);
        assert_eq!(neg[0].to_bits(), (-pos[0]).to_bits());
        assert_eq!(neg[1].to_bits(), (-pos[1]).to_bits());
        assert_eq!(neg[2].to_bits(), (-pos[2]).to_bits());
        let tiny = seagull_body_friction([1e-20, -1e-20, 1e-30]);
        assert!(tiny.iter().all(|v| v.is_finite()));
        let large = seagull_body_friction([1e6, -1e6, 1e6]);
        assert!(large.iter().all(|v| v.is_finite()));
        let nan_out = seagull_body_friction([f32::NAN, 1.0, 0.0]);
        assert!(nan_out[0].is_nan());
        assert!(nan_out[1].is_finite());
        assert_eq!(nan_out[2], 0.0);
    }

    #[test]
    fn seagull_wing_up_force_cases() {
        let z = seagull_wing_up_force([0.0, 0.0, 0.0], 0.0, 0.0);
        assert_eq!(z[0], 0.0);
        assert!(z[1].is_finite());
        assert_eq!(z[2], 0.0);

        let d = seagull_wing_up_force([1.0, -2.0, 5.0], 0.75, 0.3);
        assert_eq!(d[0], 0.0);
        assert!(d[1].is_finite() && d[2].is_finite());
        assert_ne!(d[2], 0.0);

        let neg = seagull_wing_up_force([-3.0, 4.0, -6.0], -0.5, -0.4);
        assert!(neg.iter().all(|v| v.is_finite()));

        let big = seagull_wing_up_force([0.0, 1e8, 1e8], 2.0, 0.2);
        assert!(big[1].is_finite() || big[1].is_infinite());

        let nan_x = seagull_wing_up_force([f32::NAN, 1.0, 2.0], 0.5, 0.1);
        assert!(nan_x[1].is_nan());
        assert!(nan_x[2].is_nan());

        let nan_dive = seagull_wing_up_force([1.0, 2.0, 3.0], 0.5, f32::NAN);
        assert!(nan_dive.iter().all(|v| v.is_nan()));
    }

    #[test]
    fn helicopter_body_friction_cases() {
        assert_eq!(helicopter_body_friction([0.0, 0.0, 0.0], 0.0, false), [0.0, 0.0, 0.0]);
        assert_eq!(helicopter_body_friction([0.0, 0.0, 0.0], 1.0, true), [0.0, 0.0, 0.0]);

        let small = helicopter_body_friction([2.0, -3.0, 4.0], 0.5, false);
        let large = helicopter_body_friction([2.0, -3.0, 4.0], 0.5, true);
        assert_eq!(small[0].to_bits(), large[0].to_bits());
        assert!(small[1] < 0.0 && large[1] < small[1]);
        assert!(large[2] > small[2]);

        let neg_small = helicopter_body_friction([-2.0, 3.0, -4.0], 0.5, false);
        assert_eq!(neg_small[0].to_bits(), (-small[0]).to_bits());
        assert_eq!(neg_small[1].to_bits(), (-small[1]).to_bits());
        assert_eq!(neg_small[2].to_bits(), (-small[2]).to_bits());

        let nan_eff = helicopter_body_friction([1.0, 2.0, 3.0], f32::NAN, true);
        assert!(nan_eff[0].is_nan() && nan_eff[1].is_nan());
        assert!(nan_eff[2].is_finite());
    }

    #[test]
    fn helicopter_rotor_up_force_cases() {
        let base = helicopter_rotor_up_force([0.0, 0.0, 0.0], 0.0, 0.0);
        assert_eq!(base[0].to_bits(), 0.0_f32.to_bits());
        assert_eq!(base[1].to_bits(), (-7000.0_f32).to_bits());
        assert_eq!(base[2].to_bits(), 0.0_f32.to_bits());

        // High altitude scaling at alt = 2000 scales force by exact C++ altCoef; alt = 3000 zeroes force.
        let at_1000 = helicopter_rotor_up_force([5.0, -2.0, 10.0], 0.5, 1000.0);
        let at_2000 = helicopter_rotor_up_force([5.0, -2.0, 10.0], 0.5, 2000.0);
        let at_3000 = helicopter_rotor_up_force([5.0, -2.0, 10.0], 0.5, 3000.0);
        let coef_2000 = 1.0_f32 - 1000.0_f32 * (1.0_f32 / 2000.0_f32);
        assert_eq!(at_2000[1].to_bits(), (at_1000[1] * coef_2000).to_bits());
        assert_eq!(at_2000[2].to_bits(), (at_1000[2] * coef_2000).to_bits());
        assert_eq!(at_3000[1], 0.0);
        assert_eq!(at_3000[2], 0.0);

        // Above altNoForce (3000) force flips negative (matches original C++ behavior).
        let at_4000 = helicopter_rotor_up_force([5.0, -2.0, 10.0], 0.5, 4000.0);
        let coef_4000 = 1.0_f32 - 3000.0_f32 * (1.0_f32 / 2000.0_f32);
        assert_eq!(at_4000[1].to_bits(), (at_1000[1] * coef_4000).to_bits());
        assert_eq!(at_4000[0].to_bits(), (-0.0_f32).to_bits());

        let nan_out = helicopter_rotor_up_force([f32::NAN, 0.0, 0.0], 0.5, 500.0);
        assert!(nan_out[1].is_nan());
    }

    #[test]
    fn airplane_up_force_cases() {
        // Out-of-range speed indices return 0.
        assert_eq!(airplane_up_force(-10.0, 0.0, 100.0), 0.0);
        assert_eq!(airplane_up_force(200.0, 0.0, 100.0), 0.0);

        // Normal lift region.
        let lift = airplane_up_force(100.0, 0.0, 200.0);
        assert!(lift > 0.0 && lift.is_finite());

        // Deep stall (aoa + neutral > 2 * maxAoa) clamps aoa to 0.
        assert_eq!(airplane_up_force(100.0, 1.0, 200.0), 0.0);

        // Negative aoa clamps to minAoa.
        let neg_min = airplane_up_force(100.0, -1.0, 200.0);
        let neg_more = airplane_up_force(100.0, -5.0, 200.0);
        assert!(neg_min < 0.0);
        assert_eq!(neg_min.to_bits(), neg_more.to_bits());
    }

    #[test]
    fn car_and_motorcycle_friction_cases() {
        assert_eq!(car_friction([0.0, 0.0, 0.0], 1700.0), [0.0, 0.0, 0.0]);
        assert_eq!(motorcycle_friction([0.0, 0.0, 0.0], 4500.0), [0.0, 0.0, 0.0]);

        let c_pos = car_friction([1.0, 2.0, 3.0], 1700.0);
        let c_neg = car_friction([-1.0, -2.0, -3.0], 1700.0);
        assert!(c_pos.iter().all(|&v| v > 0.0));
        for i in 0..3 {
            assert_eq!(c_neg[i].to_bits(), (-c_pos[i]).to_bits());
        }

        let m_pos = motorcycle_friction([1.0, 2.0, 3.0], 4500.0);
        assert!(m_pos.iter().all(|&v| v > 0.0));
        let m_zero_mass = motorcycle_friction([10.0, -5.0, 2.0], 0.0);
        assert_eq!(m_zero_mass, [0.0, -0.0, 0.0]);
    }

    #[test]
    fn tank_friction_and_land_friction_cases() {
        assert_eq!(tank_friction([0.0, 0.0, 0.0], 60000.0), [0.0, 0.0, 0.0]);
        let t_pos = tank_friction([1.0, 2.0, 3.0], 60000.0);
        let t_neg = tank_friction([-1.0, -2.0, -3.0], 60000.0);
        assert!(t_pos.iter().all(|&v| v > 0.0));
        for i in 0..3 {
            assert_eq!(t_neg[i].to_bits(), (-t_pos[i]).to_bits());
        }
        assert!(tank_friction([f32::NAN, 1.0, 2.0], 40000.0)[0].is_nan());
        assert_eq!(tank_friction([5.0, -3.0, 2.0], 0.0), [0.0, -0.0, 0.0]);

        assert_eq!(tank_land_friction_force([0.0, 0.0, 0.0], false), [0.0, 0.0, 0.0]);
        assert_eq!(tank_land_friction_force([0.0, 0.0, 0.0], true), [0.0, 0.0, 0.0]);
        let lf = tank_land_friction_force([1.0, -2.0, 3.0], false);
        let lf_b = tank_land_friction_force([1.0, -2.0, 3.0], true);
        assert_eq!(lf[0].to_bits(), lf_b[0].to_bits());
        assert_eq!(lf[1].to_bits(), lf_b[1].to_bits());
        assert!(lf_b[2] > lf[2]);

        let lmf_none = tank_land_moved_friction_force([10.0, 5.0, -4.0], false, 2.0, true);
        assert_eq!(lmf_none, [0.0, 0.0, -0.0]);
        let lmf = tank_land_moved_friction_force([10.0, 5.0, -4.0], true, 0.5, false);
        let lmf_b = tank_land_moved_friction_force([10.0, 5.0, -4.0], true, 0.5, true);
        assert_eq!(lmf[1], 0.0);
        assert_eq!(lmf_b[0].to_bits(), (lmf[0] * 2.0_f32).to_bits());
        assert_eq!(lmf_b[2].to_bits(), (lmf[2] * 2.0_f32).to_bits());
        // Roughness saturates at 1.0 after * 0.7.
        let lmf_sat = tank_land_moved_friction_force([10.0, 0.0, 10.0], true, 5.0, false);
        let lmf_cap = tank_land_moved_friction_force([10.0, 0.0, 10.0], true, 1.0 / 0.7, false);
        assert_eq!(lmf_sat[0].to_bits(), lmf_cap[0].to_bits());
        // NaN roughness propagates through saturateMin.
        let lmf_nan = tank_land_moved_friction_force([1.0, 1.0, 1.0], true, f32::NAN, false);
        assert!(lmf_nan[0].is_nan() && lmf_nan[2].is_nan());
        assert_eq!(lmf_nan[1], 0.0);
    }

    #[test]
    fn tank_add_friction_cases() {
        // Normal reduction.
        assert_eq!(tank_add_friction([10.0, -10.0, 5.0], [-3.0, 4.0, -2.0]), [7.0, -6.0, 3.0]);
        // Sign reversal clamps to +0.0.
        let clamped = tank_add_friction([10.0, -10.0, 0.0], [-15.0, 15.0, -5.0]);
        assert_eq!(clamped[0].to_bits(), 0.0_f32.to_bits());
        assert_eq!(clamped[1].to_bits(), 0.0_f32.to_bits());
        // Zero force satisfies `res * force <= 0`, yielding +0.0 (unlike Simul.cpp `< 0`).
        assert_eq!(clamped[2].to_bits(), 0.0_f32.to_bits());
        // Exact cancellation produces +0.0.
        assert_eq!(tank_add_friction([-5.0, 5.0, -0.0], [5.0, -5.0, -0.0]), [0.0, 0.0, 0.0]);
        // NaN fails `<= 0` and stays NaN.
        let n = tank_add_friction([f32::NAN, 1.0, 2.0], [1.0, f32::NAN, 0.0]);
        assert!(n[0].is_nan() && n[1].is_nan());
        assert_eq!(n[2].to_bits(), 2.0_f32.to_bits());
    }

    #[test]
    fn ship_drag_cases() {
        assert_eq!(ship_drag_friction([0.0, 0.0, 0.0], 60000.0), [0.0, 0.0, 0.0]);
        assert_eq!(ship_drag_force([0.0, 0.0, 0.0], 60000.0), [-0.0, 0.0, -0.0]);

        let sf_pos = ship_drag_friction([2.0, 3.0, 4.0], 60000.0);
        let sf_neg = ship_drag_friction([-2.0, -3.0, -4.0], 60000.0);
        assert!(sf_pos.iter().all(|&v| v > 0.0));
        for i in 0..3 {
            assert_eq!(sf_neg[i].to_bits(), (-sf_pos[i]).to_bits());
        }

        let df_pos = ship_drag_force([2.0, 3.0, 4.0], 60000.0);
        let df_neg = ship_drag_force([-2.0, -3.0, -4.0], 60000.0);
        assert!(df_pos[0] < 0.0 && df_pos[1] == 0.0 && df_pos[2] < 0.0);
        assert_eq!(df_neg[0].to_bits(), (-df_pos[0]).to_bits());
        assert_eq!(df_neg[1], 0.0);
        assert_eq!(df_neg[2].to_bits(), (-df_pos[2]).to_bits());

        assert!(ship_drag_friction([f32::NAN, 1.0, 1.0], 60000.0)[0].is_finite());
        assert!(ship_drag_friction([1.0, f32::NAN, 1.0], 60000.0)[1].is_nan());
        assert!(ship_drag_force([f32::NAN, 1.0, 1.0], 60000.0)[0].is_nan());
    }
}
