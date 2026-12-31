//! What the player can do, and the keys for it before the player chooses others. Replaces the
//! table in `Input/InputSubsystem.cpp`; the texts for the menus stay in C++.

use std::ffi::CStr;

use crate::binding::{axis, button, mouse, pov, Binding};

/// Scan codes of SDL.
mod key {
    pub const A: u32 = 4;
    pub const B: u32 = 5;
    pub const C: u32 = 6;
    pub const D: u32 = 7;
    pub const E: u32 = 8;
    pub const F: u32 = 9;
    pub const G: u32 = 10;
    pub const H: u32 = 11;
    pub const I: u32 = 12;
    pub const L: u32 = 15;
    pub const M: u32 = 16;
    pub const N: u32 = 17;
    pub const P: u32 = 19;
    pub const Q: u32 = 20;
    pub const R: u32 = 21;
    pub const S: u32 = 22;
    pub const T: u32 = 23;
    pub const V: u32 = 25;
    pub const W: u32 = 26;
    pub const X: u32 = 27;
    pub const Y: u32 = 28;
    pub const Z: u32 = 29;
    pub const RETURN: u32 = 40;
    pub const TAB: u32 = 43;
    pub const SPACE: u32 = 44;
    pub const MINUS: u32 = 45;
    pub const EQUALS: u32 = 46;
    pub const LEFT_BRACKET: u32 = 47;
    pub const RIGHT_BRACKET: u32 = 48;
    pub const GRAVE: u32 = 53;
    pub const COMMA: u32 = 54;
    pub const PERIOD: u32 = 55;
    pub const SLASH: u32 = 56;
    pub const CAPSLOCK: u32 = 57;
    pub const HOME: u32 = 74;
    pub const PAGE_UP: u32 = 75;
    pub const DELETE: u32 = 76;
    pub const END: u32 = 77;
    pub const PAGE_DOWN: u32 = 78;
    pub const RIGHT: u32 = 79;
    pub const LEFT: u32 = 80;
    pub const DOWN: u32 = 81;
    pub const UP: u32 = 82;
    pub const KP_MULTIPLY: u32 = 85;
    pub const KP_MINUS: u32 = 86;
    pub const KP_PLUS: u32 = 87;
    pub const KP_ENTER: u32 = 88;
    pub const KP_1: u32 = 89;
    pub const KP_2: u32 = 90;
    pub const KP_3: u32 = 91;
    pub const KP_4: u32 = 92;
    pub const KP_5: u32 = 93;
    pub const KP_6: u32 = 94;
    pub const KP_7: u32 = 95;
    pub const KP_8: u32 = 96;
    pub const KP_9: u32 = 97;
    pub const KP_0: u32 = 98;
    pub const KP_PERIOD: u32 = 99;
    pub const LCTRL: u32 = 224;
    pub const LSHIFT: u32 = 225;
    pub const LALT: u32 = 226;
    pub const RCTRL: u32 = 228;
    pub const RSHIFT: u32 = 229;
}

/// `UserAction`, with its numbers. C++ has two more under `_ENABLE_CHEATS`, which is never set.
#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    MoveForward,
    MoveBack,
    TurnLeft,
    TurnRight,
    MoveUp,
    MoveDown,
    MoveFastForward,
    MoveSlowForward,
    MoveLeft,
    MoveRight,
    ToggleWeapons,
    Fire,
    ReloadMagazine,
    LockTargets,
    LockTarget,
    RevealTarget,
    PrevAction,
    NextAction,
    DoAction,
    Headlights,
    NightVision,
    Binocular,
    Handgun,
    Compass,
    Watch,
    Map,
    Help,
    TimeInc,
    TimeDec,
    Optics,
    PersonView,
    TacticalView,
    ZoomIn,
    ZoomOut,
    LookAround,
    LookAroundToggle,
    LookLeftDown,
    LookDown,
    LookRightDown,
    LookLeft,
    LookCenter,
    LookRight,
    LookLeftUp,
    LookUp,
    LookRightUp,
    PrevChannel,
    NextChannel,
    Chat,
    VoiceOverNet,
    VoiceOverNetPushToTalk,
    NetworkStats,
    NetworkPlayers,
    SelectAll,
    Turbo,
    Walk,
    AxisTurn,
    AxisDive,
    AxisRudder,
    AxisThrust,
    AimUp,
    AimDown,
    AimLeft,
    AimRight,
    MapZoomIn,
    MapZoomOut,
    CheatEntry,
}

pub const ACTIONS: usize = 66;

/// The names in files, and the codes that trigger the action.
const TABLE: [(&CStr, &[u32]); ACTIONS] = [
    (c"MoveForward", &[key::W, key::UP]),
    (c"MoveBack", &[key::S, key::DOWN]),
    (c"TurnLeft", &[key::A, key::LEFT]),
    (c"TurnRight", &[key::D, key::RIGHT]),
    (c"MoveUp", &[key::Q, key::PAGE_UP]),
    (c"MoveDown", &[key::Z, key::PAGE_DOWN]),
    (c"MoveFastForward", &[key::E]),
    (c"MoveSlowForward", &[key::Q]),
    (c"MoveLeft", &[key::X, key::DELETE]),
    (c"MoveRight", &[key::C, key::END]),
    (c"ToggleWeapons", &[key::SPACE, key::RCTRL, button(3)]),
    (c"Fire", &[key::LCTRL, button(7)]),
    (c"ReloadMagazine", &[key::R, key::HOME, button(2)]),
    (c"LockTargets", &[key::TAB, button(1)]),
    (c"LockTarget", &[mouse(1)]),
    (c"RevealTarget", &[mouse(1)]),
    (c"PrevAction", &[key::LEFT_BRACKET, button(4), pov(0)]),
    (c"NextAction", &[key::RIGHT_BRACKET, button(5), pov(4)]),
    (c"Action", &[key::RETURN, mouse(2), button(0)]),
    (c"Headlights", &[key::L]),
    (c"NightVision", &[key::N]),
    (c"Binocular", &[key::B]),
    (c"Handgun", &[key::Y]),
    (c"Compass", &[key::G, pov(6)]),
    (c"Watch", &[key::T, pov(2)]),
    (c"Map", &[key::M, button(8)]),
    (c"Help", &[key::H, button(9)]),
    (c"TimeInc", &[key::EQUALS]),
    (c"TimeDec", &[key::MINUS]),
    (c"Optics", &[key::V, key::KP_0]),
    (c"PersonView", &[key::KP_ENTER]),
    (c"TacticalView", &[key::KP_PERIOD]),
    (c"ZoomIn", &[key::KP_PLUS]),
    (c"ZoomOut", &[key::KP_MINUS]),
    (c"LookAround", &[key::LALT, button(6)]),
    (c"LookAroundToggle", &[key::KP_MULTIPLY]),
    (c"LookLeftDown", &[key::KP_1]),
    (c"LookDown", &[key::KP_2]),
    (c"LookRightDown", &[key::KP_3]),
    (c"LookLeft", &[key::KP_4]),
    (c"LookCenter", &[key::KP_5, button(11)]),
    (c"LookRight", &[key::KP_6]),
    (c"LookLeftUp", &[key::KP_7]),
    (c"LookUp", &[key::KP_8]),
    (c"LookRightUp", &[key::KP_9]),
    (c"PrevChannel", &[key::COMMA]),
    (c"NextChannel", &[key::PERIOD]),
    (c"Chat", &[key::SLASH]),
    (c"VoiceOverNet", &[]),
    (c"VoiceOverNetPushToTalk", &[key::CAPSLOCK]),
    (c"NetworkStats", &[key::I]),
    (c"NetworkPlayers", &[key::P]),
    (c"SelectAll", &[key::GRAVE]),
    (c"Turbo", &[key::LSHIFT, key::RSHIFT]),
    (c"Walk", &[key::F]),
    (c"AxisTurn", &[axis(0)]),
    (c"AxisDive", &[axis(1)]),
    (c"AxisRudder", &[axis(5)]),
    (c"AxisThrust", &[axis(2), axis(6)]),
    (c"AimUp", &[]),
    (c"AimDown", &[]),
    (c"AimLeft", &[]),
    (c"AimRight", &[]),
    (c"MapZoomIn", &[key::KP_PLUS]),
    (c"MapZoomOut", &[key::KP_MINUS]),
    (c"CheatEntry", &[key::KP_MINUS]),
];

impl Action {
    pub const ALL: [Self; ACTIONS] = [
        Self::MoveForward,
        Self::MoveBack,
        Self::TurnLeft,
        Self::TurnRight,
        Self::MoveUp,
        Self::MoveDown,
        Self::MoveFastForward,
        Self::MoveSlowForward,
        Self::MoveLeft,
        Self::MoveRight,
        Self::ToggleWeapons,
        Self::Fire,
        Self::ReloadMagazine,
        Self::LockTargets,
        Self::LockTarget,
        Self::RevealTarget,
        Self::PrevAction,
        Self::NextAction,
        Self::DoAction,
        Self::Headlights,
        Self::NightVision,
        Self::Binocular,
        Self::Handgun,
        Self::Compass,
        Self::Watch,
        Self::Map,
        Self::Help,
        Self::TimeInc,
        Self::TimeDec,
        Self::Optics,
        Self::PersonView,
        Self::TacticalView,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::LookAround,
        Self::LookAroundToggle,
        Self::LookLeftDown,
        Self::LookDown,
        Self::LookRightDown,
        Self::LookLeft,
        Self::LookCenter,
        Self::LookRight,
        Self::LookLeftUp,
        Self::LookUp,
        Self::LookRightUp,
        Self::PrevChannel,
        Self::NextChannel,
        Self::Chat,
        Self::VoiceOverNet,
        Self::VoiceOverNetPushToTalk,
        Self::NetworkStats,
        Self::NetworkPlayers,
        Self::SelectAll,
        Self::Turbo,
        Self::Walk,
        Self::AxisTurn,
        Self::AxisDive,
        Self::AxisRudder,
        Self::AxisThrust,
        Self::AimUp,
        Self::AimDown,
        Self::AimLeft,
        Self::AimRight,
        Self::MapZoomIn,
        Self::MapZoomOut,
        Self::CheatEntry,
    ];

    pub fn from_number(number: i32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?).copied()
    }

    pub fn name(self) -> &'static CStr {
        TABLE[self as usize].0
    }

    /// Whether it is an axis of a joystick.
    pub fn is_axis(self) -> bool {
        use Action::*;
        matches!(self, AxisTurn | AxisDive | AxisRudder | AxisThrust)
    }

    /// The default codes, with those of the gamepad.
    pub fn codes(self) -> &'static [u32] {
        TABLE[self as usize].1
    }

    /// What must be held for one of its default codes.
    pub fn default_modifier(self, code: u32) -> Option<u32> {
        ((self, code) == (Self::CheatEntry, key::KP_MINUS)).then_some(key::LSHIFT)
    }

    /// The default bindings for keyboard and mouse. Those of the gamepad depend on what the player
    /// controls and come from `ContextControlsConfig`.
    pub fn defaults(self) -> impl Iterator<Item = Binding> {
        self.codes().iter().filter(|&&code| !crate::binding::is_gamepad(code)).map(move |&code| {
            let modifier = self.default_modifier(code).unwrap_or(0);
            Binding { modifier, ..Binding::new(code) }
        })
    }

    /// Whether opposite inputs do not count against it, such as the other half of an axis.
    pub(crate) fn is_one_way(self) -> bool {
        use Action::*;
        matches!(
            self,
            MoveForward
                | MoveBack
                | TurnLeft
                | TurnRight
                | MoveUp
                | MoveDown
                | MoveFastForward
                | MoveSlowForward
                | MoveLeft
                | MoveRight
                | LookLeftDown
                | LookDown
                | LookRightDown
                | LookLeft
                | LookRight
                | LookLeftUp
                | LookUp
                | LookRightUp
                | AimUp
                | AimDown
                | AimLeft
                | AimRight
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_table_agree() {
        for (i, action) in Action::ALL.into_iter().enumerate() {
            assert_eq!(action as usize, i);
        }
        assert_eq!(Action::from_number(66), None);
        assert_eq!(Action::from_number(-1), None);
        assert_eq!(Action::CheatEntry.name(), c"CheatEntry");
        assert_eq!(Action::AxisThrust.codes(), [0x30002, 0x30006]);
    }

    #[test]
    fn defaults_leave_the_gamepad_out() {
        let codes = |action: Action| -> Vec<_> { action.defaults().map(|b| b.code).collect() };
        assert_eq!(codes(Action::DoAction), [key::RETURN, 0x10002]);
        assert_eq!(codes(Action::AxisTurn), []);
        let cheat: Vec<_> = Action::CheatEntry.defaults().collect();
        assert_eq!(cheat, [Binding { modifier: key::LSHIFT, ..Binding::new(key::KP_MINUS) }]);
        assert_eq!(Action::ZoomOut.default_modifier(key::KP_MINUS), None);
    }
}
