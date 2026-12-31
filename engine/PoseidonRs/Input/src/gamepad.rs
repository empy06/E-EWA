//! Gamepad: the state the bindings look at. Replaces `Input/GamepadState.hpp`.

use crate::UiTime;

/// A, B, X, Y, left and right shoulder, left and right trigger, back, start, left and right stick.
pub const PAD_BUTTONS: usize = 12;
/// Directions clockwise from up.
pub const PAD_POV: usize = 8;
pub const PAD_AXES: usize = 8;

const AXIS_STEP: i32 = 20;
const AXIS_BIG_STEP: i32 = 80;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PadSettings {
    pub reverse_y: bool,
    pub stick_dead_zone: f32,
    pub trigger_dead_zone: f32,
    pub look_sensitivity: f32,
}

impl Default for PadSettings {
    fn default() -> Self {
        Self {
            reverse_y: false,
            stick_dead_zone: 0.21,
            trigger_dead_zone: 0.10,
            look_sensitivity: 1.0,
        }
    }
}

/// The arrays of `GamepadState`.
pub struct Gamepad<'a> {
    pub pov: &'a mut [bool; PAD_POV],
    pub pov_before: &'a mut [bool; PAD_POV],
    pub pov_edges: &'a mut [bool; PAD_POV],
    /// 0 or 1.
    pub buttons: &'a mut [f32; PAD_BUTTONS],
    pub button_edges: &'a mut [bool; PAD_BUTTONS],
    pub axes: &'a mut [f32; PAD_AXES],
    /// Where each axis, in hundredths, was when it last moved far enough.
    pub last: &'a mut [i32; PAD_AXES],
    pub last_active: &'a mut [UiTime; PAD_AXES],
    pub big_last: &'a mut [i32; PAD_AXES],
    pub big_last_active: &'a mut [UiTime; PAD_AXES],
}

impl Gamepad<'_> {
    /// Nothing is pressed.
    pub fn release(&mut self) {
        self.buttons.fill(0.0);
        self.button_edges.fill(false);
        self.pov.fill(false);
        self.pov_edges.fill(false);
        self.axes.fill(0.0);
    }

    /// The gamepad is gone.
    pub fn disconnect(&mut self) {
        self.release();
        self.pov_before.fill(false);
    }

    /// Notes when axis `i` moved far from where it was.
    pub(crate) fn note_step(&mut self, i: usize, now: UiTime) {
        let axis = hundredths(self.axes[i]);
        if axis.wrapping_sub(self.last[i]).wrapping_abs() > AXIS_STEP {
            self.last[i] = axis;
            self.last_active[i] = now;
        }
    }

    /// Like [`note_step`](Self::note_step), for larger movements.
    pub fn note_big_step(&mut self, i: usize, now: UiTime) {
        let axis = hundredths(self.axes[i]);
        if axis.wrapping_sub(self.big_last[i]).wrapping_abs() > AXIS_BIG_STEP {
            self.big_last[i] = axis;
            self.big_last_active[i] = now;
        }
    }
}

/// DIVERGENCE: undefined in C++ for a value that is not a number, which is 0 here.
fn hundredths(axis: f32) -> i32 {
    (axis * 100.0) as i32
}

/// The storage behind a [`Gamepad`].
pub struct GamepadState {
    pub pov: [bool; PAD_POV],
    pub pov_before: [bool; PAD_POV],
    pub pov_edges: [bool; PAD_POV],
    pub buttons: [f32; PAD_BUTTONS],
    pub button_edges: [bool; PAD_BUTTONS],
    pub axes: [f32; PAD_AXES],
    pub last: [i32; PAD_AXES],
    pub last_active: [UiTime; PAD_AXES],
    pub big_last: [i32; PAD_AXES],
    pub big_last_active: [UiTime; PAD_AXES],
}

impl Default for GamepadState {
    fn default() -> Self {
        Self {
            pov: Default::default(),
            pov_before: Default::default(),
            pov_edges: Default::default(),
            buttons: Default::default(),
            button_edges: Default::default(),
            axes: Default::default(),
            last: Default::default(),
            last_active: [UiTime::MIN; PAD_AXES],
            big_last: Default::default(),
            big_last_active: [UiTime::MIN; PAD_AXES],
        }
    }
}

impl GamepadState {
    pub fn view(&mut self) -> Gamepad<'_> {
        Gamepad {
            pov: &mut self.pov,
            pov_before: &mut self.pov_before,
            pov_edges: &mut self.pov_edges,
            buttons: &mut self.buttons,
            button_edges: &mut self.button_edges,
            axes: &mut self.axes,
            last: &mut self.last,
            last_active: &mut self.last_active,
            big_last: &mut self.big_last,
            big_last_active: &mut self.big_last_active,
        }
    }
}
