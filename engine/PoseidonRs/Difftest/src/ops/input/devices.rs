use std::path::Path;

use poseidon_input::combo::ComboDetector;
use poseidon_input::curve::{CurveType, ResponseCurve};
use poseidon_input::keyboard::{CheatEntry, KeyEvent, KeyboardState, KEYS};
use poseidon_input::mouse::{
    Bounds, ButtonEvent, Cursor, MouseFrame, MouseState, Settings, MOUSE_BUTTONS,
};
use poseidon_input::rumble::RumbleManager;
use poseidon_input::UiTime;

use super::{bits, Script};
use crate::dump::Dump;

const KEY_NAMES: [&[u8]; 8] = [b"", b"Space", b"C", b"ra", b"SH", b"FREEZE", b"\xc4", b"campaign"];
const CHEATS: [&[u8]; 8] = [
    b"CAMPAIGN",
    b"topography",
    b"ENDMISSION",
    b"SAVEGAME",
    b"IWILLBETHEONE",
    b"CRASH",
    b"FREEZE",
    b"CAMP9IGN",
];

/// The queue of the C++ class.
fn queue_key(events: &mut Vec<KeyEvent>, key: i32, down: bool, time: u32) {
    if (0..KEYS as i32).contains(&key) && events.len() < 64 {
        events.push(KeyEvent { key, down, time });
    }
}

pub fn keyboard(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script(data);
    let (mut state, mut cheats) = (KeyboardState::default(), CheatEntry::default());
    let mut events = Vec::new();
    let mut now = script.int() as u32;
    while !script.done() {
        match script.below(13) {
            0..=3 => {
                // Half of them are few keys, so that some are tapped twice.
                let key = if script.below(8) != 0 {
                    let keys = if script.flag() { 4 } else { 48 };
                    script.below(keys)
                } else {
                    script.int()
                };
                let down = script.below(3) != 0;
                let offset = script.byte();
                let offset = if offset < 128 { 0 } else { i32::from(offset) - 192 };
                let time = now.wrapping_add_signed(offset);
                queue_key(&mut events, key, down, time);
                continue;
            }
            8 => {
                let key = script.below(4);
                queue_key(&mut events, key, true, now);
                queue_key(&mut events, key, false, now.wrapping_add(1));
                let again = now.wrapping_add_signed(script.passed());
                queue_key(&mut events, key, true, again);
                continue;
            }
            4 => {
                cheats.trigger = script.flag();
                continue;
            }
            5 => {
                let text = CHEATS[script.below(8) as usize];
                let count = script.below(16) as usize;
                for &letter in text.iter().take(count) {
                    let key = if letter == b'9' { 38 } else { i32::from(letter & 31) + 3 };
                    queue_key(&mut events, key, true, now);
                    queue_key(&mut events, key, false, now.wrapping_add(1));
                }
                continue;
            }
            6 => {
                if script.below(8) == 0 {
                    state.view().forget();
                    events.clear();
                    cheats = CheatEntry::default();
                }
            }
            7 => {
                if script.below(8) == 0 {
                    events.clear();
                }
                cheats.active = None;
                continue;
            }
            _ => {
                let delta =
                    if script.below(16) != 0 { script.passed() } else { script.int() } as u32;
                let passed = if script.below(8) != 0 { delta } else { script.byte().into() };
                now = now.wrapping_add(passed);
                let names: Vec<_> =
                    events.iter().map(|event| KEY_NAMES[event.key as usize & 7]).collect();
                let enabled = script.below(16) != 0;
                state.view().update(&mut cheats, &events, &names, now, delta, enabled);
                events.clear();
            }
        }
        out.int("now", now);
        dump_keyboard(out, &state, &cheats);
    }
}

fn dump_keyboard(out: &mut Dump, state: &KeyboardState, cheats: &CheatEntry) {
    for i in 0..KEYS {
        let (pressed, last, held) = (state.pressed[i], state.last_pressed[i], state.held[i]);
        let flags = bits(&[state.edges[i], state.double_edges[i], state.double_held[i]]);
        if (pressed, last, flags) == (0, 0, 0) && held == 0.0 {
            continue;
        }
        out.int("key", i as i64);
        out.int(" pressed", pressed);
        out.int(" last pressed", last);
        out.float(" held", held);
        out.int(" flags", flags);
    }
    out.int("cheat", cheats.active.map_or(0, |cheat| cheat as i32));
    out.int("waiting", cheats.waiting);
    out.text("typed", &cheats.typed);
}

pub fn mouse(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script(data);
    let mut state = MouseState::default();
    let mut events = Vec::new();
    let mut settings = Settings::default();
    let mut cursor = Cursor::default();
    let mut double_click = false;
    let mut now = script.int() & 0x3fff_ffff;
    while !script.done() {
        match script.below(12) {
            0 | 1 => {
                let button = if script.below(8) != 0 { script.below(4) } else { script.int() };
                let down = script.flag();
                if events.len() < 16 {
                    events.push(ButtonEvent { button, down });
                }
                continue;
            }
            2 | 3 => {
                let x = script.number() * 100.0;
                state.motion.moved(x, script.number() * 100.0);
                continue;
            }
            4 => {
                state.motion.wheel(script.number());
                continue;
            }
            5 => {
                settings.sensitivity_x = script.number();
                settings.sensitivity_y = script.number();
                settings.reverse_y = script.flag();
                settings.buttons_reversed = script.flag();
                continue;
            }
            6 => {
                tune(&mut script, &mut settings, out);
                continue;
            }
            7 => {
                if script.flag() {
                    state.motion.discard();
                    events.clear();
                } else {
                    state.motion.flush();
                }
            }
            _ => {
                now += script.passed();
                let focus_lost = if script.below(4) != 0 { 0 } else { script.below(5) - 2 };
                let look_around = script.below(4) == 0;
                let bounds = script.flag().then(|| Bounds {
                    min_x: -script.unit(),
                    max_x: script.unit(),
                    min_y: -script.unit(),
                    max_y: script.unit(),
                });
                let cursor_aspect = if script.below(4) != 0 { 1.5 } else { script.number() };
                let aim_aspect = if script.below(4) != 0 { 2.5 } else { script.number() };
                let frame = MouseFrame {
                    now: UiTime(now),
                    focus_lost,
                    look_around,
                    bounds,
                    cursor_aspect,
                    aim_aspect,
                };
                let outcome = state.view().update(&events, &settings, &mut cursor, &frame);
                events.clear();
                double_click = outcome.double_click;
                out.int("keyboard turn", outcome.keyboard_turn);
            }
        }
        dump_mouse(out, &state, double_click);
        out.floats("cursor", &[cursor.x, cursor.y, cursor.aim_x, cursor.aim_y, cursor.aim_wheel]);
    }
}

fn tune(script: &mut Script<'_>, settings: &mut Settings, out: &mut Dump) {
    let tuning = &mut settings.tuning;
    let dpi = |script: &mut Script<'_>| {
        if script.below(4) != 0 {
            i32::from(script.byte()) * 20
        } else {
            script.int()
        }
    };
    tuning.base_scale = script.number();
    tuning.dpi_normalize = script.flag();
    tuning.mouse_dpi = dpi(script);
    tuning.reference_dpi = dpi(script);
    tuning.smoothing = if script.flag() { script.unit() } else { 0.0 };
    tuning.acceleration = script.flag();
    tuning.accel_exponent = script.number();
    tuning.menu_cursor_scale = script.number();
    tuning.extended_range = script.flag();
    out.float("dpi factor", tuning.dpi_factor());
    out.float("least sensitivity", tuning.sensitivity_range().0);
    out.float("most sensitivity", tuning.sensitivity_range().1);
    if script.below(4) != 0 {
        out.int("normalized", tuning.normalize());
    }
    let values =
        [tuning.base_scale, tuning.smoothing, tuning.accel_exponent, tuning.menu_cursor_scale];
    out.floats("tuning", &values);
    out.int("mouse dpi", tuning.mouse_dpi);
    out.int("reference dpi", tuning.reference_dpi);
}

fn dump_mouse(out: &mut Dump, state: &MouseState, double_click: bool) {
    out.floats("held", &state.held);
    for i in 0..MOUSE_BUTTONS {
        let flags = [state.edges[i], state.double_edges[i], state.double_held[i]];
        out.int(" flags", bits(&flags));
    }
    let motion = &state.motion;
    let delta = [motion.delta_x, motion.delta_y, motion.delta_wheel, motion.raw_x, motion.raw_y];
    out.floats("delta", &delta);
    let (held, edges) = (&state.held, &state.edges);
    let shown = bits(&[
        held[0] > 0.0,
        held[1] > 0.0,
        held[2] > 0.0,
        edges[0],
        edges[1],
        edges[2],
        double_click,
    ]);
    out.int("left, right, middle", shown);
    out.int("cursor active", motion.cursor_active.0);
    out.int("turn active", motion.turn_active.0);
}

pub fn small(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script(data);
    let mut combo = ComboDetector::default();
    let mut rumble = RumbleManager::default();
    let time = |script: &mut Script<'_>, scale: f32| {
        if script.below(8) != 0 {
            f32::from(script.byte()) * scale
        } else {
            script.number()
        }
    };
    while !script.done() {
        match script.below(10) {
            0 => combo.press(),
            1 => combo.release(),
            2 => {
                if script.below(4) == 0 {
                    combo.reset();
                }
            }
            3 => {
                combo.double_tap_window = f32::from(script.byte()) * 2.0;
                combo.hold_threshold = f32::from(script.byte()) * 2.0;
            }
            4 | 5 => combo.update(time(&mut script, 1.0)),
            6 => {
                curves(&mut script, out);
                continue;
            }
            7 => rumble.set_engine(script.number() / 4.0),
            8 => {
                let (begin, end) = (script.number() / 4.0, script.number() / 4.0);
                rumble.effect.start(begin, end, time(&mut script, 4.0));
            }
            _ => {
                if script.below(16) == 0 {
                    rumble.stop();
                }
                for _ in 0..3 {
                    let (left, right) = rumble.evaluate(time(&mut script, 1.0));
                    out.floats("motors", &[left, right]);
                    out.int("effect", rumble.effect.active);
                }
                out.float("engine", rumble.engine);
                continue;
            }
        }
        out.int("combo", combo.state as i32);
        out.int("double tap", combo.double_tap);
        out.int("hold", combo.hold);
        out.float("held for", combo.hold_timer);
    }
}

fn curves(script: &mut Script<'_>, out: &mut Dump) {
    let kinds = [
        CurveType::Linear,
        CurveType::Quadratic,
        CurveType::Cubic,
        CurveType::SCurve,
        CurveType::Exponential,
    ];
    let curve = ResponseCurve {
        kind: kinds[script.below(5) as usize],
        dead_zone: script.unit() / 4.0,
        saturation: script.unit() / 4.0,
        exponent: script.number(),
        sensitivity: script.number(),
    };
    for _ in 0..4 {
        out.float("curve", curve.apply(script.unit()));
    }
    out.float("stick", ResponseCurve::stick().apply(script.unit() / 4.0));
    out.float("trigger", ResponseCurve::trigger().apply(script.unit() / 4.0));
    out.float("flight stick", ResponseCurve::flight_stick().apply(script.unit() / 4.0));
}
