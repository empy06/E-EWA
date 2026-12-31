use std::path::Path;

use poseidon_input::controller::{Controller, PadFrame, PadReading};
use poseidon_input::gamepad::{GamepadState, PadSettings, PAD_AXES, PAD_POV};
use poseidon_input::keyboard::{CheatEntry, KeyEvent, KeyboardState};
use poseidon_input::menu::UiAction;
use poseidon_input::mouse::{
    aspect, Bounds, ButtonEvent, Cursor, MouseFrame, MouseState, Settings, BASE_ASPECT,
};
use poseidon_input::queue::{route, Intent, Route, UiQueue};
use poseidon_input::scene::{can, scene_kind, Scene};
use poseidon_input::UiTime;

use super::{bits, Script};
use crate::dump::Dump;

const ESCAPE: usize = 41;

/// The world of `input_pad.cpp`.
struct World {
    enabled: bool,
    effect: bool,
    scene: Scene,
    handles: bool,
    again: i32,
}

impl World {
    fn more(&mut self, queue: &mut UiQueue) {
        for i in (1..=self.again).rev() {
            queue.push_key(0x61 + i as u32, false);
            let action = UiAction::from_number(i).expect("an action");
            queue.push_intent(Intent { action, fallback: true });
            queue.push_text(b"z");
        }
        self.again = 0;
    }

    fn editor(&self) -> bool {
        [scene_kind::EDITOR_MAP, scene_kind::EDITOR_DIALOG].contains(&self.scene.kind)
    }
}

struct Engine {
    size: [i32; 2],
    size_2d: [i32; 2],
    ui: [f32; 4],
}

/// `GInput` and the statics of `InputProcessingSdl.cpp`, with a shell around the Rust code that
/// does what the C++ one does.
struct Game {
    keyboard: KeyboardState,
    keyboard_turn: UiTime,
    keys: Vec<KeyEvent>,
    mouse: MouseState,
    buttons: Vec<ButtonEvent>,
    cursor: Cursor,
    pad: GamepadState,
    pad_active: UiTime,
    settings: PadSettings,
    focus_lost: i32,
    look_around: bool,
    synthetic: (f32, f32),
    controller: Controller,
    queue: UiQueue,
    open: bool,
    reading: PadReading,
    now: UiTime,
    ticks: u32,
}

impl Game {
    fn click(&mut self, down: bool) {
        if self.buttons.len() < 16 {
            self.buttons.push(ButtonEvent { button: 0, down });
        }
    }

    fn dispatch(&mut self, world: Option<&mut World>, out: &mut Dump) {
        if self.queue.take_release() {
            self.click(false);
        }
        let Some(world) = world else {
            self.queue.clear();
            return;
        };
        while let Some(intent) = self.queue.next_intent() {
            let scene = world.scene;
            let route = route(&scene, intent.action);
            if route == Route::World {
                out.int("world: action", intent.action as i32);
                world.more(&mut self.queue);
                if world.handles || !intent.fallback || !scene.menu_fallback {
                    continue;
                }
            }
            if let Some(down) = self.queue.send(intent.action, route) {
                self.click(down);
            }
        }
        while let Some(key) = self.queue.next_key() {
            out.int(if key.down { "world: key down" } else { "world: key up" }, key.key);
            if key.down {
                world.more(&mut self.queue);
            }
        }
        while let Some(code) = self.queue.next_char() {
            out.int("world: char", code);
        }
    }

    fn mouse_frame(&mut self, world: &World, engine: Option<&Engine>) {
        if !world.enabled {
            self.mouse.motion.discard();
            self.buttons.clear();
            return;
        }
        let frame = MouseFrame {
            now: self.now,
            focus_lost: self.focus_lost,
            look_around: self.look_around,
            bounds: engine.map(|e| Bounds::around_ui(e.ui[0], e.ui[1], e.ui[2], e.ui[3])),
            cursor_aspect: engine.map_or(BASE_ASPECT, |e| aspect(e.size_2d[0], e.size_2d[1])),
            aim_aspect: engine.map_or(BASE_ASPECT, |e| aspect(e.size[0], e.size[1])),
        };
        let mut mouse = self.mouse.view();
        let outcome = mouse.update(&self.buttons, &Settings::default(), &mut self.cursor, &frame);
        self.buttons.clear();
        if outcome.keyboard_turn {
            self.keyboard_turn = self.now;
        }
    }

    fn pad_frame(&mut self, world: &World, connected: bool, out: &mut Dump) {
        self.open |= connected;
        let frame = PadFrame {
            now: self.now,
            reading: self.open.then_some(self.reading),
            synthetic: Some(self.synthetic).filter(|&(x, y)| x != 0.0 || y != 0.0),
            enabled: world.enabled,
            settings: self.settings,
            focus_lost: self.focus_lost,
            camera_effect: world.effect,
            editor: world.editor(),
        };
        let outcome =
            self.controller.update(&mut self.pad.view(), &mut self.cursor, &mut self.queue, &frame);
        if outcome.moved {
            self.pad_active = self.now;
        }
        if outcome.looked {
            self.mouse.motion.cursor_active = self.now;
            self.mouse.motion.turn_active = self.now;
        }
        if outcome.escape && self.keys.len() < 64 {
            for (down, time) in [(true, self.ticks), (false, self.ticks.wrapping_add(1))] {
                if self.keys.len() < 64 {
                    self.keys.push(KeyEvent { key: ESCAPE as i32, down, time });
                }
            }
        }
        if self.open {
            let (left, right) = self.controller.rumble.motors(self.ticks);
            out.int("rumble left", left);
            out.int("rumble right", right);
            out.int("rumble time", 50);
        }
    }

    fn dump(&self, out: &mut Dump) {
        let pad = &self.pad;
        out.floats("buttons", &pad.buttons);
        let mut flags: Vec<u8> = pad.button_edges.iter().map(|&e| b'0' + u8::from(e)).collect();
        flags.extend(
            (0..PAD_POV)
                .map(|i| b'0' + bits(&[pad.pov[i], pad.pov_before[i], pad.pov_edges[i]]) as u8),
        );
        out.text("flags", &flags);
        out.floats("axes", &pad.axes);
        for i in 0..PAD_AXES {
            out.int(" last", pad.last[i]);
            out.int(" last active", pad.last_active[i].0);
            out.int(" big last", pad.big_last[i]);
            out.int(" big last active", pad.big_last_active[i].0);
        }
        out.int("pad active", self.pad_active.0);
        out.int("cursor active", self.mouse.motion.cursor_active.0);
        out.int("turn active", self.mouse.motion.turn_active.0);
        out.int("keyboard turn active", self.keyboard_turn.0);
        let cursor = &self.cursor;
        out.floats("cursor", &[cursor.x, cursor.y, cursor.aim_x, cursor.aim_y, cursor.aim_wheel]);
        out.floats("mouse buttons", &self.mouse.held);
        out.int("escape", self.keyboard.edges[ESCAPE]);
        out.int("escape pressed", self.keyboard.last_pressed[ESCAPE]);
    }
}

/// By the order of the list of buttons in `input_pad.cpp`.
fn button(reading: &mut PadReading, i: i32) -> &mut bool {
    const PLACES: [usize; 10] = [0, 1, 2, 3, 4, 5, 8, 9, 10, 11];
    match i {
        10 => &mut reading.up,
        11 => &mut reading.down,
        12 => &mut reading.left,
        13 => &mut reading.right,
        _ => &mut reading.buttons[PLACES[i as usize]],
    }
}

pub fn pad(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script(data);
    let menu = Scene::new(scene_kind::MENU, -1).expect("the menu");
    let mut world = World { enabled: true, effect: false, scene: menu, handles: false, again: 0 };
    let mut has_world = true;
    let mut engine = Engine { size: [1600, 900], size_2d: [1600, 900], ui: [0.0, 0.0, 1.0, 1.0] };
    let mut has_engine = false;
    let mut connected = false;
    let mut game = Game {
        keyboard: KeyboardState::default(),
        keyboard_turn: UiTime::MIN,
        keys: Vec::new(),
        mouse: MouseState::default(),
        buttons: Vec::new(),
        cursor: Cursor::default(),
        pad: GamepadState::default(),
        pad_active: UiTime::MIN,
        settings: PadSettings::default(),
        focus_lost: 0,
        look_around: false,
        synthetic: (0.0, 0.0),
        controller: Controller::default(),
        queue: UiQueue::new(),
        open: false,
        reading: PadReading::default(),
        ticks: script.int() as u32,
        now: UiTime(script.int() & 0x3fff_ffff),
    };
    while !script.done() {
        match script.below(24) {
            0..=3 => {
                let axis = script.below(6);
                let positions = [0, 0, 32767, -32768, -32767, 9000, -20000, 6900];
                let value = if script.below(3) != 0 {
                    positions[script.below(8) as usize]
                } else {
                    script.short()
                };
                let reading = &mut game.reading;
                *match axis {
                    0 => &mut reading.left_x,
                    1 => &mut reading.left_y,
                    2 => &mut reading.right_x,
                    3 => &mut reading.right_y,
                    4 => &mut reading.left_trigger,
                    _ => &mut reading.right_trigger,
                } = value;
            }
            4..=6 => {
                let button = button(&mut game.reading, script.below(14));
                *button = !*button;
            }
            7 => {
                connected = script.below(4) != 0;
                if connected {
                    game.open = true;
                } else if script.below(4) != 0 && game.open {
                    game.open = false;
                    game.pad.view().disconnect();
                }
            }
            8 => {
                game.settings.reverse_y = script.flag();
                game.settings.stick_dead_zone =
                    if script.flag() { 0.21 } else { script.unit() / 4.0 };
                game.settings.trigger_dead_zone =
                    if script.flag() { 0.1 } else { script.unit() / 4.0 };
                game.settings.look_sensitivity = script.number();
                game.focus_lost = script.below(3) - 1;
            }
            9 => {
                let mut position = || if script.flag() { script.unit() } else { 0.0 };
                let (x, y) = (position(), position());
                game.synthetic = game.pad.view().set_left_stick(x, y, game.now);
            }
            10 => {
                world.enabled = script.below(8) != 0;
                world.effect = script.flag();
                has_world = script.below(8) != 0;
            }
            11 => {
                let kinds = [
                    scene_kind::MENU,
                    scene_kind::EDITOR_MAP,
                    scene_kind::EDITOR_DIALOG,
                    scene_kind::GAMEPLAY,
                    scene_kind::PAUSE_MENU,
                ];
                if let Some(&kind) = kinds.get(script.below(6) as usize) {
                    let owner = [scene_kind::EDITOR_MAP, scene_kind::EDITOR_DIALOG]
                        .contains(&kind)
                        .then(|| script.byte());
                    let owner = owner.map_or(-1, i32::from);
                    world.scene = Scene::new(kind, owner).expect("a kind with a scene");
                } else {
                    world.scene.kind = script.below(18);
                    world.scene.capabilities = script.short() as u32 & (can::DELETE * 2 - 1);
                    world.scene.menu_fallback = script.flag();
                }
                world.handles = script.flag();
                world.again = script.below(4);
            }
            12 => {
                let (begin, end) = (script.number() / 4.0, script.number() / 4.0);
                let seconds = if script.below(8) != 0 {
                    script.passed() as f32 / 1000.0
                } else {
                    script.unit()
                };
                game.controller.rumble.play(begin, end, seconds, game.ticks);
            }
            13 => game.controller.rumble.set_engine(script.number() / 4.0),
            14 => {
                let key = script.byte().into();
                let down = script.flag();
                // Sometimes about as many as fit.
                let count = if script.below(8) != 0 { 1 } else { 56 + script.below(12) };
                for _ in 0..count {
                    game.queue.push_key(key, down);
                }
            }
            15 => {
                let count = script.below(20);
                let text: Vec<u8> = (0..count)
                    .map(|_| {
                        let high = script.below(4) != 0;
                        script.byte() | if high { 0x80 } else { 0 }
                    })
                    .collect();
                game.queue.push_text(&text);
            }
            16 => {
                let action = UiAction::from_number(script.below(16)).expect("an action");
                let fallback = script.flag();
                let count = if script.below(8) != 0 { 1 } else { 56 + script.below(12) };
                for _ in 0..count {
                    game.queue.push_intent(Intent { action, fallback });
                }
            }
            17 => {
                engine.size = [script.short().into(), script.short().into()];
                engine.size_2d = [script.short().into(), script.short().into()];
                engine.ui = [(); 4].map(|()| script.unit() / 8.0);
                has_engine = script.below(4) != 0;
            }
            18 => {
                game.look_around = script.flag();
                let x = script.unit() * 50.0;
                game.mouse.motion.moved(x, script.unit() * 50.0);
                game.mouse.motion.wheel(script.unit());
                if has_world {
                    game.mouse_frame(&world, has_engine.then_some(&engine));
                }
                game.dump(out);
            }
            19 => {
                game.dispatch(has_world.then_some(&mut world), out);
                if has_world {
                    let (keys, enabled) = (std::mem::take(&mut game.keys), world.enabled);
                    let mut keyboard = game.keyboard.view();
                    let mut cheats = CheatEntry::default();
                    keyboard.update(&mut cheats, &keys, &[], game.ticks, 16, enabled);
                }
                game.dump(out);
            }
            _ => {
                let passed = script.passed();
                game.now.0 += passed;
                game.ticks = game.ticks.wrapping_add_signed(passed);
                has_world = true;
                game.pad_frame(&world, connected, out);
                game.dump(out);
            }
        }
    }
    game.dispatch(has_world.then_some(&mut world), out);
}
