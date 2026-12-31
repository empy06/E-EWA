//! What a menu, the editor or the game does with a controller. Replaces
//! `Input/ControllerUiScene.cpp`.

use std::ffi::CStr;

use crate::menu::UiAction;

/// `ControllerUiCapability`: bits.
pub mod can {
    pub const NAVIGATE: u32 = 1 << 0;
    pub const CONFIRM: u32 = 1 << 1;
    pub const CANCEL: u32 = 1 << 2;
    pub const PAGE: u32 = 1 << 3;
    pub const POINT: u32 = 1 << 4;
    /// Take any button, to bind it.
    pub const CAPTURE: u32 = 1 << 5;
    pub const PAUSE: u32 = 1 << 6;
    pub const EDITOR_MODE: u32 = 1 << 7;
    pub const PREVIEW: u32 = 1 << 8;
    pub const DELETE: u32 = 1 << 9;

    pub(super) const MENU: u32 = NAVIGATE | CONFIRM | CANCEL;
}

/// `ControllerSceneKind`, with its numbers.
pub mod scene_kind {
    pub const MENU: i32 = 1;
    pub const GAMEPLAY: i32 = 4;
    pub const PAUSE_MENU: i32 = 5;
    pub const EDITOR_MAP: i32 = 8;
    pub const EDITOR_DIALOG: i32 = 9;
    pub const MULTIPLAYER: i32 = 10;
    pub const MODS_CATALOG: i32 = 11;
}

/// `ControllerSectionKind`, with its numbers.
pub mod section_kind {
    pub const FOCUS_LIST: i32 = 1;
    pub const PAGER: i32 = 2;
    pub const SPATIAL_CURSOR: i32 = 3;
    pub const TEXT_FIELD: i32 = 4;
    pub const MODAL_BUTTONS: i32 = 5;
    pub const GAMEPLAY: i32 = 6;
    pub const CAPTURE: i32 = 7;
}

const SCENE_NAMES: [&CStr; 16] = [
    c"None",
    c"Menu",
    c"Modal",
    c"TextEntry",
    c"Gameplay",
    c"PauseMenu",
    c"Notebook",
    c"Map",
    c"EditorMap",
    c"EditorDialog",
    c"Multiplayer",
    c"ModsCatalog",
    c"DownloadModal",
    c"CommandMenu",
    c"Chat",
    c"Viewer",
];

const SECTION_NAMES: [&CStr; 8] = [
    c"None",
    c"FocusList",
    c"Pager",
    c"SpatialCursor",
    c"TextField",
    c"ModalButtons",
    c"Gameplay",
    c"Capture",
];

fn name(names: &'static [&'static CStr], kind: i32) -> &'static CStr {
    usize::try_from(kind).ok().and_then(|kind| names.get(kind)).copied().unwrap_or(c"Unknown")
}

pub fn scene_name(kind: i32) -> &'static CStr {
    name(&SCENE_NAMES, kind)
}

pub fn section_name(kind: i32) -> &'static CStr {
    name(&SECTION_NAMES, kind)
}

/// `ControllerUiSection`: the part of a scene that has the focus.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Section {
    pub kind: i32,
    pub capabilities: u32,
    /// The control it belongs to, or -1.
    pub owner: i32,
}

impl Section {
    /// `None` for a kind that has no capabilities of its own.
    pub fn new(kind: i32, owner: i32) -> Option<Self> {
        let capabilities = match kind {
            section_kind::FOCUS_LIST | section_kind::TEXT_FIELD | section_kind::MODAL_BUTTONS => {
                can::MENU
            }
            section_kind::PAGER => can::MENU | can::PAGE,
            section_kind::SPATIAL_CURSOR => {
                can::MENU | can::POINT | can::EDITOR_MODE | can::PREVIEW | can::DELETE
            }
            section_kind::GAMEPLAY => can::PAUSE,
            section_kind::CAPTURE => can::CAPTURE | can::CANCEL,
            _ => return None,
        };
        Some(Self { kind, capabilities, owner })
    }
}

/// `ControllerUiScene`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Scene {
    pub kind: i32,
    pub section: Section,
    pub capabilities: u32,
    /// Actions that nothing handles become keys.
    pub menu_fallback: bool,
    pub consumes_left_stick: bool,
    pub consumes_right_stick: bool,
    pub confirm_is_pointer: bool,
}

impl Scene {
    /// `None` for a kind without a function in C++.
    pub fn new(kind: i32, owner: i32) -> Option<Self> {
        let (section, owner) = match kind {
            scene_kind::MENU | scene_kind::PAUSE_MENU => (section_kind::FOCUS_LIST, -1),
            scene_kind::EDITOR_DIALOG => (section_kind::FOCUS_LIST, owner),
            scene_kind::EDITOR_MAP => (section_kind::SPATIAL_CURSOR, owner),
            scene_kind::GAMEPLAY => (section_kind::GAMEPLAY, -1),
            _ => return None,
        };
        let section = Section::new(section, owner)?;
        let editor = kind == scene_kind::EDITOR_MAP;
        let pause = if kind == scene_kind::PAUSE_MENU { can::PAUSE } else { 0 };
        Some(Self {
            kind,
            section,
            capabilities: section.capabilities | pause,
            menu_fallback: section.kind == section_kind::FOCUS_LIST,
            consumes_left_stick: editor,
            consumes_right_stick: false,
            confirm_is_pointer: editor,
        })
    }

    /// `MenuControllerScene`.
    pub fn menu() -> Self {
        Self {
            kind: scene_kind::MENU,
            section: Section { kind: section_kind::FOCUS_LIST, capabilities: can::MENU, owner: -1 },
            capabilities: can::MENU,
            menu_fallback: true,
            consumes_left_stick: false,
            consumes_right_stick: false,
            confirm_is_pointer: false,
        }
    }

    fn can(&self, capabilities: u32) -> bool {
        (self.capabilities | self.section.capabilities) & capabilities != 0
    }

    pub fn accepts(&self, action: UiAction) -> bool {
        self.can(match action {
            UiAction::Up | UiAction::Down | UiAction::Left | UiAction::Right => can::NAVIGATE,
            UiAction::Confirm => can::CONFIRM | can::POINT | can::CAPTURE,
            UiAction::Cancel => can::CANCEL,
            UiAction::PagePrevious | UiAction::PageNext => can::PAGE,
            UiAction::PrimaryDown | UiAction::PrimaryUp | UiAction::PrimaryClick => can::POINT,
            UiAction::PreviousTab | UiAction::NextTab => can::EDITOR_MODE,
            UiAction::Preview => can::PREVIEW,
            UiAction::Delete => can::DELETE,
            UiAction::Pause => can::PAUSE,
        })
    }

    /// What the buttons do here, separated by `|`.
    pub fn prompts(&self) -> String {
        let multiplayer = self.kind == scene_kind::MULTIPLAYER;
        let mods = self.kind == scene_kind::MODS_CATALOG;
        let prompts = [
            (can::CONFIRM, "A Select"),
            (can::POINT, "A Place"),
            (can::CAPTURE, "A Capture"),
            (can::CANCEL, "B Back"),
            (can::PAGE, "LT/RT Page"),
            (can::EDITOR_MODE, if multiplayer || mods { "LB/RB Source" } else { "LB/RB Mode" }),
            (
                can::PREVIEW,
                match () {
                    () if multiplayer => "X Refresh",
                    () if mods => "X Apply",
                    () => "X Preview",
                },
            ),
            (can::DELETE, if multiplayer || mods { "Y Filter" } else { "Y Delete" }),
            (
                can::PAUSE,
                if self.kind == scene_kind::MENU { "Start Options" } else { "Start Pause" },
            ),
        ];
        let (a, others) = prompts.split_at(3); // only one of those for A
        let shown = |&&(capability, _): &&(u32, _)| self.can(capability);
        let shown: Vec<_> =
            a.iter().find(shown).into_iter().chain(others.iter().filter(shown)).collect();
        shown.iter().map(|(_, text)| *text).collect::<Vec<_>>().join("|")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(kind: i32) -> Scene {
        Scene::new(kind, 51).expect("a kind with a scene")
    }

    #[test]
    fn prompts_of_the_scenes() {
        for (kind, prompts) in [
            (scene_kind::MENU, "A Select|B Back"),
            (scene_kind::EDITOR_MAP, "A Select|B Back|LB/RB Mode|X Preview|Y Delete"),
            (scene_kind::GAMEPLAY, "Start Pause"),
            (scene_kind::PAUSE_MENU, "A Select|B Back|Start Pause"),
        ] {
            assert_eq!(scene(kind).prompts(), prompts);
        }
        let all = Scene { kind: scene_kind::MODS_CATALOG, capabilities: !can::CONFIRM, ..scene(4) };
        assert_eq!(
            all.prompts(),
            "A Place|B Back|LT/RT Page|LB/RB Source|X Apply|Y Filter|Start Pause"
        );
    }

    #[test]
    fn what_scenes_accept() {
        assert!(!scene(scene_kind::MENU).accepts(UiAction::PageNext));
        assert!(!scene(scene_kind::MENU).accepts(UiAction::Pause));
        assert!(scene(scene_kind::PAUSE_MENU).accepts(UiAction::Pause));
        assert!(scene(scene_kind::EDITOR_MAP).accepts(UiAction::PrimaryClick));
        assert!(!scene(scene_kind::GAMEPLAY).accepts(UiAction::Confirm));
        assert_eq!(scene(scene_kind::EDITOR_DIALOG).section.owner, 51);
        assert_eq!(scene(scene_kind::MENU).section.owner, -1);
        assert_eq!(Scene::new(2, 0), None);
        assert_eq!(scene(scene_kind::MENU), Scene::menu());
    }

    #[test]
    fn names() {
        assert_eq!(scene_name(15), c"Viewer");
        assert_eq!(section_name(section_kind::CAPTURE), c"Capture");
        assert_eq!(section_name(-1), c"Unknown");
    }
}
