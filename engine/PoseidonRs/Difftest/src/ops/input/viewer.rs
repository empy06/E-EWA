use std::path::Path;

use poseidon_input::viewer::{poll, ViewerControls, ViewerInput, ViewerState};

use super::{bits, Script};
use crate::dump::Dump;

fn dump_controls(out: &mut Dump, c: &ViewerControls) {
    let values =
        [c.translate_x, c.translate_y, c.rotate_x, c.rotate_y, c.pan_x, c.pan_y, c.zoom, c.scrub];
    out.floats("controls", &values);
    let keys = [
        c.play_pause,
        c.reset_animation,
        c.open_animation,
        c.reload_textures,
        c.toggle_help,
        c.toggle_cursor_lock,
        c.reset_viewer,
        c.exit,
    ];
    out.int(" keys", bits(&keys));
}

/// Never infinite; see `input_menus.cpp`.
fn read_motion(script: &mut Script<'_>) -> f32 {
    if script.below(8) != 0 {
        script.unit() * 100.0
    } else {
        script.number()
    }
}

fn read_vector(script: &mut Script<'_>) -> [f32; 3] {
    std::array::from_fn(|_| script.number())
}

/// The mouse, and the keys that `input_menus.cpp` lists.
#[derive(Default)]
struct Keys {
    held: [bool; 6],
    edges: [bool; 7],
    wheel: f32,
}

impl Keys {
    fn take(&mut self, buttons: i32, mouse_x: f32, mouse_y: f32) -> ViewerInput {
        let [scrub_back, scrub_forward, help_key, slash, left_shift, right_shift] = self.held;
        let [play_pause, reset_animation, open_animation, reload_textures, reset_viewer, toggle_cursor_lock, exit] =
            std::mem::take(&mut self.edges);
        ViewerInput {
            mouse_x,
            mouse_y,
            wheel: std::mem::take(&mut self.wheel),
            left: buttons & 1 != 0,
            right: buttons & 2 != 0,
            middle: buttons & 4 != 0,
            scrub_back,
            scrub_forward,
            help_key,
            slash,
            shift: left_shift || right_shift,
            play_pause,
            reset_animation,
            open_animation,
            reload_textures,
            toggle_cursor_lock,
            reset_viewer,
            exit,
        }
    }
}

pub fn viewer(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script(data);
    let mut keys = Keys::default();
    let mut help_held = false;
    let mut state = ViewerState {
        position: [0.0; 3],
        orientation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        phase: 0.0,
        speed: 0.0,
        camera: [0.0; 3],
        camera_aside: [1.0, 0.0, 0.0],
        camera_up: [0.0, 1.0, 0.0],
    };
    while !script.done() {
        match script.below(8) {
            0 => {
                let key = script.below(6) as usize;
                keys.held[key] = script.flag();
                continue;
            }
            1 => {
                keys.edges[script.below(7) as usize] = true;
                continue;
            }
            2 => {
                state.position = read_vector(&mut script);
                state.camera = read_vector(&mut script);
            }
            3 => {
                state.camera_aside = read_vector(&mut script);
                state.camera_up = read_vector(&mut script);
                state.orientation[2] = read_vector(&mut script);
            }
            4 => {
                state.phase = script.number();
                state.speed = script.number();
            }
            _ => {
                let buttons = script.below(8);
                let (x, y) = (read_motion(&mut script), read_motion(&mut script));
                if script.flag() {
                    keys.wheel = script.number();
                }
                let controls = poll(&keys.take(buttons, x, y), &mut help_held);
                dump_controls(out, &controls);
                out.float("wheel left", keys.wheel);
                out.int("keys left", bits(&keys.edges));
                let delta = f32::from(script.byte()) / 100.0;
                state.apply(&controls, delta, script.number());
                out.int("side effects", bits(&[controls.reload_textures, controls.exit]));
            }
        }
        out.floats("position", &state.position);
        for (axis, vector) in ["aside", "up", "forward"].into_iter().zip(&state.orientation) {
            out.floats(axis, vector);
        }
        out.floats("animation", &[state.phase, state.speed]);
        out.floats("camera", &state.camera);
        out.floats("camera forward", &[0.0, 0.0, 1.0]);
        out.floats("camera aside", &state.camera_aside);
        out.floats("camera up", &state.camera_up);
    }
}
