//! Codes of inputs, and what an action is bound to. Replaces the searches of
//! `Input/InputProfile.cpp` and `Input/InputSubsystem.cpp`; C++ keeps the lists.

use crate::{Action, ACTIONS};

/// The device of a code, in its bits 16 to 23.
mod device {
    pub const MASK: u32 = 0x00ff_0000;
    pub const KEYBOARD: u32 = 0;
    pub const MOUSE: u32 = 0x0001_0000;
    pub const BUTTON: u32 = 0x0002_0000;
    pub const AXIS: u32 = 0x0003_0000;
    pub const POV: u32 = 0x0004_0000;
}

/// -1 in C++.
pub const NO_MODIFIER: u32 = u32::MAX;

const DOUBLE_TAP: u32 = 0x8000;
const VALUE: u32 = 0x7fff;

pub const fn mouse(button: u32) -> u32 {
    device::MOUSE | button
}

pub const fn button(button: u32) -> u32 {
    device::BUTTON | button
}

pub const fn axis(axis: u32) -> u32 {
    device::AXIS | axis
}

pub const fn pov(direction: u32) -> u32 {
    device::POV | direction
}

pub(crate) fn is_gamepad(code: u32) -> bool {
    matches!(code & device::MASK, device::BUTTON | device::AXIS | device::POV)
}

/// What a code asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Key(usize),
    Mouse(usize),
    Button(usize),
    Axis(usize),
    Pov(usize),
}

/// The source of a code, and whether it takes a double tap. `None` for no known device.
pub fn source(code: u32) -> Option<(Source, bool)> {
    let value = (code & VALUE) as usize;
    let source = match code & device::MASK {
        device::KEYBOARD => Source::Key(value),
        device::MOUSE => Source::Mouse(value),
        device::BUTTON => Source::Button(value),
        device::AXIS => Source::Axis(value),
        device::POV => Source::Pov(value),
        _ => return None,
    };
    Some((source, code & DOUBLE_TAP != 0))
}

/// `InputBinding`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Binding {
    /// 0 for none: the slot is empty.
    pub code: u32,
    /// What must be held at the same time, or 0.
    pub modifier: u32,
    /// `ActivationMode`, which nothing looks at.
    pub mode: i32,
    pub scale: f32,
}

impl Binding {
    /// `ActivationMode::OnHold`.
    const ON_HOLD: i32 = 1;

    pub fn new(code: u32) -> Self {
        Self { code, modifier: 0, mode: Self::ON_HOLD, scale: 1.0 }
    }
}

/// `InputProfile`: the bindings of each action.
#[derive(Clone, Copy)]
pub struct Profile<'a>(pub [&'a [Binding]; ACTIONS]);

impl<'a> Profile<'a> {
    pub fn of(&self, action: Action) -> &'a [Binding] {
        self.0[action as usize]
    }

    /// `FindBindingConflict`: the first action with this code and modifier (or [`NO_MODIFIER`]).
    /// Leaves out the slot that is being changed, or the whole action if it has no number.
    pub fn conflict(
        &self,
        code: u32,
        modifier: u32,
        except: Option<(Action, Option<usize>)>,
    ) -> Option<Action> {
        Action::ALL.into_iter().find(|&action| {
            self.of(action).iter().enumerate().any(|(slot, binding)| {
                binding.code == code
                    && if binding.modifier == 0 { NO_MODIFIER } else { binding.modifier }
                        == modifier
                    && !except.is_some_and(|(but, only)| {
                        but == action && only.map_or(true, |only| only == slot)
                    })
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources() {
        assert_eq!(source(26), Some((Source::Key(26), false)));
        assert_eq!(source(0x0001_8001), Some((Source::Mouse(1), true)));
        assert_eq!(source(pov(4)), Some((Source::Pov(4), false)));
        assert_eq!(source(0x0005_0000), None);
        assert!(is_gamepad(axis(2)) && !is_gamepad(mouse(1)));
    }

    #[test]
    fn conflicts_need_the_same_modifier() {
        let plain = [Binding::new(26), Binding::new(82)];
        let shifted = [Binding { modifier: 225, ..Binding::new(26) }];
        let mut profile = Profile([&[]; ACTIONS]);
        profile.0[Action::Fire as usize] = &plain;
        profile.0[Action::Map as usize] = &shifted;
        assert_eq!(profile.conflict(26, NO_MODIFIER, None), Some(Action::Fire));
        assert_eq!(profile.conflict(26, 225, None), Some(Action::Map));
        assert_eq!(profile.conflict(26, 224, None), None);
        assert_eq!(
            profile.conflict(82, NO_MODIFIER, Some((Action::Fire, Some(0)))),
            Some(Action::Fire)
        );
        assert_eq!(profile.conflict(82, NO_MODIFIER, Some((Action::Fire, Some(1)))), None);
        assert_eq!(profile.conflict(82, NO_MODIFIER, Some((Action::Fire, None))), None);
    }
}
