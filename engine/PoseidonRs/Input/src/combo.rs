//! Double taps and holds of one key. Replaces `Input/ComboDetector.cpp`, which only tests use.

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ComboState {
    #[default]
    Idle,
    WaitSecondTap,
    Holding,
}

/// `ComboDetector`. Times are milliseconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ComboDetector {
    /// Longest time between the taps, and of the first.
    pub double_tap_window: f32,
    /// From when a key counts as held.
    pub hold_threshold: f32,
    pub state: ComboState,
    pub timer: f32,
    pub hold_timer: f32,
    pub double_tap: bool,
    pub hold: bool,
}

impl Default for ComboDetector {
    fn default() -> Self {
        Self {
            double_tap_window: 300.0,
            hold_threshold: 400.0,
            state: ComboState::Idle,
            timer: 0.0,
            hold_timer: 0.0,
            double_tap: false,
            hold: false,
        }
    }
}

impl ComboDetector {
    pub fn update(&mut self, delta: f32) {
        self.double_tap = false;
        match self.state {
            ComboState::WaitSecondTap => {
                self.timer += delta;
                if self.timer > self.double_tap_window {
                    self.state = ComboState::Idle;
                    self.timer = 0.0;
                }
            }
            ComboState::Holding => {
                self.hold_timer += delta;
                self.hold |= self.hold_timer >= self.hold_threshold;
            }
            ComboState::Idle => {}
        }
    }

    pub fn press(&mut self) {
        self.double_tap |= self.state == ComboState::WaitSecondTap;
        self.state = ComboState::Holding;
        self.hold_timer = 0.0;
        self.hold = false;
    }

    pub fn release(&mut self) {
        if self.state != ComboState::Holding {
            return;
        }
        if self.hold_timer < self.double_tap_window {
            self.state = ComboState::WaitSecondTap;
            self.timer = 0.0;
        } else {
            self.state = ComboState::Idle;
        }
        self.hold = false;
    }

    pub fn reset(&mut self) {
        *self = Self {
            double_tap_window: self.double_tap_window,
            hold_threshold: self.hold_threshold,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_tap_within_the_window() {
        let mut combo = ComboDetector::default();
        combo.press();
        combo.update(50.0);
        combo.release();
        combo.update(100.0);
        combo.press();
        assert!(combo.double_tap);
        combo.update(16.0);
        assert!(!combo.double_tap);

        combo.reset();
        combo.press();
        combo.release();
        combo.update(301.0);
        combo.press();
        assert!(!combo.double_tap);
    }

    #[test]
    fn hold() {
        let mut combo = ComboDetector::default();
        combo.press();
        combo.update(399.0);
        assert!(!combo.hold);
        combo.update(1.0);
        assert!(combo.hold);
        combo.release();
        assert_eq!((combo.hold, combo.state), (false, ComboState::Idle));
    }
}
