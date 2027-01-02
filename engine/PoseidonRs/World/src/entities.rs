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
}
