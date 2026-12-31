//! The groups of actions on the pages for controls. Replaces `Input/ControlsCategory.cpp` and
//! `ContextsForCategory` of `Input/InputSubsystem.cpp`.

use std::ffi::CStr;

use crate::Action;

/// `ControlsCategory`, with its numbers.
#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    OnFoot,
    Vehicles,
    Pilot,
    Gunner,
    Common,
}

/// `InputContext`, with its numbers: what the player is doing. Each has its own bindings.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Context {
    Menu,
    Infantry,
    CarDriver,
    TankDriver,
    TankGunner,
    HeliPilot,
    PlanePilot,
    ShipDriver,
    Gunner,
    Spectator,
    Map,
    Chat,
    Editor,
}

// In the order in which the pages list them. An action can be in several.

const ON_FOOT: &[Action] = &[
    Action::MoveForward,
    Action::MoveBack,
    Action::TurnLeft,
    Action::TurnRight,
    Action::MoveLeft,
    Action::MoveRight,
    Action::MoveUp,
    Action::MoveDown,
    Action::MoveFastForward,
    Action::MoveSlowForward,
    Action::Turbo,
    Action::Walk,
    Action::Fire,
    Action::ReloadMagazine,
    Action::ToggleWeapons,
    Action::Handgun,
    Action::LockTarget,
    Action::LockTargets,
    Action::RevealTarget,
    Action::Optics,
    Action::ZoomIn,
    Action::ZoomOut,
    Action::DoAction,
    Action::AimUp,
    Action::AimDown,
    Action::AimLeft,
    Action::AimRight,
    Action::LookAround,
    Action::LookAroundToggle,
    Action::LookCenter,
    Action::LookLeft,
    Action::LookRight,
    Action::LookUp,
    Action::LookDown,
    Action::LookLeftUp,
    Action::LookRightUp,
    Action::LookLeftDown,
    Action::LookRightDown,
    Action::Binocular,
    Action::NightVision,
];

const VEHICLES: &[Action] = &[
    Action::MoveForward,
    Action::MoveBack,
    Action::MoveFastForward,
    Action::MoveSlowForward,
    Action::Turbo,
    Action::TurnLeft,
    Action::TurnRight,
    Action::Fire,
    Action::LockTarget,
    Action::LockTargets,
    Action::DoAction,
    Action::ZoomIn,
    Action::ZoomOut,
    Action::LookAround,
    Action::LookAroundToggle,
    Action::LookCenter,
    Action::LookLeft,
    Action::LookRight,
    Action::LookUp,
    Action::LookDown,
    Action::LookLeftUp,
    Action::LookRightUp,
    Action::LookLeftDown,
    Action::LookRightDown,
    Action::Headlights,
    Action::NightVision,
];

const PILOT: &[Action] = &[
    Action::MoveForward,
    Action::MoveBack,
    Action::TurnLeft,
    Action::TurnRight,
    Action::MoveLeft,
    Action::MoveRight,
    Action::MoveUp,
    Action::MoveDown,
    Action::Fire,
    Action::LockTarget,
    Action::LockTargets,
    Action::ZoomIn,
    Action::ZoomOut,
    Action::LookAround,
    Action::LookAroundToggle,
    Action::LookCenter,
    Action::LookLeft,
    Action::LookRight,
    Action::LookUp,
    Action::LookDown,
    Action::LookLeftUp,
    Action::LookRightUp,
    Action::LookLeftDown,
    Action::LookRightDown,
    Action::Headlights,
];

const GUNNER: &[Action] = &[
    Action::Fire,
    Action::ReloadMagazine,
    Action::ToggleWeapons,
    Action::LockTarget,
    Action::LockTargets,
    Action::DoAction,
    Action::Optics,
    Action::ZoomIn,
    Action::ZoomOut,
    Action::AimUp,
    Action::AimDown,
    Action::AimLeft,
    Action::AimRight,
    Action::LookAround,
    Action::LookAroundToggle,
    Action::LookCenter,
    Action::LookLeft,
    Action::LookRight,
    Action::LookUp,
    Action::LookDown,
    Action::LookLeftUp,
    Action::LookRightUp,
    Action::LookLeftDown,
    Action::LookRightDown,
];

const COMMON: &[Action] = &[
    Action::PrevAction,
    Action::NextAction,
    Action::PersonView,
    Action::TacticalView,
    Action::Map,
    Action::Compass,
    Action::Watch,
    Action::Help,
    Action::TimeInc,
    Action::TimeDec,
    Action::SelectAll,
    Action::Chat,
    Action::VoiceOverNet,
    Action::VoiceOverNetPushToTalk,
    Action::PrevChannel,
    Action::NextChannel,
    Action::NetworkStats,
    Action::NetworkPlayers,
    Action::MapZoomIn,
    Action::MapZoomOut,
    Action::CheatEntry,
];

impl Category {
    pub const ALL: [Self; 5] =
        [Self::OnFoot, Self::Vehicles, Self::Pilot, Self::Gunner, Self::Common];

    pub fn from_number(number: i32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?).copied()
    }

    pub fn name(self) -> &'static CStr {
        match self {
            Self::OnFoot => c"On foot",
            Self::Vehicles => c"Vehicles",
            Self::Pilot => c"Pilot",
            Self::Gunner => c"Gunner",
            Self::Common => c"Common",
        }
    }

    pub fn actions(self) -> &'static [Action] {
        match self {
            Self::OnFoot => ON_FOOT,
            Self::Vehicles => VEHICLES,
            Self::Pilot => PILOT,
            Self::Gunner => GUNNER,
            Self::Common => COMMON,
        }
    }

    /// Where a binding from its page applies.
    pub fn contexts(self) -> &'static [Context] {
        use Context::*;
        match self {
            Self::OnFoot => &[Infantry],
            Self::Vehicles => &[CarDriver, TankDriver, ShipDriver],
            Self::Pilot => &[HeliPilot, PlanePilot],
            Self::Gunner => &[TankGunner, Gunner],
            Self::Common => &[
                Menu, Infantry, CarDriver, TankDriver, TankGunner, HeliPilot, PlanePilot,
                ShipDriver, Gunner, Spectator, Map, Chat, Editor,
            ],
        }
    }
}

/// Whether the page for keyboard and mouse shows the action. On foot, the mouse aims.
pub fn shown_for_keyboard(action: Action, category: Option<Category>) -> bool {
    use Action::*;
    category != Some(Category::OnFoot) || !matches!(action, AimUp | AimDown | AimLeft | AimRight)
}

/// Whether the page for the gamepad shows the action. A stick has one row, that of its first
/// direction, and the others are hidden.
pub fn shown_for_gamepad(action: Action, category: Option<Category>) -> bool {
    use Action::*;
    match action {
        MoveBack | MoveLeft | MoveRight => category != Some(Category::OnFoot),
        AimUp | AimDown | AimLeft => !matches!(category, Some(Category::OnFoot | Category::Gunner)),
        LookLeft | LookRight | LookUp | LookDown | LookLeftUp | LookRightUp | LookLeftDown
        | LookRightDown => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        for (i, category) in Category::ALL.into_iter().enumerate() {
            assert_eq!(category as usize, i);
        }
        assert_eq!(Category::from_number(5), None);
        assert_eq!(Context::Editor as u8, 12);
    }

    #[test]
    fn no_axis_and_no_action_twice() {
        for category in Category::ALL {
            let actions = category.actions();
            for (i, action) in actions.iter().enumerate() {
                assert!(!action.is_axis() && !actions[..i].contains(action));
            }
        }
    }

    #[test]
    fn sticks_have_one_row() {
        let shown = |category: Category| {
            let shown = |&&action: &&Action| shown_for_gamepad(action, Some(category));
            category.actions().iter().filter(shown).count()
        };
        assert_eq!(shown(Category::OnFoot), ON_FOOT.len() - 3 - 3 - 8);
        assert_eq!(shown(Category::Gunner), GUNNER.len() - 3 - 8);
        assert_eq!(shown(Category::Pilot), PILOT.len() - 8);
        assert!(!shown_for_keyboard(Action::AimRight, Some(Category::OnFoot)));
        assert!(shown_for_keyboard(Action::AimRight, Some(Category::Gunner)));
    }
}
