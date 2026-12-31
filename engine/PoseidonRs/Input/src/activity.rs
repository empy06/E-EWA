//! Which device the player used last. Replaces the parts of `Input/InputSubsystem.cpp` that
//! compare times.

use crate::UiTime;

/// When each device last did something.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Activity {
    pub keyboard_move: UiTime,
    pub keyboard_cursor: UiTime,
    pub keyboard_turn: UiTime,
    pub keyboard_thrust: UiTime,
    pub mouse_cursor: UiTime,
    pub mouse_turn: UiTime,
    pub pad_move: UiTime,
    pub pad_thrust: UiTime,
    pub pad_enabled: bool,
    pub look_around: bool,
}

impl Default for Activity {
    fn default() -> Self {
        Self {
            keyboard_move: UiTime::MIN,
            keyboard_cursor: UiTime::MIN,
            keyboard_turn: UiTime::MIN,
            keyboard_thrust: UiTime::MIN,
            mouse_cursor: UiTime::MIN,
            mouse_turn: UiTime::MIN,
            pad_move: UiTime::MIN,
            pad_thrust: UiTime::MIN,
            pad_enabled: true,
            look_around: false,
        }
    }
}

/// The answers of `InputSubsystem`, named like its functions.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Active {
    pub mouse_turn: bool,
    pub mouse_cursor: bool,
    pub joystick: bool,
    pub joystick_thrust: bool,
    pub keyboard_cursor_more_recent: bool,
    pub mouse_cursor_recently: bool,
}

impl Activity {
    pub fn active(&self, now: UiTime) -> Active {
        let mouse_cursor = self.keyboard_cursor <= self.mouse_cursor;
        Active {
            mouse_turn: !self.look_around
                && mouse_cursor
                && self.keyboard_turn <= self.mouse_turn
                && self.pad_move <= self.mouse_turn,
            mouse_cursor,
            joystick: self.pad_enabled
                && self.keyboard_move < self.pad_move
                && (self.look_around || self.mouse_cursor <= self.pad_move),
            joystick_thrust: self.pad_enabled && self.pad_thrust > self.keyboard_thrust,
            keyboard_cursor_more_recent: !mouse_cursor,
            mouse_cursor_recently: self.mouse_cursor >= now.before(1.0),
        }
    }

    /// `ForgetKeys`: the keyboard was last, and `axes` have been still for long.
    pub fn forget(&mut self, now: UiTime, axes: [&mut [UiTime]; 2]) {
        axes.into_iter().for_each(|axes| axes.fill(now.before(120.0)));
        self.pad_move = now.before(1.0);
        self.keyboard_move = now.after(5.0);
        self.mouse_cursor = now.before(1.0);
        self.mouse_turn = now.before(1.0);
        self.keyboard_cursor = now;
        self.keyboard_turn = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_one_counts() {
        let now = UiTime(5000);
        let mut activity = Activity::default();
        assert!(activity.active(now).mouse_turn && !activity.active(now).joystick);
        activity.pad_move = UiTime(4000);
        assert!(!activity.active(now).mouse_turn && activity.active(now).joystick);
        activity.mouse_cursor = UiTime(4001);
        assert!(!activity.active(now).joystick);
        activity.look_around = true;
        assert!(activity.active(now).joystick);
        activity.pad_enabled = false;
        assert!(!activity.active(now).joystick);
        assert!(activity.active(now).mouse_cursor_recently);
        assert!(!activity.active(UiTime(5002)).mouse_cursor_recently);
    }

    #[test]
    fn forgotten_keys_leave_the_keyboard_active() {
        let mut activity = Activity::default();
        let (mut axes, mut big) = ([UiTime(0)], [UiTime(0)]);
        activity.forget(UiTime(1000), [&mut axes, &mut big]);
        assert_eq!((axes[0], big[0]), (UiTime(-119_000), UiTime(-119_000)));
        assert_eq!(activity.keyboard_move, UiTime(6000));
        assert!(activity.active(UiTime(1000)).keyboard_cursor_more_recent);
    }
}
