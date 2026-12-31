use std::path::Path;

use poseidon_input::activity::Activity;
use poseidon_input::binding::{Binding, Profile, NO_MODIFIER};
use poseidon_input::category::{shown_for_gamepad, shown_for_keyboard, Category};
use poseidon_input::gamepad::{take_big_step, GamepadState, PAD_AXES};
use poseidon_input::keyboard::KeyboardState;
use poseidon_input::mouse::{Cursor, MouseState};
use poseidon_input::pilot::{on_foot, FootInput};
use poseidon_input::query::{on_recent_axis, Devices, Done, Movement};
use poseidon_input::{Action, UiTime, ACTIONS};

use super::{bits, Script};
use crate::dump::Dump;

const CONTEXTS: u8 = 13;
/// `UAN`.
const NO_ACTION: i32 = ACTIONS as i32;

fn read_key(script: &mut Script<'_>) -> usize {
    if script.below(8) != 0 {
        [0, 26, 22, 225][script.below(4) as usize]
    } else {
        script.short() as usize & 511
    }
}

fn read_code(script: &mut Script<'_>) -> u32 {
    let codes = [26, 26, 22, 225, 0x801a, 0x10000, 0x20003, 0x30001, 0x40000];
    if script.below(4) != 0 {
        return codes[script.below(9) as usize];
    }
    let device = script.below(6) as u32;
    let choice = script.byte();
    let value = if device == 2 {
        script.below(12) as u32
    } else if choice % 16 == 0 {
        script.short() as u32 & 0x7fff
    } else if device == 0 {
        read_key(script) as u32
    } else {
        script.below(8) as u32
    };
    let double = if choice & 0x60 != 0 { 0 } else { 0x8000 };
    let more = if choice == 0xff { 0x0100_0000 } else { 0 };
    value | device << 16 | double | more
}

fn read_binding(script: &mut Script<'_>) -> Binding {
    let mut binding = Binding::new(read_code(script));
    if script.below(3) == 0 {
        binding.modifier = read_code(script);
    }
    if script.below(4) == 0 {
        binding.mode = script.below(3);
    }
    binding.scale = match script.below(4) {
        0 => script.unit(),
        1 => -1.0,
        _ => 1.0,
    };
    binding
}

fn read_action(script: &mut Script<'_>) -> Action {
    let actions = [
        Action::MoveForward,
        Action::Turbo,
        Action::Fire,
        Action::LookAround,
        Action::LookAroundToggle,
        Action::AxisDive,
        Action::CheatEntry,
        Action::MoveBack,
    ];
    if script.below(4) != 0 {
        actions[script.below(8) as usize]
    } else {
        Action::ALL[script.below(ACTIONS as u8) as usize]
    }
}

/// `InputProfile`, with the lists that C++ keeps.
#[derive(Clone)]
struct Lists(Vec<Vec<Binding>>);

impl Lists {
    fn view(&self) -> Profile<'_> {
        Profile(std::array::from_fn(|i| self.0[i].as_slice()))
    }

    fn of(&mut self, action: Action) -> &mut Vec<Binding> {
        &mut self.0[action as usize]
    }

    fn bind(&mut self, action: Action, binding: Binding) {
        let bindings = self.of(action);
        if !bindings.contains(&binding) {
            bindings.push(binding);
        }
    }
}

fn no_bindings() -> Vec<Lists> {
    vec![Lists(vec![Vec::new(); ACTIONS]); CONTEXTS.into()]
}

/// `GInput` and `InputSubsystem`.
struct Game {
    keyboard: KeyboardState,
    mouse: MouseState,
    pad: GamepadState,
    focus_lost: i32,
    typing_cheat: bool,
    activity: Activity,
    cursor: Cursor,
    profiles: Vec<Lists>,
    context: usize,
    done: [bool; ACTIONS],
    context_done: Vec<[bool; ACTIONS]>,
    movement: Movement,
}

impl Game {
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

    fn action(&mut self, context: usize, action: Action, check_focus: bool) -> f32 {
        let bindings = self.profiles[context].of(action).clone();
        self.devices().action(&bindings, action, check_focus)
    }

    fn update(&mut self, out: &mut Dump) {
        let cheat_entry = self.action(self.context, Action::CheatEntry, false) > 0.0;
        self.done.fill(false);
        self.context_done.iter_mut().for_each(|done| done.fill(false));
        let (mut movement, mut cursor) = (self.movement, self.cursor);
        let profile = self.profiles[self.context].clone();
        let i = Action::LookAroundToggle as usize;
        let (mut context, mut any) = (false, false);
        let done = Done { context: &mut context, any: &mut any };
        movement.update(&self.devices(), &profile.view(), done, &mut cursor);
        (self.context_done[self.context][i], self.done[i]) = (context, any);
        (self.movement, self.cursor) = (movement, cursor);
        self.activity.look_around = movement.look_around;

        let m = &movement;
        let moves = [
            m.forward,
            m.fast_forward,
            m.slow_forward,
            m.back,
            m.left,
            m.right,
            m.up,
            m.down,
            m.turn_left,
            m.turn_right,
        ];
        out.floats("moves", &moves);
        out.floats("moves in GInput", &moves);
        out.int("fire", bits(&[m.fire, m.fire_edge, m.fire, m.fire_edge]));
        let (look, toggled) = (m.look_around, m.look_around_toggled);
        out.int("look around", bits(&[look, toggled, m.look_around_changed, look, toggled]));
        out.int("cheat entry", cheat_entry);
        out.floats("cursor", &[cursor.aim_x, cursor.x]);
        let done: Vec<u8> = self.done.iter().map(|&done| b'0' + u8::from(done)).collect();
        out.text("done", &done);
    }

    fn dump_on_foot(&mut self, (mouse_x, mouse_y): (f32, f32), out: &mut Dump) {
        let mut held = |action| self.action(self.context, action, true);
        let mut input = FootInput {
            forward: held(Action::MoveForward),
            back: held(Action::MoveBack),
            turn_left: held(Action::TurnLeft),
            turn_right: held(Action::TurnRight),
            up: held(Action::MoveUp),
            down: held(Action::MoveDown),
            left: held(Action::MoveLeft),
            right: held(Action::MoveRight),
            turbo: held(Action::Turbo),
            slow: held(Action::Walk),
            mouse_x,
            mouse_y,
            look_around: self.movement.look_around,
            ..Default::default()
        };
        let profile = self.profiles[self.context].clone();
        let mut pressed = |action: Action| {
            let i = action as usize;
            let (mut context, mut any) = (self.context_done[self.context][i], self.done[i]);
            let done = Done { context: &mut context, any: &mut any };
            self.devices().action_edge(profile.view().of(action), done, false, true)
        };
        input.fire = pressed(Action::Fire);
        input.toggle_weapons = pressed(Action::ToggleWeapons);
        input.reload_magazine = pressed(Action::ReloadMagazine);
        input.optics = pressed(Action::Optics);

        let c = on_foot(&input);
        let values = [
            c.throttle,
            c.steering,
            c.steering_right,
            c.pitch,
            c.roll,
            c.yaw,
            c.collective,
            c.look_x,
            c.look_y,
        ];
        out.floats("on foot", &values);
        let actions = [
            c.fire,
            c.toggle_weapons,
            c.reload_magazine,
            c.lock_target,
            c.headlights,
            c.optics,
            c.look_around,
            c.turbo,
            c.slow,
        ];
        out.int("on foot, actions", bits(&actions));
    }

    fn dump_times(&self, out: &mut Dump) {
        let a = &self.activity;
        for time in [
            a.keyboard_move,
            a.keyboard_cursor,
            a.keyboard_turn,
            a.keyboard_thrust,
            a.mouse_cursor,
            a.mouse_turn,
            a.pad_move,
            a.pad_thrust,
        ] {
            out.int(" time", time.0);
        }
        for i in 0..PAD_AXES {
            out.int(" axis time", self.pad.last_active[i].0);
            out.int(" axis big time", self.pad.big_last_active[i].0);
            out.int(" axis big last", self.pad.big_last[i]);
        }
        out.floats("axes", &self.pad.axes);
    }
}

pub fn actions(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script(data);
    let mut game = Game {
        keyboard: KeyboardState::default(),
        mouse: MouseState::default(),
        pad: GamepadState::default(),
        focus_lost: 0,
        typing_cheat: false,
        activity: Activity::default(),
        cursor: Cursor::default(),
        profiles: no_bindings(),
        context: 0,
        done: [false; ACTIONS],
        context_done: vec![[false; ACTIONS]; CONTEXTS.into()],
        movement: Movement::default(),
    };
    let mut now = UiTime(script.int() & 0x3fff_ffff);
    while !script.done() {
        match script.below(27) {
            0..=2 => {
                let key = read_key(&mut script);
                let flags = script.byte();
                let keyboard = &mut game.keyboard;
                keyboard.held[key] = if flags & 1 != 0 { script.unit() } else { 0.0 };
                keyboard.edges[key] = flags & 2 != 0;
                keyboard.double_edges[key] = flags & 4 != 0;
                keyboard.double_held[key] = flags & 8 != 0;
                continue;
            }
            3 => {
                let button = if script.flag() { 0 } else { script.below(8) as usize };
                let flags = script.byte();
                game.mouse.held[button] = (flags & 1).into();
                game.mouse.edges[button] = flags & 2 != 0;
                game.mouse.double_edges[button] = flags & 4 != 0;
                game.mouse.double_held[button] = flags & 8 != 0;
                continue;
            }
            4 => {
                let button =
                    if script.flag() { 3 * script.below(2) } else { script.below(12) } as usize;
                let flags = script.byte();
                game.pad.buttons[button] = (flags & 1).into();
                game.pad.button_edges[button] = flags & 2 != 0;
                game.pad.pov[button & 7] = flags & 4 != 0;
                game.pad.pov_edges[button & 7] = flags & 8 != 0;
                continue;
            }
            5 => {
                let axis = if script.flag() { 1 } else { script.below(8) as usize };
                game.pad.axes[axis] = script.unit() / 2.0;
                continue;
            }
            6 => {
                game.focus_lost = script.below(4) - 2;
                game.typing_cheat = script.below(8) == 0;
                game.activity.pad_enabled = script.below(4) != 0;
                continue;
            }
            7..=11 => {
                let context = if script.below(4) != 0 {
                    game.context
                } else {
                    script.below(CONTEXTS) as usize
                };
                let action = read_action(&mut script);
                if script.below(16) == 0 {
                    game.profiles[context].of(action).clear();
                }
                game.profiles[context].bind(action, read_binding(&mut script));
                continue;
            }
            12 => {
                game.context = script.below(3) as usize;
                continue;
            }
            13 => {
                let context = script.below(3) as usize;
                let action = read_action(&mut script);
                out.float("action", game.action(context, action, script.flag()));
                out.float("action in context", game.action(game.context, action, script.flag()));
                continue;
            }
            14 | 15 => {
                let action = read_action(&mut script);
                let (reset, check_focus) = (script.flag(), script.flag());
                let i = action as usize;
                let bindings = game.profiles[game.context].of(action).clone();
                let (mut context, mut any) = (game.context_done[game.context][i], game.done[i]);
                let done = Done { context: &mut context, any: &mut any };
                let edge = game.devices().action_edge(&bindings, done, reset, check_focus);
                (game.context_done[game.context][i], game.done[i]) = (context, any);
                out.int("action to do", edge);
                out.int("done", any);
                continue;
            }
            16 => {
                let code = read_code(&mut script);
                out.float("key", game.devices().key(code, script.flag()));
                let (reset, check_focus) = (script.flag(), script.flag());
                out.int("key to do", game.devices().key_edge(code, reset, check_focus));
                let key = code as usize & 511;
                out.int("edge", game.keyboard.edges[key]);
                out.int("double edge", game.keyboard.double_edges[key]);
                continue;
            }
            17 | 18 => {
                game.cursor.aim_x = script.unit();
                game.cursor.x = script.unit();
                if script.below(4) == 0 {
                    game.movement.look_around_toggled = false;
                }
                game.update(out);
                continue;
            }
            19 => {
                let activity = &mut game.activity;
                *match script.below(8) {
                    0 => &mut activity.keyboard_move,
                    1 => &mut activity.keyboard_turn,
                    2 => &mut activity.keyboard_cursor,
                    3 => &mut activity.keyboard_thrust,
                    4 => &mut activity.pad_move,
                    5 => &mut activity.pad_thrust,
                    6 => &mut activity.mouse_cursor,
                    _ => &mut activity.mouse_turn,
                } = now;
            }
            20 => {
                let active = game.activity.active(now);
                out.int("mouse turn", active.mouse_turn);
                out.int("mouse cursor", active.mouse_cursor);
                out.int("joystick", active.joystick);
                out.int("joystick thrust", active.joystick_thrust);
                out.int("keyboard cursor", active.keyboard_cursor_more_recent);
                out.int("mouse cursor recently", active.mouse_cursor_recently);
                continue;
            }
            21 => {
                if script.below(4) == 0 {
                    let pad = &mut game.pad;
                    let axes = [&mut pad.last_active[..], &mut pad.big_last_active[..]];
                    game.activity.forget(now, axes);
                    game.keyboard.view().forget();
                    game.typing_cheat = false;
                    game.cursor.forget_aim();
                }
            }
            22 => {
                let context = script.below(3) as usize;
                let (here, there) =
                    (game.profiles[game.context].clone(), game.profiles[context].clone());
                let (here, there) = (here.view(), there.view());
                let devices = game.devices();
                let axis = |action| devices.action(here.of(action), action, true);
                let sticks = [
                    devices.stick_forward(&here),
                    devices.stick_left(&here),
                    axis(Action::AxisThrust),
                    axis(Action::AxisRudder),
                    devices.forward(&there),
                    devices.fast_forward(&there),
                ];
                out.floats("sticks", &sticks);
                continue;
            }
            23 => {
                let (x, y) = (script.number(), script.number());
                let (x, y) = game.pad.view().set_left_stick(x, y, now);
                out.int("has stick", x != 0.0 || y != 0.0);
                out.floats("stick", &[x, y]);
            }
            24 => {
                let axis = if script.flag() { 1 } else { script.below(8) as usize };
                if script.flag() {
                    game.pad.last_active[axis] = UiTime(now.0 - script.passed());
                }
                if script.flag() {
                    game.pad.big_last_active[axis] = UiTime(now.0 - script.passed());
                }
                out.int("big step", take_big_step(&mut game.pad.big_last_active[axis], now));
                let bindings = game.profiles[game.context].of(read_action(&mut script));
                out.int("recent axis", on_recent_axis(bindings, &game.pad.last_active, now));
            }
            25 => {
                let mouse = (script.unit(), script.unit());
                game.dump_on_foot(mouse, out);
                continue;
            }
            _ => {
                now.0 += script.passed();
                continue;
            }
        }
        game.dump_times(out);
    }
}

fn dump_bindings(out: &mut Dump, bindings: &[Binding]) {
    out.int("bindings", bindings.len() as i64);
    for binding in bindings {
        out.int(" code", binding.code as i32);
        out.int(" same code", binding.code as i32);
        out.int(" modifier", binding.modifier as i32);
        out.int(" mode", binding.mode);
        out.float(" scale", binding.scale);
    }
}

fn dump_tables(out: &mut Dump) {
    for i in -1..7 {
        let category = Category::from_number(i);
        out.text("category", category.map_or(b"", |c| c.name().to_bytes()));
        let actions = category.unwrap_or(Category::OnFoot).actions();
        out.int("actions", actions.len() as i64);
        actions.iter().for_each(|&action| out.int(" action", action as i32));
        for i in 0..NO_ACTION + 2 {
            let flags = Action::from_number(i).map_or([false, true, true], |action| {
                [
                    actions.contains(&action),
                    shown_for_keyboard(action, category),
                    shown_for_gamepad(action, category),
                ]
            });
            out.int(" flags", bits(&flags));
        }
    }
    for action in Action::ALL {
        out.text("action", action.name().to_bytes());
        out.int(" axis", action.is_axis());
        for &code in action.codes() {
            out.int(" key", code as i32);
            out.int(" modifier", action.default_modifier(code).map_or(-1, |code| code as i32));
        }
    }
}

pub fn bindings(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script(data);
    if script.below(4) == 0 {
        dump_tables(out);
    }
    let mut profiles = no_bindings();
    let mut context = 0;
    while !script.done() {
        let action = if script.below(8) != 0 { script.below(3) } else { script.below(66) };
        let action = Action::ALL[action as usize];
        let profile = &mut profiles[context];
        match script.below(16) {
            0..=3 => profile.bind(action, read_binding(&mut script)),
            4 => profile.bind(action, Binding::new(read_code(&mut script))),
            5 => {
                let binding = read_binding(&mut script);
                profile.of(action).retain(|other| *other != binding);
            }
            6 => {
                let code = read_code(&mut script);
                profile.of(action).retain(|other| other.code != code);
            }
            7 => {
                let binding = read_binding(&mut script);
                out.int("has binding", profile.of(action).contains(&binding));
                continue;
            }
            8 => {
                let code = read_code(&mut script);
                out.int("has code", profile.of(action).iter().any(|other| other.code == code));
                continue;
            }
            9 => {
                if script.below(4) == 0 {
                    profile.of(action).clear();
                }
                if script.below(8) == 0 {
                    profile.0.iter_mut().for_each(Vec::clear);
                }
            }
            10 => {
                if script.below(4) == 0 {
                    profile.0 = Action::ALL.map(|a| a.defaults().collect()).into();
                    profile.0.iter().for_each(|bindings| dump_bindings(out, bindings));
                }
            }
            11 => {
                let codes =
                    [(); 3].map(|()| if script.flag() { read_code(&mut script) } else { 0 });
                *profile.of(action) =
                    codes.into_iter().filter(|&code| code != 0).map(Binding::new).collect();
            }
            12 | 13 => {
                let code = if script.below(16) != 0 { Some(read_code(&mut script)) } else { None };
                let except = script.flag();
                let slot = usize::try_from(script.below(4) - 1).ok();
                let modifier = if script.flag() { read_code(&mut script) } else { NO_MODIFIER };
                let except = except.then_some((action, slot));
                let conflict =
                    code.and_then(|code| profile.view().conflict(code, modifier, except));
                out.int("conflict", conflict.map_or(NO_ACTION, |action| action as i32));
                continue;
            }
            14 => {
                context = script.below(CONTEXTS) as usize;
                continue;
            }
            _ => {
                if script.below(4) == 0 {
                    let category = Category::from_number(script.below(8) - 1);
                    let category = category.unwrap_or(Category::OnFoot);
                    for &action in category.actions() {
                        for &context in category.contexts() {
                            *profiles[context as usize].of(action) = action.defaults().collect();
                        }
                    }
                    let lists = profiles.iter().flat_map(|profile| &profile.0);
                    lists.for_each(|bindings| dump_bindings(out, bindings));
                }
            }
        }
        dump_bindings(out, profiles[context].of(action));
    }
}
