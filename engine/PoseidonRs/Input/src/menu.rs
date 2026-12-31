//! Menus by controller: what a controller asks of a menu, how a held direction repeats, and what
//! is sent if no menu takes the action. Replaces `Input/ControllerUiLayout.cpp`.

use crate::UiTime;

/// Key codes of SDL.
mod key {
    pub const RETURN: u32 = 0x0d;
    pub const ESCAPE: u32 = 0x1b;
    pub const DELETE: u32 = 0x7f;
    pub const PAGE_UP: u32 = 0x4000_004b;
    pub const PAGE_DOWN: u32 = 0x4000_004e;
    pub const RIGHT: u32 = 0x4000_004f;
    pub const LEFT: u32 = 0x4000_0050;
    pub const DOWN: u32 = 0x4000_0051;
    pub const UP: u32 = 0x4000_0052;
}

const FIRST_REPEAT: f32 = 0.333;
const REPEAT: f32 = 0.085;

/// `ControllerUiAction`, with its numbers.
#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UiAction {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
    PrimaryDown,
    PrimaryUp,
    PrimaryClick,
    PagePrevious,
    PageNext,
    PreviousTab,
    NextTab,
    Preview,
    Delete,
    Pause,
}

impl UiAction {
    pub const ALL: [Self; 16] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Confirm,
        Self::Cancel,
        Self::PrimaryDown,
        Self::PrimaryUp,
        Self::PrimaryClick,
        Self::PagePrevious,
        Self::PageNext,
        Self::PreviousTab,
        Self::NextTab,
        Self::Preview,
        Self::Delete,
        Self::Pause,
    ];

    pub fn from_number(number: i32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?).copied()
    }
}

/// `ControllerUiDispatch`: what an action is sent as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dispatch {
    None,
    /// Press and release a key.
    KeyTap(u32),
    PrimaryDown,
    PrimaryUp,
    PrimaryClick,
    PreviousTab,
    NextTab,
    Preview,
    Pause,
}

impl Dispatch {
    /// Its number in `ControllerUiDispatchKind`, and the key or 0.
    pub fn number(self) -> (i32, u32) {
        match self {
            Self::None => (0, 0),
            Self::KeyTap(key) => (1, key),
            Self::PrimaryDown => (2, 0),
            Self::PrimaryUp => (3, 0),
            Self::PrimaryClick => (4, 0),
            Self::PreviousTab => (5, 0),
            Self::NextTab => (6, 0),
            Self::Preview => (7, 0),
            Self::Pause => (8, 0),
        }
    }
}

/// `ControllerMenuUiLayout`.
pub fn in_menu(action: UiAction) -> Dispatch {
    Dispatch::KeyTap(match action {
        UiAction::Up => key::UP,
        UiAction::Down => key::DOWN,
        UiAction::Left => key::LEFT,
        UiAction::Right => key::RIGHT,
        UiAction::Confirm => key::RETURN,
        UiAction::Cancel => key::ESCAPE,
        UiAction::PagePrevious => key::PAGE_UP,
        UiAction::PageNext => key::PAGE_DOWN,
        _ => return Dispatch::None,
    })
}

/// `ControllerEditorUiLayout`.
pub fn in_editor(action: UiAction) -> Dispatch {
    match action {
        UiAction::Confirm | UiAction::PrimaryClick => Dispatch::PrimaryClick,
        UiAction::PrimaryDown => Dispatch::PrimaryDown,
        UiAction::PrimaryUp => Dispatch::PrimaryUp,
        UiAction::PreviousTab => Dispatch::PreviousTab,
        UiAction::NextTab => Dispatch::NextTab,
        UiAction::Preview => Dispatch::Preview,
        UiAction::Delete => Dispatch::KeyTap(key::DELETE),
        _ => in_menu(action),
    }
}

/// `ControllerInGameUiLayout`.
pub fn in_game(action: UiAction) -> Dispatch {
    match action {
        UiAction::Pause => Dispatch::Pause,
        _ => Dispatch::None,
    }
}

/// `ControllerUiRepeater::RepeatState`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Repeat {
    pub held: bool,
    pub repeating: bool,
    pub next: UiTime,
}

impl Default for Repeat {
    fn default() -> Self {
        Self { held: false, repeating: false, next: UiTime::MIN }
    }
}

/// `ControllerUiRepeater`: up, down, left and right.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Repeater([Repeat; 4]);

impl Repeater {
    fn state(&mut self, action: UiAction) -> Option<&mut Repeat> {
        self.0.get_mut(action as usize) // the directions come first
    }

    /// Whether to send `action` now.
    pub fn emit(&mut self, action: UiAction, pressed: bool, now: UiTime) -> bool {
        let Some(state) = self.state(action) else { return false };
        if !pressed {
            *state = Repeat::default();
            return false;
        }
        if !state.held {
            *state = Repeat { held: true, repeating: false, next: now.after(FIRST_REPEAT) };
            return true;
        }
        if now < state.next {
            return false;
        }
        state.repeating = true;
        state.next = now.after(REPEAT);
        true
    }

    pub fn reset_one(&mut self, action: UiAction) {
        if let Some(state) = self.state(action) {
            *state = Repeat::default();
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_direction_repeats() {
        let mut repeater = Repeater::default();
        let mut emit = |ms| repeater.emit(UiAction::Down, true, UiTime(ms));
        assert_eq!([0, 332, 333, 417, 418].map(&mut emit), [true, false, true, false, true]);
        assert!(!repeater.emit(UiAction::Down, false, UiTime(500)));
        assert!(repeater.emit(UiAction::Down, true, UiTime(501)));
        assert!(!repeater.emit(UiAction::Confirm, true, UiTime(501)));
        repeater.reset_one(UiAction::Down);
        assert_eq!(repeater, Repeater::default());
    }

    #[test]
    fn layouts() {
        assert_eq!(in_menu(UiAction::Confirm), Dispatch::KeyTap(key::RETURN));
        assert_eq!(in_editor(UiAction::Confirm), Dispatch::PrimaryClick);
        assert_eq!(in_editor(UiAction::Left), Dispatch::KeyTap(key::LEFT));
        for action in [UiAction::Preview, UiAction::PrimaryClick, UiAction::Pause] {
            assert_eq!(in_menu(action), Dispatch::None);
        }
        assert_eq!(in_editor(UiAction::Pause), Dispatch::None);
        assert_eq!(in_game(UiAction::Pause), Dispatch::Pause);
        assert_eq!(in_game(UiAction::Up), Dispatch::None);
    }

    #[test]
    fn numbers_of_actions() {
        for (i, action) in UiAction::ALL.into_iter().enumerate() {
            assert_eq!(action as usize, i);
        }
        assert_eq!(UiAction::from_number(16), None);
        assert_eq!(UiAction::from_number(-1), None);
    }
}
