//! Mouse: buttons, double clicks, how movement becomes cursor and aim, and its tuning.
//! Replaces `Input/MouseState.cpp`, `MouseTuning.hpp` and what `ProcessMouse_SDL` calculates.
//!
//! Left out: the queue of buttons, which belongs to the C++ class.

use crate::{saturate, UiTime};

pub const MOUSE_BUTTONS: usize = 8;

/// 4:3, for which the cursor speeds were chosen.
pub const BASE_ASPECT: f32 = 4.0 / 3.0;

const DOUBLE_CLICK_MS: i32 = 400;
const CURSOR_SCALE_Y: f32 = 1.0 / 150.0;
const CURSOR_LIMIT_X: f32 = 0.6;
const CURSOR_LIMIT_Y: f32 = 0.4;
const WHEEL_TO_CURSOR: f32 = 0.01;
/// The game counts as Windows does, SDL has 1 for each notch.
const WHEEL_UNITS: f32 = 120.0;
const ACTIVITY: f32 = 0.001;

/// `MouseState::ButtonEvent`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ButtonEvent {
    pub button: i32,
    pub down: bool,
}

/// `MouseTuning`: how movement feels. By default all of it is off.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tuning {
    pub base_scale: f32,
    /// Scale by `reference_dpi / mouse_dpi`.
    pub dpi_normalize: bool,
    pub mouse_dpi: i32,
    pub reference_dpi: i32,
    /// 0 to 0.95.
    pub smoothing: f32,
    pub acceleration: bool,
    /// 1 to 2.
    pub accel_exponent: f32,
    pub menu_cursor_scale: f32,
    /// Allow more sensitivities to be chosen.
    pub extended_range: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            base_scale: 1.5,
            dpi_normalize: false,
            mouse_dpi: 1600,
            reference_dpi: 1600,
            smoothing: 0.0,
            acceleration: false,
            accel_exponent: 1.0,
            menu_cursor_scale: 1.0,
            extended_range: false,
        }
    }
}

impl Tuning {
    pub fn dpi_factor(&self) -> f32 {
        if self.dpi_normalize && self.mouse_dpi > 0 {
            self.reference_dpi as f32 / self.mouse_dpi as f32
        } else {
            1.0
        }
    }

    pub fn sensitivity_range(&self) -> (f32, f32) {
        if self.extended_range {
            (0.05, 3.0)
        } else {
            (0.5, 2.0)
        }
    }

    /// Brings all values into their ranges. Returns whether one was outside, or not a number.
    pub fn normalize(&mut self) -> bool {
        let before = *self;
        self.base_scale = self.base_scale.clamp(0.1, 3.0);
        self.mouse_dpi = self.mouse_dpi.clamp(100, 32000);
        self.reference_dpi = self.reference_dpi.clamp(100, 32000);
        self.smoothing = self.smoothing.clamp(0.0, 0.95);
        self.accel_exponent = self.accel_exponent.clamp(1.0, 2.0);
        self.menu_cursor_scale = self.menu_cursor_scale.clamp(0.1, 4.0);
        before != *self
    }
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub sensitivity_x: f32,
    pub sensitivity_y: f32,
    pub reverse_y: bool,
    /// Swap left and right.
    pub buttons_reversed: bool,
    pub tuning: Tuning,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sensitivity_x: 1.0,
            sensitivity_y: 1.0,
            reverse_y: false,
            buttons_reversed: false,
            tuning: Tuning::default(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Motion {
    /// What came since the last frame.
    pub pending_x: f32,
    pub pending_y: f32,
    pub pending_wheel: f32,
    pub smooth_x: f32,
    pub smooth_y: f32,
    /// The movement of this frame, without and with the settings.
    pub raw_x: f32,
    pub raw_y: f32,
    pub delta_x: f32,
    pub delta_y: f32,
    pub delta_wheel: f32,
    pub cursor_active: UiTime,
    pub turn_active: UiTime,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            pending_x: 0.0,
            pending_y: 0.0,
            pending_wheel: 0.0,
            smooth_x: 0.0,
            smooth_y: 0.0,
            raw_x: 0.0,
            raw_y: 0.0,
            delta_x: 0.0,
            delta_y: 0.0,
            delta_wheel: 0.0,
            cursor_active: UiTime::MIN,
            turn_active: UiTime::MIN,
        }
    }
}

impl Motion {
    pub fn moved(&mut self, x: f32, y: f32) {
        self.pending_x += x;
        self.pending_y += y;
    }

    pub fn wheel(&mut self, notches: f32) {
        self.pending_wheel += notches * WHEEL_UNITS;
    }

    pub fn discard(&mut self) {
        (self.pending_x, self.pending_y, self.pending_wheel) = (0.0, 0.0, 0.0);
        (self.smooth_x, self.smooth_y) = (0.0, 0.0);
    }

    pub fn flush(&mut self) {
        (self.raw_x, self.raw_y) = (0.0, 0.0);
        (self.delta_x, self.delta_y, self.delta_wheel) = (0.0, 0.0, 0.0);
    }
}

/// `MouseState::CursorAccum`: moved by the mouse and by the gamepad.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Cursor {
    pub x: f32,
    pub y: f32,
    pub aim_x: f32,
    pub aim_y: f32,
    pub aim_wheel: f32,
}

impl Cursor {
    pub fn forget_aim(&mut self) {
        (self.aim_x, self.aim_y, self.aim_wheel) = (0.0, 0.0, 0.0);
    }
}

/// `MouseState::CursorClamp`: where the cursor may go.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Bounds {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
}

impl Bounds {
    /// The whole window, seen from the part of it that has the menus: corners from 0 to 1.
    pub fn around_ui(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            min_x: left / (left - right) * 2.0 - 1.0,
            max_x: (1.0 - left) / (right - left) * 2.0 - 1.0,
            min_y: top / (top - bottom) * 2.0 - 1.0,
            max_y: (1.0 - top) / (bottom - top) * 2.0 - 1.0,
        }
    }
}

pub fn aspect(width: i32, height: i32) -> f32 {
    if height > 0 {
        width as f32 / height as f32
    } else {
        BASE_ASPECT
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MouseFrame {
    pub now: UiTime,
    /// Above 0, the game does not get what is done in a menu.
    pub focus_lost: i32,
    pub look_around: bool,
    pub bounds: Option<Bounds>,
    /// Of the part of the window that has the menus.
    pub cursor_aspect: f32,
    /// Of the window.
    pub aim_aspect: f32,
}

/// The state of `MouseState`: its arrays have one entry per button.
pub struct Mouse<'a> {
    pub held: &'a mut [f32; MOUSE_BUTTONS],
    /// The button went down in this frame.
    pub edges: &'a mut [bool; MOUSE_BUTTONS],
    /// It went down for the second time.
    pub double_edges: &'a mut [bool; MOUSE_BUTTONS],
    /// It is down for the second time.
    pub double_held: &'a mut [bool; MOUSE_BUTTONS],
    /// Milliseconds, 0 for never.
    pub last_pressed: &'a mut [i32; MOUSE_BUTTONS],
    pub motion: &'a mut Motion,
}

/// What [`Mouse::update`] has to tell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MouseOutcome {
    pub double_click: bool,
    /// The mouse turned while looking around, which counts as turning by keyboard.
    pub keyboard_turn: bool,
}

impl Mouse<'_> {
    pub fn update(
        &mut self,
        events: &[ButtonEvent],
        settings: &Settings,
        cursor: &mut Cursor,
        frame: &MouseFrame,
    ) -> MouseOutcome {
        let double_click = self.press(events, settings.buttons_reversed, frame.now);
        self.scale(settings);
        self.steer(settings, cursor, frame);

        let motion = &mut *self.motion;
        let aimed = cursor.aim_y.abs() + cursor.aim_x.abs() > ACTIVITY;
        let turned = motion.delta_x != 0.0 || motion.delta_y != 0.0 || aimed;
        if turned || motion.delta_wheel != 0.0 || self.held[..3].iter().any(|&held| held > 0.0) {
            motion.cursor_active = frame.now;
        }
        if turned && !frame.look_around {
            motion.turn_active = frame.now;
        }
        MouseOutcome { double_click, keyboard_turn: turned && frame.look_around }
    }

    /// Returns whether there was a double click.
    fn press(&mut self, events: &[ButtonEvent], reversed: bool, now: UiTime) -> bool {
        self.edges.fill(false);
        self.double_edges.fill(false);
        let mut double_click = false;
        for event in events {
            let button = if reversed && event.button < 2 {
                1_i32.wrapping_sub(event.button)
            } else {
                event.button
            };
            let Some(button) = usize::try_from(button).ok().filter(|&b| b < MOUSE_BUTTONS) else {
                continue;
            };
            if event.down {
                self.held[button] = 1.0;
                self.edges[button] = true;
                let last = self.last_pressed[button];
                // DIVERGENCE: the difference wraps where it overflows a C++ `int`.
                if last != 0 && now.0.wrapping_sub(last) <= DOUBLE_CLICK_MS {
                    self.double_edges[button] = true;
                    self.double_held[button] = true;
                    double_click = true;
                }
                self.last_pressed[button] = now.0;
            } else {
                self.held[button] = 0.0;
                self.double_held[button] = false;
            }
        }
        double_click
    }

    /// Smoothing, acceleration and sensitivity.
    fn scale(&mut self, settings: &Settings) {
        let tuning = &settings.tuning;
        let motion = &mut *self.motion;
        (motion.raw_x, motion.raw_y) = (motion.pending_x, motion.pending_y);

        let (mut x, mut y) = (motion.pending_x, motion.pending_y);
        if tuning.smoothing > 0.0 {
            let alpha = 1.0 - tuning.smoothing;
            motion.smooth_x += (x - motion.smooth_x) * alpha;
            motion.smooth_y += (y - motion.smooth_y) * alpha;
            (x, y) = (motion.smooth_x, motion.smooth_y);
        } else {
            (motion.smooth_x, motion.smooth_y) = (x, y);
        }
        if tuning.acceleration && tuning.accel_exponent > 1.0 {
            let speed = (x * x + y * y).sqrt();
            let factor = (1.0 + speed).powf(tuning.accel_exponent - 1.0);
            x *= factor;
            y *= factor;
        }
        let dpi = tuning.dpi_factor();
        motion.delta_x = x * settings.sensitivity_x * tuning.base_scale * dpi;
        motion.delta_y = y * settings.sensitivity_y * tuning.base_scale * dpi;
        motion.delta_wheel = motion.pending_wheel;
        (motion.pending_x, motion.pending_y, motion.pending_wheel) = (0.0, 0.0, 0.0);
    }

    fn steer(&self, settings: &Settings, cursor: &mut Cursor, frame: &MouseFrame) {
        let motion = &*self.motion;
        let limit_x = |x| saturate(x, -CURSOR_LIMIT_X, CURSOR_LIMIT_X);
        let aim_x = limit_x(motion.delta_x * (CURSOR_SCALE_Y / frame.aim_aspect));
        let cursor_x = limit_x(motion.delta_x * (CURSOR_SCALE_Y / frame.cursor_aspect));
        let y = saturate(motion.delta_y * CURSOR_SCALE_Y, -CURSOR_LIMIT_Y, CURSOR_LIMIT_Y);

        if frame.focus_lost <= 0 {
            cursor.aim_x += aim_x;
            if settings.reverse_y {
                cursor.aim_y -= y;
            } else {
                cursor.aim_y += y;
            }
        }
        cursor.x += cursor_x * settings.tuning.menu_cursor_scale;
        cursor.y += y * settings.tuning.menu_cursor_scale;
        cursor.aim_wheel += WHEEL_TO_CURSOR * motion.delta_wheel;

        if let Some(bounds) = frame.bounds {
            cursor.x = saturate(cursor.x, bounds.min_x, bounds.max_x);
            cursor.y = saturate(cursor.y, bounds.min_y, bounds.max_y);
        }
    }
}

/// The storage behind a [`Mouse`].
#[derive(Default)]
pub struct MouseState {
    pub held: [f32; MOUSE_BUTTONS],
    pub edges: [bool; MOUSE_BUTTONS],
    pub double_edges: [bool; MOUSE_BUTTONS],
    pub double_held: [bool; MOUSE_BUTTONS],
    pub last_pressed: [i32; MOUSE_BUTTONS],
    pub motion: Motion,
}

impl MouseState {
    pub fn view(&mut self) -> Mouse<'_> {
        Mouse {
            held: &mut self.held,
            edges: &mut self.edges,
            double_edges: &mut self.double_edges,
            double_held: &mut self.double_held,
            last_pressed: &mut self.last_pressed,
            motion: &mut self.motion,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: MouseFrame = MouseFrame {
        now: UiTime(1000),
        focus_lost: 0,
        look_around: false,
        bounds: None,
        cursor_aspect: BASE_ASPECT,
        aim_aspect: BASE_ASPECT,
    };

    fn run(state: &mut MouseState, events: &[ButtonEvent], settings: &Settings) -> Cursor {
        let mut cursor = Cursor::default();
        state.view().update(events, settings, &mut cursor, &FRAME);
        cursor
    }

    #[test]
    fn movement_becomes_cursor_and_aim() {
        let mut state = MouseState::default();
        state.motion.moved(20.0, 10.0);
        state.motion.wheel(1.0);
        let cursor = run(&mut state, &[], &Settings::default());
        assert_eq!((state.motion.delta_x, state.motion.delta_wheel), (30.0, 120.0));
        assert!((cursor.x - 0.15).abs() < 1e-6 && (cursor.aim_y - 0.1).abs() < 1e-6);
        assert_eq!(state.motion.turn_active, FRAME.now);
        state.motion.moved(20000.0, 0.0);
        let settings = Settings { reverse_y: true, ..Default::default() };
        assert_eq!(run(&mut state, &[], &settings).x, 0.6);
    }

    #[test]
    fn reversed_buttons_and_double_clicks() {
        let mut state = MouseState::default();
        let settings = Settings { buttons_reversed: true, ..Default::default() };
        let click = [(1, true), (1, false), (1, true), (7, true), (8, true)]
            .map(|(button, down)| ButtonEvent { button, down });
        run(&mut state, &click, &settings);
        assert!(state.edges[0] && state.double_edges[0] && !state.edges[1] && state.edges[7]);
        // -1 becomes 2, as in C++.
        run(&mut state, &[ButtonEvent { button: -1, down: true }], &settings);
        assert!(state.edges[2]);
    }

    #[test]
    fn looking_around_is_turning_by_keyboard() {
        let mut state = MouseState::default();
        state.motion.moved(1.0, 0.0);
        let frame = MouseFrame { look_around: true, ..FRAME };
        let (settings, mut cursor) = (Settings::default(), Cursor::default());
        assert!(state.view().update(&[], &settings, &mut cursor, &frame).keyboard_turn);
        assert_eq!(state.motion.turn_active, UiTime::MIN);
    }

    #[test]
    fn tuning_is_limited() {
        let mut tuning = Tuning::default();
        assert!(!tuning.normalize());
        tuning = Tuning { mouse_dpi: 1, smoothing: 2.0, dpi_normalize: true, ..tuning };
        assert!(tuning.normalize());
        assert_eq!((tuning.mouse_dpi, tuning.smoothing), (100, 0.95));
        assert_eq!(tuning.dpi_factor(), 16.0);
    }

    #[test]
    fn bounds_of_a_ui_in_the_middle() {
        assert_eq!(
            Bounds::around_ui(0.25, 0.0, 0.75, 1.0),
            Bounds { min_x: -2.0, max_x: 2.0, min_y: -1.0, max_y: 1.0 }
        );
        assert_eq!(aspect(16, 9), 16.0 / 9.0);
        assert_eq!(aspect(16, 0), BASE_ASPECT);
    }
}
