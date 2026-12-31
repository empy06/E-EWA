//! C interface of `poseidon-input`; declared in `include/PoseidonRs/Input.h`.
//!
//! The arrays belong to C++. Structs of pointers, such as [`Keys`], lend them to Rust for one
//! call. Structs that have no pointers are the types of `poseidon-input` themselves.

use std::ffi::c_void;
use std::mem::size_of;

use poseidon_input::combo::{ComboDetector, ComboState};
use poseidon_input::controller::{Controller, PadFrame, PadOutcome, PadReading};
use poseidon_input::curve::{CurveType, ResponseCurve};
use poseidon_input::gamepad::{Gamepad, PadSettings};
use poseidon_input::keyboard::{CheatEntry, KeyEvent, Keyboard};
use poseidon_input::menu::UiAction;
use poseidon_input::mouse::{
    self, Bounds, ButtonEvent, Cursor, Motion, Mouse, MouseFrame, Settings,
};
use poseidon_input::queue::{self, Intent, Route, UiKey, UiQueue};
use poseidon_input::rumble::{RumbleEffect, RumbleManager};
use poseidon_input::scene::Scene;
use poseidon_input::UiTime;

use crate::{bytes, Reply, WriteFn};

// The C++ side checks the same numbers.
const _: () = {
    assert!(size_of::<KeyEvent>() == 12);
    assert!(size_of::<ButtonEvent>() == 8);
    assert!(size_of::<Motion>() == 48);
    assert!(size_of::<Settings>() == 48);
    assert!(size_of::<Cursor>() == 20);
    assert!(size_of::<Bounds>() == 16);
    assert!(size_of::<PadSettings>() == 16);
    assert!(size_of::<PadReading>() == 28);
    assert!(size_of::<PadOutcome>() == 3);
    assert!(size_of::<RumbleEffect>() == 20);
    assert!(size_of::<Scene>() == 24);
    assert!(size_of::<UiKey>() == 8);
};

/// # Safety
/// `data` must point to `N` valid elements that nothing else uses during `'a`.
unsafe fn array<'a, T, const N: usize>(data: *mut T) -> &'a mut [T; N] {
    // SAFETY: promised by the caller.
    unsafe { &mut *data.cast() }
}

/// # Safety
/// `data` must point to `count` valid elements that stay unchanged for `'a`, or `count` must be 0.
unsafe fn slice<'a, T>(data: *const T, count: usize) -> &'a [T] {
    if count == 0 {
        &[]
    } else {
        // SAFETY: promised by the caller.
        unsafe { std::slice::from_raw_parts(data, count) }
    }
}

/// `prs_text`.
#[repr(C)]
pub struct Text {
    data: *const u8,
    size: usize,
}

/// `prs_keys`.
#[repr(C)]
pub struct Keys {
    pressed: *mut u32,
    last_pressed: *mut u32,
    held: *mut f32,
    edges: *mut bool,
    double_edges: *mut bool,
    double_held: *mut bool,
}

impl Keys {
    /// # Safety
    /// As for [`array`], for all pointers.
    unsafe fn view<'a>(&self) -> Keyboard<'a> {
        // SAFETY: promised by the caller.
        unsafe {
            Keyboard {
                pressed: array(self.pressed),
                last_pressed: array(self.last_pressed),
                held: array(self.held),
                edges: array(self.edges),
                double_edges: array(self.double_edges),
                double_held: array(self.double_held),
            }
        }
    }
}

/// `prs_cheats`.
#[repr(C)]
pub struct Cheats {
    trigger: bool,
    waiting: bool,
    typed: Text,
}

/// Returns the number of a cheat that was completed, or 0. The reply is what has been typed of the
/// next cheat, and the text of the completed one.
///
/// # Safety
/// The pointers in `keys` must be valid, as well as `count` events and names (names can be null),
/// and `write` must be callable with `context`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn prs_keyboard_update(
    keys: &Keys,
    events: *const KeyEvent,
    names: *const Text,
    count: usize,
    cheats: &mut Cheats,
    now: u32,
    delta: u32,
    enabled: bool,
    write: WriteFn,
    context: *mut c_void,
) -> i32 {
    // SAFETY: promised by the caller.
    let (mut keyboard, events, names, typed) = unsafe {
        let names = slice(names, if names.is_null() { 0 } else { count });
        let names: Vec<_> = names.iter().map(|name| bytes(name.data, name.size)).collect();
        let typed = bytes(cheats.typed.data, cheats.typed.size).to_vec();
        (keys.view(), slice(events, count), names, typed)
    };
    let mut entry =
        CheatEntry { trigger: cheats.trigger, waiting: cheats.waiting, typed, active: None };
    let completed = keyboard.update(&mut entry, events, &names, now, delta, enabled);
    cheats.waiting = entry.waiting;
    let mut reply = Reply::default();
    reply.bytes(&entry.typed);
    reply.bytes(&completed.unwrap_or_default());
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
    entry.active.map_or(0, |cheat| cheat as i32)
}

/// # Safety
/// The pointers in `keys` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_keyboard_forget(keys: &Keys) {
    // SAFETY: promised by the caller.
    unsafe { keys.view() }.forget();
}

/// `prs_mouse_buttons`.
#[repr(C)]
pub struct MouseButtons {
    held: *mut f32,
    edges: *mut bool,
    double_edges: *mut bool,
    double_held: *mut bool,
    last_pressed: *mut i32,
}

/// `prs_mouse_frame`.
#[repr(C)]
pub struct CMouseFrame {
    now: UiTime,
    focus_lost: i32,
    look_around: bool,
    bounds: *const Bounds,
    cursor_aspect: f32,
    aim_aspect: f32,
}

/// Returns whether this counts as turning by keyboard.
///
/// # Safety
/// The pointers in `buttons` must be valid, as well as `count` events, and `frame.bounds` if it is
/// not null.
#[no_mangle]
pub unsafe extern "C" fn prs_mouse_update(
    buttons: &MouseButtons,
    motion: &mut Motion,
    events: *const ButtonEvent,
    count: usize,
    settings: &Settings,
    cursor: &mut Cursor,
    frame: &CMouseFrame,
    double_click: &mut bool,
) -> bool {
    // SAFETY: promised by the caller.
    let (mut mouse, events, bounds) = unsafe {
        let mouse = Mouse {
            held: array(buttons.held),
            edges: array(buttons.edges),
            double_edges: array(buttons.double_edges),
            double_held: array(buttons.double_held),
            last_pressed: array(buttons.last_pressed),
            motion,
        };
        (mouse, slice(events, count), frame.bounds.as_ref().copied())
    };
    let frame = MouseFrame {
        now: frame.now,
        focus_lost: frame.focus_lost,
        look_around: frame.look_around,
        bounds,
        cursor_aspect: frame.cursor_aspect,
        aim_aspect: frame.aim_aspect,
    };
    let outcome = mouse.update(events, settings, cursor, &frame);
    *double_click = outcome.double_click;
    outcome.keyboard_turn
}

#[no_mangle]
pub extern "C" fn prs_cursor_bounds(left: f32, top: f32, right: f32, bottom: f32) -> Bounds {
    Bounds::around_ui(left, top, right, bottom)
}

#[no_mangle]
pub extern "C" fn prs_aspect(width: i32, height: i32) -> f32 {
    mouse::aspect(width, height)
}

/// `prs_gamepad`.
#[repr(C)]
pub struct Pad {
    pov: *mut bool,
    pov_before: *mut bool,
    pov_edges: *mut bool,
    buttons: *mut f32,
    button_edges: *mut bool,
    axes: *mut f32,
    last: *mut i32,
    last_active: *mut UiTime,
    big_last: *mut i32,
    big_last_active: *mut UiTime,
}

impl Pad {
    /// # Safety
    /// As for [`array`], for all pointers.
    unsafe fn view<'a>(&self) -> Gamepad<'a> {
        // SAFETY: promised by the caller.
        unsafe {
            Gamepad {
                pov: array(self.pov),
                pov_before: array(self.pov_before),
                pov_edges: array(self.pov_edges),
                buttons: array(self.buttons),
                button_edges: array(self.button_edges),
                axes: array(self.axes),
                last: array(self.last),
                last_active: array(self.last_active),
                big_last: array(self.big_last),
                big_last_active: array(self.big_last_active),
            }
        }
    }
}

/// `prs_pad_frame`.
#[repr(C)]
pub struct CPadFrame {
    now: UiTime,
    focus_lost: i32,
    reading: *const PadReading,
    synthetic: *const [f32; 2],
    settings: PadSettings,
    enabled: bool,
    camera_effect: bool,
    editor: bool,
}

/// Never freed: there is one, for as long as the game runs.
#[no_mangle]
pub extern "C" fn prs_controller_new() -> Box<Controller> {
    Box::default()
}

/// # Safety
/// The pointers in `pad` must be valid, and `reading` and `synthetic` in `frame` or null.
#[no_mangle]
pub unsafe extern "C" fn prs_controller_update(
    controller: &mut Controller,
    pad: &Pad,
    cursor: &mut Cursor,
    queue: &mut UiQueue,
    frame: &CPadFrame,
) -> PadOutcome {
    // SAFETY: promised by the caller.
    let (mut pad, reading, synthetic) =
        unsafe { (pad.view(), frame.reading.as_ref(), frame.synthetic.as_ref()) };
    let frame = PadFrame {
        now: frame.now,
        reading: reading.copied(),
        synthetic: synthetic.map(|&[x, y]| (x, y)),
        enabled: frame.enabled,
        settings: frame.settings,
        focus_lost: frame.focus_lost,
        camera_effect: frame.camera_effect,
        editor: frame.editor,
    };
    controller.update(&mut pad, cursor, queue, &frame)
}

/// # Safety
/// The pointers in `pad` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_gamepad_disconnect(pad: &Pad) {
    // SAFETY: promised by the caller.
    unsafe { pad.view() }.disconnect();
}

#[no_mangle]
pub extern "C" fn prs_controller_set_engine(controller: &mut Controller, magnitude: f32) {
    controller.rumble.set_engine(magnitude);
}

#[no_mangle]
pub extern "C" fn prs_controller_play(
    controller: &mut Controller,
    begin: f32,
    end: f32,
    seconds: f32,
    now: u32,
) {
    controller.rumble.play(begin, end, seconds, now);
}

#[no_mangle]
pub extern "C" fn prs_controller_motors(
    controller: &Controller,
    now: u32,
    left: &mut u16,
    right: &mut u16,
) {
    (*left, *right) = controller.rumble.motors(now);
}

/// Never freed: there is one, for as long as the game runs.
#[no_mangle]
pub extern "C" fn prs_ui_queue_new() -> Box<UiQueue> {
    Box::default()
}

#[no_mangle]
pub extern "C" fn prs_ui_queue_push_key(queue: &mut UiQueue, key: u32, down: bool) -> bool {
    queue.push_key(key, down)
}

#[no_mangle]
pub extern "C" fn prs_ui_queue_push_action(queue: &mut UiQueue, action: i32, fallback: bool) {
    // DIVERGENCE: C++ would queue a number that is no action, and drop it later.
    if let Some(action) = UiAction::from_number(action) {
        queue.push_intent(Intent { action, fallback });
    }
}

/// # Safety
/// `text` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_ui_queue_push_text(queue: &mut UiQueue, text: *const u8, size: usize) {
    // SAFETY: promised by the caller.
    queue.push_text(unsafe { bytes(text, size) });
}

#[no_mangle]
pub extern "C" fn prs_ui_queue_take_release(queue: &mut UiQueue) -> bool {
    queue.take_release()
}

#[no_mangle]
pub extern "C" fn prs_ui_queue_clear(queue: &mut UiQueue) {
    queue.clear();
}

#[no_mangle]
pub extern "C" fn prs_ui_queue_next_key(queue: &mut UiQueue, key: &mut UiKey) -> bool {
    queue.next_key().map(|next| *key = next).is_some()
}

#[no_mangle]
pub extern "C" fn prs_ui_queue_next_char(queue: &mut UiQueue, code: &mut u32) -> bool {
    queue.next_char().map(|next| *code = next).is_some()
}

#[no_mangle]
pub extern "C" fn prs_ui_queue_next_action(
    queue: &mut UiQueue,
    action: &mut i32,
    fallback: &mut bool,
) -> bool {
    let next = queue.next_intent();
    next.map(|next| (*action, *fallback) = (next.action as i32, next.fallback)).is_some()
}

#[no_mangle]
pub extern "C" fn prs_ui_route(scene: &Scene, action: i32) -> i32 {
    UiAction::from_number(action).map_or(Route::Drop, |action| queue::route(scene, action)) as i32
}

/// Returns 1 if the left mouse button goes down, 0 if it goes up, and otherwise -1.
#[no_mangle]
pub extern "C" fn prs_ui_queue_send(queue: &mut UiQueue, action: i32, pointer: bool) -> i32 {
    let route = if pointer { Route::Pointer } else { Route::World };
    UiAction::from_number(action).and_then(|action| queue.send(action, route)).map_or(-1, i32::from)
}

/// `prs_combo`.
#[repr(C)]
pub struct Combo {
    double_tap_window: f32,
    hold_threshold: f32,
    timer: f32,
    hold_timer: f32,
    state: i32,
    double_tap: bool,
    hold: bool,
}

/// `event`: 0 for a frame of `delta` milliseconds, 1 for a press, 2 for a release, 3 to reset.
#[no_mangle]
pub extern "C" fn prs_combo_event(combo: &mut Combo, event: i32, delta: f32) {
    let mut detector = ComboDetector {
        double_tap_window: combo.double_tap_window,
        hold_threshold: combo.hold_threshold,
        state: match combo.state {
            1 => ComboState::WaitSecondTap,
            2 => ComboState::Holding,
            _ => ComboState::Idle,
        },
        timer: combo.timer,
        hold_timer: combo.hold_timer,
        double_tap: combo.double_tap,
        hold: combo.hold,
    };
    match event {
        0 => detector.update(delta),
        1 => detector.press(),
        2 => detector.release(),
        _ => detector.reset(),
    }
    *combo = Combo {
        double_tap_window: detector.double_tap_window,
        hold_threshold: detector.hold_threshold,
        timer: detector.timer,
        hold_timer: detector.hold_timer,
        state: detector.state as i32,
        double_tap: detector.double_tap,
        hold: detector.hold,
    };
}

/// `kind` is one of `CurveType`.
#[no_mangle]
pub extern "C" fn prs_curve_apply(
    kind: i32,
    dead_zone: f32,
    saturation: f32,
    exponent: f32,
    sensitivity: f32,
    position: f32,
) -> f32 {
    let kind = match kind {
        0 => CurveType::Linear,
        1 => CurveType::Quadratic,
        2 => CurveType::Cubic,
        3 => CurveType::SCurve,
        _ => CurveType::Exponential,
    };
    ResponseCurve { kind, dead_zone, saturation, exponent, sensitivity }.apply(position)
}

#[no_mangle]
pub extern "C" fn prs_rumble_effect_evaluate(effect: &mut RumbleEffect, delta: f32) -> f32 {
    effect.evaluate(delta)
}

/// The motors of `RumbleManager`.
#[no_mangle]
pub extern "C" fn prs_rumble_evaluate(
    engine: f32,
    effect: &mut RumbleEffect,
    delta: f32,
    left: &mut f32,
    right: &mut f32,
) {
    let mut manager = RumbleManager { engine, effect: *effect };
    (*left, *right) = manager.evaluate(delta);
    *effect = manager.effect;
}
