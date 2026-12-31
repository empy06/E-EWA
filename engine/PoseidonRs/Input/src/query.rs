//! Which actions the held inputs amount to. Replaces the queries of `Input/InputSubsystem.cpp`.
//!
//! Left out, as nothing calls it: `QueryAction` there and what it needs, which asked the lists in
//! `GInput` instead of those of the profile.

use crate::binding::{source, Binding, Profile, Source};
use crate::gamepad::{PAD_AXES, PAD_BUTTONS, PAD_POV};
use crate::keyboard::KEYS;
use crate::mouse::{Cursor, MOUSE_BUTTONS};
use crate::{Action, UiTime};

/// An axis that is a modifier must be pushed this far.
const HELD_AXIS: f32 = 0.8;
/// Below this, an axis bound as such leaves the matter to the keys.
const AXIS_IN_USE: f32 = 0.001;

/// The state that the bindings look at, from [`Keyboard`](crate::Keyboard),
/// [`Mouse`](crate::Mouse) and [`Gamepad`](crate::Gamepad).
pub struct Devices<'a> {
    pub keys: &'a [f32; KEYS],
    pub key_edges: &'a mut [bool; KEYS],
    pub key_double_edges: &'a mut [bool; KEYS],
    pub key_double_held: &'a [bool; KEYS],
    pub mouse: &'a [f32; MOUSE_BUTTONS],
    pub mouse_edges: &'a [bool; MOUSE_BUTTONS],
    pub mouse_double_edges: &'a [bool; MOUSE_BUTTONS],
    pub mouse_double_held: &'a [bool; MOUSE_BUTTONS],
    pub buttons: &'a [f32; PAD_BUTTONS],
    pub button_edges: &'a [bool; PAD_BUTTONS],
    pub axes: &'a [f32; PAD_AXES],
    pub pov: &'a [bool; PAD_POV],
    pub pov_edges: &'a [bool; PAD_POV],
    /// Above 0, something else than the game has the focus.
    pub focus_lost: i32,
    /// A cheat is being typed, and keys do nothing.
    pub typing_cheat: bool,
}

/// DIVERGENCE: C++ reads behind the array for a gamepad button from 12 on, which only a damaged
/// configuration can ask for. Here it is never held.
fn get<T: Copy + Default>(state: &[T], i: usize) -> T {
    state.get(i).copied().unwrap_or_default()
}

impl Devices<'_> {
    fn unfocused(&self, check_focus: bool) -> bool {
        check_focus && self.focus_lost > 0
    }

    fn held_key(&self, key: usize, double: bool) -> f32 {
        if self.typing_cheat || double && !get(self.key_double_held, key) {
            0.0
        } else {
            get(self.keys, key)
        }
    }

    /// How long or how firmly something is held, or how far an axis is pushed. Axes and the
    /// directions of a gamepad do not care about the focus.
    fn held(&self, source: Source, double: bool, check_focus: bool) -> f32 {
        match source {
            Source::Axis(i) => get(self.axes, i),
            Source::Pov(i) => f32::from(u8::from(get(self.pov, i))),
            _ if self.unfocused(check_focus) => 0.0,
            Source::Key(i) => self.held_key(i, double),
            Source::Mouse(i) if double && !get(self.mouse_double_held, i) => 0.0,
            Source::Mouse(i) => get(self.mouse, i),
            Source::Button(i) => get(self.buttons, i),
        }
    }

    fn pressed(&self, code: u32, check_focus: bool) -> bool {
        let Some((source, double)) = source(code).filter(|_| code != 0) else { return false };
        if self.unfocused(check_focus) {
            return false;
        }
        match source {
            Source::Key(_) if self.typing_cheat => false,
            Source::Key(i) if double => get(self.key_double_edges, i),
            Source::Key(i) => get(self.key_edges, i),
            Source::Mouse(i) if double => get(self.mouse_double_edges, i),
            Source::Mouse(i) => get(self.mouse_edges, i),
            Source::Button(i) => get(self.button_edges, i),
            Source::Axis(_) => false,
            Source::Pov(i) => get(self.pov_edges, i),
        }
    }

    /// The modifier of a binding does not have to be double-tapped, even if its code says so.
    fn modifier_held(&self, modifier: u32, check_focus: bool) -> bool {
        match source(modifier) {
            _ if modifier == 0 => true,
            Some((Source::Axis(i), _)) => get(self.axes, i).abs() > HELD_AXIS,
            Some((source, _)) => self.held(source, false, check_focus) > 0.0,
            None => false,
        }
    }

    /// `GetKey`: how long a key was held, or the second tap of it. The device in the code does
    /// not matter.
    pub fn key(&self, code: u32, check_focus: bool) -> f32 {
        let (key, double) = key_of(code);
        if self.unfocused(check_focus) {
            return 0.0;
        }
        self.held_key(key, double)
    }

    /// `GetKeyToDo`: whether a key went down. `reset` makes this the last time in this frame.
    pub fn key_edge(&mut self, code: u32, reset: bool, check_focus: bool) -> bool {
        let (key, double) = key_of(code);
        if self.unfocused(check_focus) || self.typing_cheat {
            return false;
        }
        let edges = if double { &mut self.key_double_edges } else { &mut self.key_edges };
        let Some(edge) = edges.get_mut(key) else { return false };
        let pressed = *edge;
        *edge &= !reset;
        pressed
    }

    /// `GetAction`: what the bindings of an action add up to.
    pub fn action(&self, bindings: &[Binding], action: Action, check_focus: bool) -> f32 {
        let mut sum = 0.0;
        for binding in bindings {
            if !self.modifier_held(binding.modifier, check_focus) {
                continue;
            }
            let held = match source(binding.code) {
                Some((source, double)) if binding.code != 0 => {
                    self.held(source, double, check_focus)
                }
                _ => 0.0,
            };
            let value = held * binding.scale;
            sum += if action.is_one_way() { value.max(0.0) } else { value };
        }
        sum
    }

    /// `GetActionToDo`: whether one of its inputs went down. With `reset`, `done` then keeps the
    /// action from being asked again in this frame.
    pub fn action_edge(
        &self,
        bindings: &[Binding],
        done: Done<'_>,
        reset: bool,
        check_focus: bool,
    ) -> bool {
        if *done.context && *done.any {
            return false;
        }
        if reset {
            (*done.context, *done.any) = (true, true);
        }
        bindings.iter().any(|binding| {
            self.modifier_held(binding.modifier, check_focus)
                && self.pressed(binding.code, check_focus)
        })
    }

    /// `GetMoveForward` of a context: forward, unless Turbo makes it fast.
    pub fn forward(&self, profile: &Profile<'_>) -> f32 {
        let action = |action| self.action(profile.of(action), action, true);
        if action(Action::Turbo) > 0.0 {
            0.0
        } else {
            action(Action::MoveForward)
        }
    }

    /// `GetMoveFastForward` of a context.
    pub fn fast_forward(&self, profile: &Profile<'_>) -> f32 {
        let action = |action| self.action(profile.of(action), action, true);
        let fast = action(Action::MoveFastForward);
        if action(Action::Turbo) > 0.0 {
            fast + action(Action::MoveForward)
        } else {
            fast
        }
    }

    /// `GetStickForward`.
    pub fn stick_forward(&self, profile: &Profile<'_>) -> f32 {
        self.stick(profile, Action::AxisDive, Action::MoveForward, Action::MoveBack)
    }

    /// `GetStickLeft`.
    pub fn stick_left(&self, profile: &Profile<'_>) -> f32 {
        self.stick(profile, Action::AxisTurn, Action::TurnLeft, Action::TurnRight)
    }

    fn stick(&self, profile: &Profile<'_>, axis: Action, plus: Action, minus: Action) -> f32 {
        let action = |action| self.action(profile.of(action), action, true);
        let position = -action(axis);
        if position.abs() > AXIS_IN_USE {
            position
        } else {
            action(plus) - action(minus)
        }
    }
}

fn key_of(code: u32) -> (usize, bool) {
    ((code & 0x7fff) as usize, code & 0x8000 != 0)
}

/// Whether an action was handled in this frame: in this context, and in any.
pub struct Done<'a> {
    pub context: &'a mut bool,
    pub any: &'a mut bool,
}

/// What `InputSubsystem` computes once per frame.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Movement {
    pub forward: f32,
    pub fast_forward: f32,
    pub slow_forward: f32,
    pub back: f32,
    pub left: f32,
    pub right: f32,
    pub up: f32,
    pub down: f32,
    pub turn_left: f32,
    pub turn_right: f32,
    pub fire: bool,
    pub fire_edge: bool,
    pub look_around: bool,
    pub look_around_toggled: bool,
    pub look_around_changed: bool,
}

impl Movement {
    /// The start of a frame, in which nothing is [`Done`] yet; `toggle` is that of
    /// [`Action::LookAroundToggle`].
    pub fn update(
        &mut self,
        devices: &Devices<'_>,
        profile: &Profile<'_>,
        toggle: Done<'_>,
        cursor: &mut Cursor,
    ) {
        let action = |action| devices.action(profile.of(action), action, true);
        // Not the last to ask, so what is done stays as it is.
        let fire = Done { context: &mut false, any: &mut false };
        let fire_edge = devices.action_edge(profile.of(Action::Fire), fire, false, true);
        let toggled = profile.of(Action::LookAroundToggle);
        let toggled = self.look_around_toggled ^ devices.action_edge(toggled, toggle, true, true);
        let look_around = action(Action::LookAround) != 0.0 || toggled;
        if self.look_around && !look_around {
            cursor.forget_aim();
        }

        // Unlike `forward`, this lets a negative Turbo count.
        let turbo = action(Action::Turbo) != 0.0;
        let forward = action(Action::MoveForward);
        let fast_forward = action(Action::MoveFastForward);
        *self = Self {
            forward: if turbo { 0.0 } else { forward },
            fast_forward: if turbo { fast_forward + forward } else { fast_forward },
            slow_forward: action(Action::MoveSlowForward),
            back: action(Action::MoveBack),
            left: action(Action::MoveLeft),
            right: action(Action::MoveRight),
            up: action(Action::MoveUp),
            down: action(Action::MoveDown),
            turn_left: action(Action::TurnLeft),
            turn_right: action(Action::TurnRight),
            fire: action(Action::Fire) > 0.0,
            fire_edge,
            look_around,
            look_around_toggled: toggled,
            look_around_changed: self.look_around != look_around,
        };
    }
}

/// `IsActionBoundToRecentAxis`: whether an axis among the bindings moved in the last 0.1 s.
pub fn on_recent_axis(bindings: &[Binding], last_active: &[UiTime; PAD_AXES], now: UiTime) -> bool {
    bindings.iter().any(|binding| {
        // The whole code counts here, with the bits that the other queries ignore.
        let axis = binding.code.wrapping_sub(crate::binding::axis(0)) as usize;
        last_active.get(axis).is_some_and(|&active| active >= now.before(0.1))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::{axis, button, mouse, pov};
    use crate::gamepad::GamepadState;
    use crate::keyboard::KeyboardState;
    use crate::mouse::MouseState;
    use crate::ACTIONS;

    #[derive(Default)]
    struct Rig {
        keyboard: KeyboardState,
        mouse: MouseState,
        pad: GamepadState,
        focus_lost: i32,
        typing_cheat: bool,
    }

    impl Rig {
        fn devices(&mut self) -> Devices<'_> {
            Devices {
                keys: &self.keyboard.held,
                key_edges: &mut self.keyboard.edges,
                key_double_edges: &mut self.keyboard.double_edges,
                key_double_held: &self.keyboard.double_held,
                mouse: &self.mouse.held,
                mouse_edges: &self.mouse.edges,
                mouse_double_edges: &self.mouse.double_edges,
                mouse_double_held: &self.mouse.double_held,
                buttons: &self.pad.buttons,
                button_edges: &self.pad.button_edges,
                axes: &self.pad.axes,
                pov: &self.pad.pov,
                pov_edges: &self.pad.pov_edges,
                focus_lost: self.focus_lost,
                typing_cheat: self.typing_cheat,
            }
        }
    }

    const W: u32 = 26;
    const SHIFT: u32 = 225;

    #[test]
    fn inputs_add_up() {
        let mut rig = Rig::default();
        rig.keyboard.held[W as usize] = 0.5;
        rig.pad.axes[1] = -0.75;
        let pull = Binding { scale: -1.0, ..Binding::new(axis(1)) };
        let bindings = [Binding::new(W), pull, Binding::new(button(99)), Binding::new(0)];
        let devices = rig.devices();
        assert_eq!(devices.action(&bindings, Action::MoveForward, true), 1.25);
        let push = [Binding::new(axis(1))];
        assert_eq!(devices.action(&push, Action::MoveForward, true), 0.0);
        assert_eq!(devices.action(&push, Action::AxisDive, true), -0.75);
        rig.focus_lost = 1;
        assert_eq!(rig.devices().action(&bindings, Action::MoveForward, true), 0.75);
        assert_eq!(rig.devices().action(&bindings, Action::MoveForward, false), 1.25);
        rig.typing_cheat = true;
        assert_eq!(rig.devices().action(&bindings, Action::MoveForward, false), 0.75);
    }

    #[test]
    fn modifiers_and_double_taps() {
        let mut rig = Rig::default();
        rig.keyboard.edges[W as usize] = true;
        rig.keyboard.held[W as usize] = 1.0;
        let shifted = [Binding { modifier: SHIFT, ..Binding::new(W) }];
        let doubled = [Binding::new(W | 0x8000)];
        let edge = |rig: &mut Rig, bindings: &[Binding]| {
            let done = Done { context: &mut false, any: &mut false };
            rig.devices().action_edge(bindings, done, true, true)
        };
        assert!(!edge(&mut rig, &shifted) && !edge(&mut rig, &doubled));
        rig.keyboard.held[SHIFT as usize] = 0.1;
        rig.keyboard.double_edges[W as usize] = true;
        assert!(edge(&mut rig, &shifted) && edge(&mut rig, &doubled));
        assert_eq!(rig.devices().key(W | 0x8000, true), 0.0);
        rig.keyboard.double_held[W as usize] = true;
        assert_eq!(rig.devices().key(W | 0x8000, true), 1.0);
    }

    #[test]
    fn asked_once_per_frame() {
        let mut rig = Rig::default();
        rig.mouse.edges[0] = true;
        let bindings = [Binding::new(mouse(0))];
        let (mut context, mut any) = (false, true); // another context asked before
        let mut ask = |reset| {
            let done = Done { context: &mut context, any: &mut any };
            rig.devices().action_edge(&bindings, done, reset, true)
        };
        assert!(ask(false) && ask(true) && !ask(true));

        rig.keyboard.edges[W as usize] = true;
        assert!(rig.devices().key_edge(W, true, true) && !rig.devices().key_edge(W, true, true));
    }

    #[test]
    fn movement() {
        let mut rig = Rig::default();
        rig.keyboard.held[W as usize] = 1.0;
        rig.keyboard.held[SHIFT as usize] = 1.0;
        rig.pad.pov_edges[0] = true;
        let (forward, turbo, toggle) =
            ([Binding::new(W)], [Binding::new(SHIFT)], [Binding::new(pov(0))]);
        let mut profile = Profile([&[]; ACTIONS]);
        profile.0[Action::MoveForward as usize] = &forward;
        profile.0[Action::Turbo as usize] = &turbo;
        profile.0[Action::LookAroundToggle as usize] = &toggle;
        let mut movement = Movement::default();
        let mut cursor = Cursor { x: 1.0, aim_x: 1.0, ..Default::default() };
        let mut update = |rig: &mut Rig| {
            let done = Done { context: &mut false, any: &mut false };
            movement.update(&rig.devices(), &profile, done, &mut cursor);
            (movement, cursor.aim_x)
        };
        let (now, aim) = update(&mut rig);
        assert_eq!((now.forward, now.fast_forward, aim), (0.0, 1.0, 1.0));
        assert!(now.look_around && now.look_around_toggled && now.look_around_changed);
        let (now, aim) = update(&mut rig);
        assert!(!now.look_around && now.look_around_changed);
        assert_eq!(aim, 0.0);
        assert_eq!(rig.devices().forward(&profile), 0.0);
        assert_eq!(rig.devices().stick_forward(&profile), 1.0);
    }

    #[test]
    fn recent_axes() {
        let mut active = [UiTime::MIN; PAD_AXES];
        active[3] = UiTime(1000);
        let bindings = [Binding::new(W), Binding::new(axis(3))];
        assert!(on_recent_axis(&bindings, &active, UiTime(1100)));
        assert!(!on_recent_axis(&bindings, &active, UiTime(1101)));
        assert!(!on_recent_axis(&[Binding::new(axis(3) | 0x8000)], &active, UiTime(1000)));
    }
}
