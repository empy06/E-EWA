//! Rumble of a gamepad: the engine of a vehicle and one effect, mixed for its two motors.
//!
//! The game uses [`Rumble`], which replaces `SDLRumble` of `InputProcessingSdl.cpp`.
//! [`RumbleManager`] replaces the class of `RumbleManager.hpp`, which only tests use.

/// The left motor is slow and shakes, the right one is fast.
fn mix(engine: f32, effect: f32, max: fn(f32, f32) -> f32) -> (f32, f32) {
    let left = max(engine * 0.7, effect * 0.5);
    let right = max(engine * 0.3, effect * 1.0);
    (audible(left, 0.10, 0.20), audible(right, 0.05, 0.10))
}

/// Weak motors do not turn: off below `off`, and otherwise at least `least`.
fn audible(value: f32, off: f32, least: f32) -> f32 {
    if value < off {
        0.0
    } else if value < least {
        least
    } else {
        value
    }
}

/// Times are milliseconds, which wrap.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rumble {
    engine: f32,
    begin: f32,
    end: f32,
    started: u32,
    stops: u32,
}

impl Rumble {
    pub fn set_engine(&mut self, magnitude: f32) {
        self.engine = magnitude.abs();
    }

    pub fn play(&mut self, begin: f32, end: f32, seconds: f32, now: u32) {
        (self.begin, self.end) = (begin.abs(), end.abs());
        self.started = now;
        // DIVERGENCE: undefined in C++ for negative and huge times. This is what x86 does, where
        // a negative time ends the effect.
        self.stops = now.wrapping_add((seconds * 1000.0) as i64 as u32);
    }

    /// The strengths of the left and the right motor.
    pub fn motors(&self, now: u32) -> (u16, u16) {
        let effect = if now < self.stops {
            let passed = now.wrapping_sub(self.started) as f32;
            let time = passed / self.stops.wrapping_sub(self.started) as f32;
            self.begin + (self.end - self.begin) * time
        } else {
            0.0
        };
        let (left, right) = mix(self.engine, effect, f32::max);
        let strength = |motor: f32| (motor.min(1.0) * 65535.0) as u16;
        (strength(left), strength(right))
    }
}

/// `RumbleEffect`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RumbleEffect {
    pub begin: f32,
    pub end: f32,
    pub duration: f32,
    pub elapsed: f32,
    pub active: bool,
}

impl RumbleEffect {
    pub fn start(&mut self, begin: f32, end: f32, duration: f32) {
        *self = Self { begin: begin.abs(), end: end.abs(), duration, elapsed: 0.0, active: true };
    }

    pub fn stop(&mut self) {
        self.active = false;
        self.elapsed = 0.0;
    }

    /// The strength after another `delta` milliseconds.
    pub fn evaluate(&mut self, delta: f32) -> f32 {
        if !self.active || self.duration <= 0.0 {
            return 0.0;
        }
        self.elapsed += delta;
        if self.elapsed >= self.duration {
            self.active = false;
            return 0.0;
        }
        self.begin + (self.end - self.begin) * (self.elapsed / self.duration)
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RumbleManager {
    pub engine: f32,
    pub effect: RumbleEffect,
}

impl RumbleManager {
    pub fn set_engine(&mut self, magnitude: f32) {
        self.engine = magnitude.abs().clamp(0.0, 1.0);
    }

    pub fn stop(&mut self) {
        self.engine = 0.0;
        self.effect.stop();
    }

    pub fn evaluate(&mut self, delta: f32) -> (f32, f32) {
        let effect = self.effect.evaluate(delta);
        // std::max: where one is not a number, the first counts.
        let (left, right) = mix(self.engine, effect, |a, b| if a < b { b } else { a });
        (left.clamp(0.0, 1.0), right.clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_fades_over_its_time() {
        let mut rumble = Rumble::default();
        rumble.play(-1.0, 0.0, 0.1, u32::MAX - 200);
        let full = |part: f32| (part * 65535.0) as u16;
        assert_eq!(rumble.motors(u32::MAX - 200), (full(0.5), full(1.0)));
        assert_eq!(rumble.motors(u32::MAX - 150), (full(0.25), full(0.5)));
        assert_eq!(rumble.motors(u32::MAX - 100), (0, 0));
    }

    #[test]
    fn negative_time_plays_nothing() {
        let mut rumble = Rumble::default();
        rumble.play(1.0, 1.0, -1.0, 5000);
        assert_eq!(rumble.motors(5000), (0, 0));
    }

    #[test]
    fn weak_motors_are_off_or_lifted() {
        let mut manager = RumbleManager::default();
        manager.set_engine(0.14);
        assert_eq!(manager.evaluate(16.0), (0.0, 0.0));
        manager.set_engine(-0.2);
        assert_eq!(manager.evaluate(16.0), (0.2, 0.1));
        manager.set_engine(5.0);
        assert_eq!(manager.engine, 1.0);
        manager.stop();
        assert_eq!(manager.evaluate(16.0), (0.0, 0.0));
    }

    #[test]
    fn effect_of_the_manager_ends() {
        let mut manager = RumbleManager::default();
        manager.effect.start(-1.0, 0.0, 100.0);
        assert_eq!(manager.evaluate(50.0), (0.25, 0.5));
        assert_eq!(manager.evaluate(50.0), (0.0, 0.0));
        assert!(!manager.effect.active);
    }
}
