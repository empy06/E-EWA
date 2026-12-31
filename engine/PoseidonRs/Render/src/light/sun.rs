//! `LightSun::Recalculate` of `Lights.cpp`.

use std::f32::consts::PI;

use poseidon_core::math::{saturate, smaller, Matrix3, Vector3};

use crate::color::Color;

const fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::new(r, g, b)
}

const BACKGROUND: Color = rgb(0.55, 0.6, 0.8);
const FULL_SUN: Color = rgb(0.85, 0.75, 0.4);
const SUNSET: Color = rgb(0.8, 0.30, 0.23);
const MOONLIGHT: Color = Color::BLACK;

const SUNSET_SKY: Color = rgb(1.0, 0.2, 0.1);
const SUNSET_OBJECT: Color = rgb(1.0, 0.8, 0.1);
const SUNSET_HALO: Color = rgb(0.9, 0.4, 0.2);
const SUN_OBJECT: Color = rgb(1.0, 1.0, 0.9);
const SUN_HALO: Color = rgb(0.9, 0.9, 0.7);

const MOON_OBJECT: Color = rgb(0.9, 0.9, 1.0).with_alpha(0.7);
const MOON_HALO: Color = rgb(0.9, 0.9, 1.0).with_alpha(0.05);
const MOONSET_OBJECT: Color = rgb(0.9, 0.75, 0.4);
const MOONSET_HALO: Color = rgb(0.9, 0.5, 0.2);

/// An angle above or below the horizon at which something begins or ends. The numbers are what the
/// C++ compiler makes of it.
struct Limit {
    sin: f32,
    inv_sin: f32,
}

impl Limit {
    /// 1 at the horizon, 0 at the angle.
    fn nearness(&self, sin: f32) -> f32 {
        1.0 - sin * self.inv_sin
    }
}

/// 20 degrees: below, the sun and the moon change their colour.
const OBJECT_SUNSET: Limit = Limit { sin: 0.34202012, inv_sin: 2.9238045 };
/// 25 degrees: below, sunlight changes its colour.
const LIGHT_SUNSET: Limit = Limit { sin: 0.42261827, inv_sin: 2.3662016 };
/// 10 degrees under the horizon, all light of the sun is gone.
const NIGHT: Limit = Limit { sin: 0.17364818, inv_sin: 5.7587705 };
/// 5 degrees: below, lamps begin to be seen.
const LAMPS: Limit = Limit { sin: 0.08715574, inv_sin: 11.473714 };

/// `LightSun`: where the sun, the moon and the stars are, and their colours.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// The way of its light.
    pub direction: Vector3,
    /// The same, but not too flat.
    pub shadow_direction: Vector3,
    pub moon_direction: Vector3,
    /// Makes the lit side of the moon face the sun.
    pub moon_up: Vector3,
    pub stars: Matrix3,
    /// Its light without clouds.
    pub full: Color,
    pub ambient: Color,
    pub color: Color,
    pub object: Color,
    pub halo: Color,
    pub moon_object: Color,
    pub moon_halo: Color,
    pub sky: Color,
    /// The sky around it.
    pub sky_around: Color,
    /// 0.5 is a full moon.
    pub moon_phase: f32,
    /// 1 at night, 0 by day.
    pub night: f32,
    pub stars_visible: f32,
}

impl Sun {
    /// The `latitude` is the angle from the equator, negative in the north. Times are parts of a
    /// year and of a day.
    pub fn new(latitude: f32, time_in_year: f32, time_of_day: f32) -> Self {
        let sky = Sky::new(latitude, time_in_year, time_of_day);
        // A dark moon has 1 here, a full one -1.
        let cos_phase = -sky.sun.dot(sky.moon);
        let moon_halo_part = (cos_phase + 1.0) * 0.5;
        let moon_part = smaller(cos_phase + 1.0, 1.0);
        let moon_phase = (0.5 + f64::from(cos_phase.acos() / (2.0 * PI))) as f32;

        let sin = -sky.sun.y;
        let light = if sin < 0.0 { SunLight::night(-sin) } else { SunLight::day(sin.abs()) };
        let (moon_object, moon_halo) = moon_colors(-sky.moon.y);

        let ambient = saturate(sin * 1.5, 0.05, 1.0);
        let background = saturate(sin * 2.0, 0.03, 1.0);
        let direction = sky.sun.normalized();
        Self {
            direction,
            shadow_direction: shadow_direction(direction),
            moon_direction: sky.moon,
            moon_up: sky.moon - sky.sun,
            stars: sky.stars,
            full: light.full,
            ambient: (BACKGROUND * ambient).saturated(),
            color: light.color.saturated(),
            object: light.object,
            halo: light.halo,
            moon_object: moon_object.with_alpha(MOON_OBJECT.a * moon_part),
            moon_halo: moon_halo.with_alpha(MOON_HALO.a * moon_halo_part),
            sky: (BACKGROUND * background + light.full * 0.5).saturated(),
            sky_around: light.sky_around.saturated(),
            moon_phase,
            night: light.night,
            stars_visible: light.stars,
        }
    }
}

/// The directions from something in the sky to the camera.
struct Sky {
    sun: Vector3,
    moon: Vector3,
    stars: Matrix3,
}

impl Sky {
    /// Moves the earth and the moon around the sun.
    fn new(latitude: f32, time_in_year: f32, time_of_day: f32) -> Self {
        const DAY: f32 = (1.0 / 365.0) as f32;
        const LUNAR_MONTH: f32 = 28.0 * DAY;
        const ROUND: f32 = PI * 2.0;

        let months = f64::from(time_in_year) * (1.0 / f64::from(LUNAR_MONTH));
        let moon_turn = (0.5 + months) as f32;
        let moon_tilt = Matrix3::rotation_z(5.0 * PI / 180.0);
        let moon_orbit = moon_tilt * Matrix3::rotation_y(moon_turn * ROUND);
        let earth_orbit = Matrix3::rotation_y(time_in_year * ROUND);
        // Midnight is furthest from the sun.
        let turned = Matrix3::rotation_y(time_of_day * ROUND);
        let latitude = Matrix3::rotation_x(latitude);
        let earth_axis = Matrix3::rotation_x(23.0 * PI / 180.0);

        let to_camera = (earth_axis * turned * earth_orbit * latitude).inverse_rotation();
        let stars_to_camera = (turned * earth_orbit * latitude).inverse_rotation();
        let upright = Matrix3::rotation_x(-PI / 2.0);
        let convert = upright * to_camera;
        // North and south, and east and west, are the other way round.
        let turn = |v: Vector3| Vector3::new(-v.x, v.y, -v.z);
        let stars = upright * stars_to_camera;
        Self {
            sun: turn(convert * earth_orbit.direction),
            moon: turn(convert * moon_orbit.direction),
            stars: Matrix3 {
                aside: turn(stars.aside),
                up: turn(stars.up),
                direction: turn(stars.direction),
            },
        }
    }
}

struct SunLight {
    full: Color,
    color: Color,
    sky_around: Color,
    object: Color,
    halo: Color,
    night: f32,
    stars: f32,
}

impl SunLight {
    /// `sin` is that of the angle under the horizon.
    fn night(sin: f32) -> Self {
        let (full, sky_around, stars) = if sin > NIGHT.sin {
            (MOONLIGHT, Color::BLACK, 1.0)
        } else {
            let sunset = NIGHT.nearness(sin);
            (MOONLIGHT.toward(SUNSET, sunset), SUNSET_SKY * sunset, sin * NIGHT.inv_sin)
        };
        Self {
            full,
            color: SUNSET,
            sky_around,
            object: SUNSET_OBJECT,
            halo: SUNSET_HALO,
            night: 1.0,
            stars,
        }
    }

    fn day(sin: f32) -> Self {
        let (full, sky_around) = if sin > LIGHT_SUNSET.sin {
            (FULL_SUN, FULL_SUN)
        } else {
            let sunset = LIGHT_SUNSET.nearness(sin);
            let full = FULL_SUN.toward(SUNSET, sunset);
            (full, full.toward(SUNSET_SKY, sunset))
        };
        let (object, halo) = if sin > OBJECT_SUNSET.sin {
            (SUN_OBJECT, SUN_HALO)
        } else {
            let sunset = OBJECT_SUNSET.nearness(sin);
            (SUN_OBJECT.toward(SUNSET_OBJECT, sunset), SUN_HALO.toward(SUNSET_HALO, sunset))
        };
        let night = if sin > LAMPS.sin { 0.0 } else { LAMPS.nearness(sin) };
        Self { full, color: full, sky_around, object, halo, night, stars: 0.0 }
    }
}

/// The colours of the moon and its halo; `sin` is that of its angle above the horizon.
fn moon_colors(sin: f32) -> (Color, Color) {
    if sin < 0.0 {
        (MOONSET_OBJECT, MOONSET_HALO)
    } else if sin > OBJECT_SUNSET.sin {
        (MOON_OBJECT, MOON_HALO)
    } else {
        // C++ swaps the two, but not what makes them transparent.
        let sunset = OBJECT_SUNSET.nearness(sin);
        (MOON_HALO.toward(MOONSET_HALO, sunset), MOON_OBJECT.toward(MOONSET_OBJECT, sunset))
    }
}

fn shadow_direction(direction: Vector3) -> Vector3 {
    const FLATTEST: f32 = -0.2;
    if direction.y > FLATTEST {
        Vector3 { y: FLATTEST, ..direction }.normalized()
    } else {
        direction
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CROATIA: f32 = -40.0 * PI / 180.0;

    fn at(time_of_day: f32) -> Sun {
        Sun::new(CROATIA, 0.5, time_of_day)
    }

    #[test]
    fn noon() {
        let sun = at(0.5);
        assert!(sun.direction.y < -0.8 && sun.shadow_direction == sun.direction);
        assert_eq!((sun.night, sun.stars_visible), (0.0, 0.0));
        assert_eq!((sun.full, sun.object, sun.halo), (FULL_SUN, SUN_OBJECT, SUN_HALO));
    }

    #[test]
    fn midnight() {
        let sun = at(0.0);
        assert!(sun.direction.y > 0.2);
        assert!((sun.shadow_direction.y / FLATTEST_AFTER - 1.0).abs() < 0.1);
        assert_eq!((sun.night, sun.stars_visible), (1.0, 1.0));
        assert_eq!((sun.full, sun.sky_around), (Color::BLACK, Color::BLACK));
        assert!((sun.ambient.r - 0.55 * 0.05).abs() < 1e-6);
    }

    /// The direction gets its full length back.
    const FLATTEST_AFTER: f32 = -0.2;

    #[test]
    fn sunset() {
        let times = (0..1000).map(|i| at(0.5 + i as f32 / 2000.0));
        let sun = times.into_iter().find(|sun| sun.night > 0.5 && sun.night < 1.0).unwrap();
        assert!(sun.direction.y < 0.0 && sun.direction.y > -0.09);
        assert!(sun.full.b < FULL_SUN.b && sun.object.g < 1.0 && sun.halo.b < 0.7);
    }

    #[test]
    fn moon() {
        let phases: Vec<_> = (0..56).map(|i| Sun::new(CROATIA, i as f32 / 730.0, 0.0)).collect();
        assert!(phases.iter().all(|sun| (0.5..=1.0).contains(&sun.moon_phase)));
        assert!(phases.iter().any(|sun| sun.moon_phase < 0.55));
        assert!(phases.iter().any(|sun| sun.moon_phase > 0.95 && sun.moon_object.a < 0.1));
        assert_eq!(moon_colors(-0.1), (MOONSET_OBJECT, MOONSET_HALO));
        assert_eq!(moon_colors(0.5), (MOON_OBJECT, MOON_HALO));
        assert!(moon_colors(0.3).0.a < moon_colors(0.3).1.a);
    }
}
