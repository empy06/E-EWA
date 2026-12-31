use std::path::Path;

use poseidon_input::menu::{in_editor, in_game, in_menu, Dispatch, Repeater, UiAction};
use poseidon_input::scene::{scene_kind, scene_name, section_kind, section_name, Scene, Section};
use poseidon_input::UiTime;

use super::{bits, Script};
use crate::dump::Dump;

const ACTIONS: i32 = UiAction::ALL.len() as i32;

fn dump_section(out: &mut Dump, section: &Section) {
    out.int("section", section.kind);
    out.text(" name", section_name(section.kind).to_bytes());
    out.int(" capabilities", section.capabilities);
    out.int(" owner", section.owner);
}

fn dump_scene(out: &mut Dump, scene: &Scene) {
    out.int("scene", scene.kind);
    out.text(" name", scene_name(scene.kind).to_bytes());
    dump_section(out, &scene.section);
    out.int(" capabilities", scene.capabilities);
    let flags = [
        scene.menu_fallback,
        scene.consumes_left_stick,
        scene.consumes_right_stick,
        scene.confirm_is_pointer,
    ];
    out.int(" flags", bits(&flags));
    let accepts = |i| UiAction::from_number(i).is_some_and(|action| scene.accepts(action));
    let accepted: Vec<bool> = (-1..=ACTIONS).map(accepts).collect();
    out.int(" accepts", bits(&accepted));
    out.text(" prompts", scene.prompts().as_bytes());
}

pub fn menus(_: &Path, data: &[u8], out: &mut Dump) {
    for i in -1..=ACTIONS {
        for map in [in_menu, in_editor, in_game] {
            let (kind, key) = UiAction::from_number(i).map_or(Dispatch::None, map).number();
            out.int("dispatch", kind);
            out.int(" key", key as i32);
        }
    }

    let mut script = Script(data);
    let mut repeater = Repeater::default();
    let mut now = UiTime(script.int() & 0x3fff_ffff);
    while !script.done() {
        match script.below(8) {
            0 => {
                let owner = script.short().into();
                let kind = [
                    section_kind::FOCUS_LIST,
                    section_kind::PAGER,
                    section_kind::MODAL_BUTTONS,
                    section_kind::SPATIAL_CURSOR,
                    section_kind::TEXT_FIELD,
                    section_kind::CAPTURE,
                    section_kind::GAMEPLAY,
                ][script.below(7) as usize];
                dump_section(out, &Section::new(kind, owner).expect("a kind of section"));
            }
            1 => {
                let owner = script.short().into();
                let kind = [
                    scene_kind::MENU,
                    scene_kind::EDITOR_MAP,
                    scene_kind::EDITOR_DIALOG,
                    scene_kind::GAMEPLAY,
                    scene_kind::PAUSE_MENU,
                ][script.below(5) as usize];
                dump_scene(out, &Scene::new(kind, owner).expect("a kind with a scene"));
            }
            2 => {
                let kind = script.below(18) - 1;
                let section_kind = script.below(10) - 1;
                let mut some = || i32::from(script.short() & script.short()) as u32;
                let section = Section { kind: section_kind, capabilities: some(), owner: -1 };
                dump_scene(out, &Scene { kind, section, capabilities: some(), ..Scene::menu() });
            }
            3 => {
                if script.below(4) == 0 {
                    repeater.reset();
                } else if let Some(action) = UiAction::from_number(script.below(8) - 1) {
                    repeater.reset_one(action);
                }
            }
            _ => {
                let action =
                    if script.below(4) != 0 { script.below(2) } else { script.below(18) - 1 };
                for _ in 0..=script.below(8) {
                    now.0 += i32::from(script.byte());
                    let pressed = script.below(16) != 0;
                    let emitted = UiAction::from_number(action)
                        .is_some_and(|action| repeater.emit(action, pressed, now));
                    out.int("emit", emitted);
                }
            }
        }
    }
}
