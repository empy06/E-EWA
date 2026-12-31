//! A frame of a gamepad: sticks, triggers and buttons to the state of [`Gamepad`], to the cursor
//! and to actions for menus. Replaces what `ProcessJoystick_SDL` calculates.
//!
//! Left out: finding and reading the gamepad, which is SDL.

use crate::gamepad::{PadSettings, PAD_AXES, PAD_BUTTONS, PAD_POV};
use crate::menu::{Repeater, UiAction};
use crate::mouse::Cursor;
use crate::queue::{Intent, UiQueue};
use crate::rumble::Rumble;
use crate::{saturate, Gamepad, UiTime};

const LOOK_SPEED: f32 = 0.2;
const LOOK_LIMIT_X: f32 = 0.6;
const LOOK_LIMIT_Y: f32 = 0.4;
const EDITOR_STICK: f32 = 0.5;

const LEFT_TRIGGER: usize = 6;
const RIGHT_TRIGGER: usize = 7;

/// What SDL says about the gamepad. The axes have the range of `i16`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PadReading {
    pub left_x: i16,
    pub left_y: i16,
    pub right_x: i16,
    pub right_y: i16,
    pub left_trigger: i16,
    pub right_trigger: i16,
    /// As in [`Gamepad::buttons`], where those of the triggers do not count.
    pub buttons: [bool; PAD_BUTTONS],
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct PadFrame {
    pub now: UiTime,
    /// `None` without a gamepad.
    pub reading: Option<PadReading>,
    /// A left stick moved by a test.
    pub synthetic: Option<(f32, f32)>,
    /// The world takes input.
    pub enabled: bool,
    pub settings: PadSettings,
    /// Above 0, the game does not get what is done in a menu.
    pub focus_lost: i32,
    /// A cutscene runs.
    pub camera_effect: bool,
    /// The mission editor is open.
    pub editor: bool,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PadOutcome {
    /// The left stick is used.
    pub moved: bool,
    /// The right stick moved the cursor.
    pub looked: bool,
    /// Press and release Escape.
    pub escape: bool,
}

/// What is remembered from one frame to the next.
#[derive(Clone, Debug, Default)]
pub struct Controller {
    pub rumble: Rumble,
    before: [bool; PAD_BUTTONS],
    /// The left mouse button is held for the editor.
    editor_click: bool,
    repeater: Repeater,
}

impl Controller {
    pub fn update(
        &mut self,
        pad: &mut Gamepad<'_>,
        cursor: &mut Cursor,
        queue: &mut UiQueue,
        frame: &PadFrame,
    ) -> PadOutcome {
        let mut outcome = PadOutcome::default();
        pad.release();
        if (frame.reading.is_none() && frame.synthetic.is_none()) || !frame.enabled {
            self.repeater.reset();
            return outcome;
        }
        let reading = frame.reading.unwrap_or_default();
        let settings = &frame.settings;
        let stick = |x: i16, y: i16| {
            let axis = |axis: i16| match frame.reading {
                Some(_) => dead_zone(unit(axis), settings.stick_dead_zone),
                None => 0.0,
            };
            (axis(x), axis(y))
        };

        let left = frame.synthetic.unwrap_or_else(|| stick(reading.left_x, reading.left_y));
        let left = circle_to_square(left);
        (pad.axes[0], pad.axes[1]) = left;
        outcome.moved = left.0.abs() > 0.1 || left.1.abs() > 0.1;

        let right = circle_to_square(stick(reading.right_x, reading.right_y));
        (pad.axes[3], pad.axes[4]) = right;
        // The left shoulder makes it turn the head instead.
        if !reading.buttons[4] && (right.0.abs() > 0.01 || right.1.abs() > 0.01) {
            look(cursor, right, frame);
            outcome.looked = true;
        }

        pad.axes[2] = unit(reading.right_trigger);
        pad.axes[5] = unit(reading.left_trigger);
        for i in 0..PAD_BUTTONS {
            let pressed = match i {
                LEFT_TRIGGER => pad.axes[5] > settings.trigger_dead_zone,
                RIGHT_TRIGGER => pad.axes[2] > settings.trigger_dead_zone,
                _ => reading.buttons[i],
            };
            pad.buttons[i] = f32::from(u8::from(pressed));
            pad.button_edges[i] = pressed && !self.before[i];
            self.before[i] = pressed;
        }

        let direction = pov(&reading);
        for i in 0..PAD_POV {
            pad.pov[i] = direction == Some(i);
            pad.pov_edges[i] = pad.pov[i] && !pad.pov_before[i];
            pad.pov_before[i] = pad.pov[i];
        }

        for i in 0..PAD_AXES {
            pad.note_step(i, frame.now);
            pad.note_big_step(i, frame.now);
        }
        self.send(pad, frame, queue);
        outcome.escape = pad.button_edges[1] && frame.camera_effect;
        outcome
    }

    /// The actions, in the order in which menus get them.
    fn send(&mut self, pad: &Gamepad<'_>, frame: &PadFrame, queue: &mut UiQueue) {
        let mut send = |action, fallback| queue.push_intent(Intent { action, fallback });
        for (direction, action) in
            [(0, UiAction::Up), (4, UiAction::Down), (6, UiAction::Left), (2, UiAction::Right)]
        {
            if pad.pov_edges[direction] {
                send(action, true);
            }
        }

        // In the editor, A is the left mouse button and the left stick moves in lists.
        let click = frame.editor && pad.buttons[0] > 0.0;
        if click != self.editor_click {
            self.editor_click = click;
            send(if click { UiAction::PrimaryDown } else { UiAction::PrimaryUp }, false);
        }
        let (x, y) = (pad.axes[0], pad.axes[1]);
        let directions = [
            (UiAction::Up, y < -EDITOR_STICK),
            (UiAction::Down, y > EDITOR_STICK),
            (UiAction::Left, x < -EDITOR_STICK),
            (UiAction::Right, x > EDITOR_STICK),
        ];
        if frame.editor && directions.iter().filter(|(_, pressed)| *pressed).count() == 1 {
            for (action, pressed) in directions {
                if self.repeater.emit(action, pressed, frame.now) {
                    send(action, false);
                }
            }
        } else {
            self.repeater.reset();
        }

        let buttons = [
            (0, UiAction::Confirm, true),
            (1, UiAction::Cancel, true),
            (2, UiAction::Preview, false),
            (3, UiAction::Delete, false),
            (4, UiAction::PreviousTab, false),
            (5, UiAction::NextTab, false),
            (6, UiAction::PagePrevious, true),
            (7, UiAction::PageNext, true),
            (9, UiAction::Pause, false),
        ];
        for (button, action, fallback) in buttons {
            if pad.button_edges[button] && !(frame.editor && button == 0) {
                send(action, fallback);
            }
        }
    }
}

fn unit(axis: i16) -> f32 {
    f32::from(axis) / 32767.0
}

fn dead_zone(value: f32, zone: f32) -> f32 {
    if value.abs() < zone {
        return 0.0;
    }
    (value - if value > 0.0 { zone } else { -zone }) / (1.0 - zone)
}

/// A stick moves in a circle, so in a diagonal neither axis would reach its end.
fn circle_to_square((x, y): (f32, f32)) -> (f32, f32) {
    let (x2, y2) = (x * x, y * y);
    let factor = if x2 < y2 && y2 > 0.0 {
        (1.0 + x2 / y2).sqrt()
    } else if x2 > 0.0 {
        (1.0 + y2 / x2).sqrt()
    } else {
        1.0
    };
    #[allow(clippy::manual_clamp)] // which keeps a value that is not a number
    let limit = |value: f32| value.min(1.0).max(-1.0);
    (limit(x * factor), limit(y * factor))
}

fn look(cursor: &mut Cursor, (x, y): (f32, f32), frame: &PadFrame) {
    let scale = LOOK_SPEED * frame.settings.look_sensitivity;
    let x = saturate(x * scale, -LOOK_LIMIT_X, LOOK_LIMIT_X);
    let y = saturate(y * scale, -LOOK_LIMIT_Y, LOOK_LIMIT_Y);
    if frame.focus_lost <= 0 {
        cursor.aim_x += x;
        cursor.aim_y += if frame.settings.reverse_y { -y } else { y };
    }
    cursor.x += x;
    cursor.y += y;
}

/// Clockwise from up. Opposite directions at the same time count in this order.
fn pov(reading: &PadReading) -> Option<usize> {
    let PadReading { up, down, left, right, .. } = *reading;
    let directions = [
        (up && right, 1),
        (right && down, 3),
        (down && left, 5),
        (left && up, 7),
        (up, 0),
        (right, 2),
        (down, 4),
        (left, 6),
    ];
    directions.iter().find(|(pressed, _)| *pressed).map(|&(_, direction)| direction)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamepad::GamepadState;

    fn frame(reading: PadReading) -> PadFrame {
        PadFrame {
            now: UiTime(1000),
            reading: Some(reading),
            synthetic: None,
            enabled: true,
            settings: PadSettings::default(),
            focus_lost: 0,
            camera_effect: false,
            editor: false,
        }
    }

    struct Rig {
        state: GamepadState,
        controller: Controller,
        cursor: Cursor,
    }

    impl Rig {
        fn new() -> Self {
            let (state, cursor) = (GamepadState::default(), Cursor::default());
            Self { state, controller: Controller::default(), cursor }
        }

        fn run(&mut self, frame: &PadFrame) -> (PadOutcome, Vec<UiAction>) {
            let (mut pad, mut queue) = (self.state.view(), UiQueue::new());
            let outcome = self.controller.update(&mut pad, &mut self.cursor, &mut queue, frame);
            (outcome, std::iter::from_fn(|| queue.next_intent()).map(|i| i.action).collect())
        }
    }

    #[test]
    fn a_diagonal_reaches_the_corner() {
        let (x, y) = circle_to_square((0.8, -0.8));
        assert_eq!((x, y), (1.0, -1.0));
        assert_eq!(circle_to_square((0.0, 0.5)), (0.0, 0.5));
        assert_eq!(dead_zone(0.2, 0.21), 0.0);
        assert_eq!(dead_zone(-1.0, 0.21), -1.0);
    }

    #[test]
    fn buttons_send_once() {
        let mut rig = Rig::new();
        let mut reading = PadReading { up: true, right_trigger: 9000, ..Default::default() };
        reading.buttons[..2].fill(true);
        let frame = PadFrame { camera_effect: true, ..frame(reading) };
        let (outcome, sent) = rig.run(&frame);
        assert!(outcome.escape);
        assert_eq!(sent, [UiAction::Up, UiAction::Confirm, UiAction::Cancel, UiAction::PageNext]);
        assert_eq!((rig.state.buttons[7], rig.state.pov[0]), (1.0, true));
        assert_eq!(rig.run(&frame), (PadOutcome::default(), vec![]));
    }

    #[test]
    fn in_the_editor_the_stick_repeats_and_a_clicks() {
        let mut rig = Rig::new();
        let mut reading = PadReading { left_y: 32767, ..Default::default() };
        reading.buttons[0] = true;
        let mut frame = PadFrame { editor: true, ..frame(reading) };
        assert_eq!(rig.run(&frame).1, [UiAction::PrimaryDown, UiAction::Down]);
        frame.now = UiTime(1332);
        assert_eq!(rig.run(&frame).1, []);
        frame.now = UiTime(1333);
        assert_eq!(rig.run(&frame).1, [UiAction::Down]);
        frame.now = UiTime(1418);
        assert_eq!(rig.run(&frame).1, [UiAction::Down]);
        frame.editor = false;
        assert_eq!(rig.run(&frame).1, [UiAction::PrimaryUp]);
    }

    #[test]
    fn right_stick_looks_unless_the_shoulder_is_held() {
        let mut rig = Rig::new();
        let mut reading = PadReading { right_x: 32767, ..Default::default() };
        assert!(rig.run(&frame(reading)).0.looked);
        assert_eq!((rig.cursor.x, rig.cursor.aim_x), (0.2, 0.2));
        assert_eq!((rig.state.last[3], rig.state.big_last_active[3]), (100, UiTime(1000)));
        reading.buttons[4] = true;
        assert!(!rig.run(&frame(reading)).0.looked);
    }
}
