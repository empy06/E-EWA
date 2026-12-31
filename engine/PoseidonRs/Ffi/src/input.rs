//! C interface of `poseidon-input`; declared in `include/PoseidonRs/Input.h`.
//!
//! The arrays belong to C++. Structs of pointers, such as [`Keys`], lend them to Rust for one
//! call. Structs that have no pointers are the types of `poseidon-input` themselves.

use std::ffi::{c_char, c_void};
use std::mem::size_of;
use std::ptr;

use poseidon_input::activity::{Active, Activity};
use poseidon_input::binding::{Binding, Profile};
use poseidon_input::category::{shown_for_gamepad, shown_for_keyboard, Category, Context};
use poseidon_input::combo::{ComboDetector, ComboState};
use poseidon_input::controller::{Controller, PadFrame, PadOutcome, PadReading};
use poseidon_input::curve::{CurveType, ResponseCurve};
use poseidon_input::gamepad::{self, Gamepad, PadSettings};
use poseidon_input::keyboard::{CheatEntry, KeyEvent, Keyboard};
use poseidon_input::menu::{self, Repeater, UiAction};
use poseidon_input::mouse::{
    self, Bounds, ButtonEvent, Cursor, Motion, Mouse, MouseFrame, Settings,
};
use poseidon_input::pilot::{self, FootInput, VehicleControls};
use poseidon_input::query::{self, Devices, Done, Movement};
use poseidon_input::queue::{self, Intent, Route, UiKey, UiQueue};
use poseidon_input::rumble::{RumbleEffect, RumbleManager};
use poseidon_input::scene::{scene_name, section_name, Scene, Section};
use poseidon_input::viewer::{self, ViewerControls, ViewerInput, ViewerState};
use poseidon_input::{Action, UiTime, ACTIONS};

use crate::{bytes, send, Reply, WriteFn};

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
    assert!(size_of::<Binding>() == 16);
    assert!(size_of::<Movement>() == 48);
    assert!(size_of::<Activity>() == 36);
    assert!(size_of::<Active>() == 6);
    assert!(size_of::<Repeater>() == 32);
    assert!(size_of::<Section>() == 12);
    assert!(size_of::<ViewerInput>() == 28);
    assert!(size_of::<ViewerControls>() == 40);
    assert!(size_of::<ViewerState>() == 92);
    assert!(size_of::<FootInput>() == 56);
    assert!(size_of::<VehicleControls>() == 48);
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

/// `prs_devices`.
#[repr(C)]
pub struct CDevices {
    keys: *mut f32,
    key_edges: *mut bool,
    key_double_edges: *mut bool,
    key_double_held: *mut bool,
    mouse: *mut f32,
    mouse_edges: *mut bool,
    mouse_double_edges: *mut bool,
    mouse_double_held: *mut bool,
    buttons: *mut f32,
    button_edges: *mut bool,
    axes: *mut f32,
    pov: *mut bool,
    pov_edges: *mut bool,
    focus_lost: i32,
    typing_cheat: bool,
}

impl CDevices {
    /// # Safety
    /// As for [`array`], for all pointers.
    unsafe fn view<'a>(&self) -> Devices<'a> {
        // SAFETY: promised by the caller.
        unsafe {
            Devices {
                keys: array(self.keys),
                key_edges: array(self.key_edges),
                key_double_edges: array(self.key_double_edges),
                key_double_held: array(self.key_double_held),
                mouse: array(self.mouse),
                mouse_edges: array(self.mouse_edges),
                mouse_double_edges: array(self.mouse_double_edges),
                mouse_double_held: array(self.mouse_double_held),
                buttons: array(self.buttons),
                button_edges: array(self.button_edges),
                axes: array(self.axes),
                pov: array(self.pov),
                pov_edges: array(self.pov_edges),
                focus_lost: self.focus_lost,
                typing_cheat: self.typing_cheat,
            }
        }
    }
}

/// `prs_bindings`.
#[repr(C)]
pub struct Bindings {
    data: *const Binding,
    count: usize,
}

/// `prs_profile`.
#[repr(C)]
pub struct CProfile {
    actions: [Bindings; ACTIONS],
}

impl Bindings {
    /// # Safety
    /// As for [`slice`].
    unsafe fn view<'a>(&self) -> &'a [Binding] {
        // SAFETY: promised by the caller.
        unsafe { slice(self.data, self.count) }
    }
}

impl CProfile {
    /// # Safety
    /// As for [`slice`], for all lists.
    unsafe fn view<'a>(&self) -> Profile<'a> {
        // SAFETY: promised by the caller.
        Profile(std::array::from_fn(|i| unsafe { self.actions[i].view() }))
    }
}

/// # Safety
/// The pointers in `devices` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_input_key(devices: &CDevices, code: u32, check_focus: bool) -> f32 {
    // SAFETY: promised by the caller.
    unsafe { devices.view() }.key(code, check_focus)
}

/// # Safety
/// The pointers in `devices` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_input_key_edge(
    devices: &CDevices,
    code: u32,
    reset: bool,
    check_focus: bool,
) -> bool {
    // SAFETY: promised by the caller.
    unsafe { devices.view() }.key_edge(code, reset, check_focus)
}

/// # Safety
/// The pointers in `devices` and `bindings` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_input_action(
    devices: &CDevices,
    bindings: Bindings,
    action: i32,
    check_focus: bool,
) -> f32 {
    // SAFETY: promised by the caller.
    let (devices, bindings) = unsafe { (devices.view(), bindings.view()) };
    let action = Action::from_number(action);
    action.map_or(0.0, |action| devices.action(bindings, action, check_focus))
}

/// # Safety
/// The pointers in `devices` and `bindings` must be valid, and `context_done` and `done` point to
/// a flag for each action.
#[no_mangle]
pub unsafe extern "C" fn prs_input_action_edge(
    devices: &CDevices,
    bindings: Bindings,
    action: i32,
    context_done: *mut bool,
    done: *mut bool,
    reset: bool,
    check_focus: bool,
) -> bool {
    // DIVERGENCE: C++ would look for the flags of an unknown action behind the arrays. Here it
    // never happens.
    let Some(action) = Action::from_number(action) else { return false };
    // SAFETY: promised by the caller.
    let (devices, bindings, done) =
        unsafe { (devices.view(), bindings.view(), done_flags(context_done, done, action)) };
    devices.action_edge(bindings, done, reset, check_focus)
}

/// # Safety
/// As for [`array`], with a flag for each action.
unsafe fn done_flags<'a>(context: *mut bool, any: *mut bool, action: Action) -> Done<'a> {
    // SAFETY: promised by the caller.
    let (context, any) = unsafe { (array::<_, ACTIONS>(context), array::<_, ACTIONS>(any)) };
    Done { context: &mut context[action as usize], any: &mut any[action as usize] }
}

/// The value of one of [`Devices`]' functions that take the whole profile, by its number.
///
/// # Safety
/// The pointers in `devices` and `profile` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_input_drive(
    devices: &CDevices,
    profile: &CProfile,
    which: i32,
) -> f32 {
    // SAFETY: promised by the caller.
    let (devices, profile) = unsafe { (devices.view(), profile.view()) };
    match which {
        0 => devices.forward(&profile),
        1 => devices.fast_forward(&profile),
        2 => devices.stick_forward(&profile),
        3 => devices.stick_left(&profile),
        _ => 0.0,
    }
}

/// # Safety
/// The pointers in `devices` and `profile` must be valid, and `context_done` and `done` point to
/// a flag for each action.
#[no_mangle]
pub unsafe extern "C" fn prs_input_movement(
    devices: &CDevices,
    profile: &CProfile,
    context_done: *mut bool,
    done: *mut bool,
    cursor: &mut Cursor,
    movement: &mut Movement,
) {
    // SAFETY: promised by the caller.
    let (devices, profile, toggle) = unsafe {
        let toggle = done_flags(context_done, done, Action::LookAroundToggle);
        (devices.view(), profile.view(), toggle)
    };
    movement.update(&devices, &profile, toggle, cursor);
}

/// # Safety
/// `bindings` and the `PRS_PAD_AXES` elements of `last_active` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_input_on_recent_axis(
    bindings: Bindings,
    last_active: *mut UiTime,
    now: UiTime,
) -> bool {
    // SAFETY: promised by the caller.
    let (bindings, last_active) = unsafe { (bindings.view(), array(last_active)) };
    query::on_recent_axis(bindings, last_active, now)
}

#[no_mangle]
pub extern "C" fn prs_activity_active(activity: &Activity, now: UiTime) -> Active {
    activity.active(now)
}

/// # Safety
/// The pointers in `pad` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_activity_forget(activity: &mut Activity, pad: &Pad, now: UiTime) {
    // SAFETY: promised by the caller.
    let pad = unsafe { pad.view() };
    activity.forget(now, [pad.last_active, pad.big_last_active]);
}

/// # Safety
/// The pointers in `pad` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_gamepad_set_left_stick(
    pad: &Pad,
    x: &mut f32,
    y: &mut f32,
    now: UiTime,
) {
    // SAFETY: promised by the caller.
    (*x, *y) = unsafe { pad.view() }.set_left_stick(*x, *y, now);
}

/// # Safety
/// The pointers in `pad` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_gamepad_take_big_step(pad: &Pad, axis: i32, now: UiTime) -> bool {
    // SAFETY: promised by the caller.
    let pad = unsafe { pad.view() };
    // DIVERGENCE: C++ would look behind the array for an unknown axis. Here it never moves.
    let axis = usize::try_from(axis).ok().and_then(|axis| pad.big_last_active.get_mut(axis));
    axis.is_some_and(|axis| gamepad::take_big_step(axis, now))
}

/// Index of a binding in a list, or -1. Compares only the code if `code_only`.
///
/// # Safety
/// `bindings` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_bindings_find(
    bindings: Bindings,
    binding: &Binding,
    code_only: bool,
) -> i32 {
    // SAFETY: promised by the caller.
    let mut bindings = unsafe { bindings.view() }.iter();
    bindings
        .position(|other| if code_only { other.code == binding.code } else { other == binding })
        .map_or(-1, |i| i as i32)
}

/// Returns the number of the action, or that of UAN. `except_action` can be UAN too, and
/// `except_slot` negative for all slots.
///
/// # Safety
/// The lists in `profile` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_bindings_conflict(
    profile: &CProfile,
    code: i32,
    modifier: i32,
    except_action: i32,
    except_slot: i32,
) -> i32 {
    // SAFETY: promised by the caller.
    let profile = unsafe { profile.view() };
    let except = Action::from_number(except_action)
        .map(|action| (action, usize::try_from(except_slot).ok()));
    let conflict =
        u32::try_from(code).ok().and_then(|code| profile.conflict(code, modifier as u32, except));
    conflict.map_or(ACTIONS as i32, |action| action as i32)
}

/// `prs_action`.
#[repr(C)]
pub struct ActionInfo {
    name: *const c_char,
    is_axis: bool,
    codes: *const u32,
    count: usize,
}

/// All zero for an unknown action.
#[no_mangle]
pub extern "C" fn prs_action_info(action: i32) -> ActionInfo {
    let Some(action) = Action::from_number(action) else {
        return ActionInfo { name: ptr::null(), is_axis: false, codes: ptr::null(), count: 0 };
    };
    let codes = action.codes();
    ActionInfo {
        name: action.name().as_ptr(),
        is_axis: action.is_axis(),
        codes: codes.as_ptr(),
        count: codes.len(),
    }
}

/// Returns -1 for none.
#[no_mangle]
pub extern "C" fn prs_action_default_modifier(action: i32, code: i32) -> i32 {
    let modifier = Action::from_number(action).and_then(|a| a.default_modifier(code as u32));
    modifier.map_or(-1, |modifier| modifier as i32)
}

/// Writes at most `capacity` bindings, and returns how many there are.
///
/// # Safety
/// `bindings` must be writable for `capacity` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_action_defaults(
    action: i32,
    bindings: *mut Binding,
    capacity: usize,
) -> usize {
    let Some(action) = Action::from_number(action) else { return 0 };
    for (i, binding) in action.defaults().take(capacity).enumerate() {
        // SAFETY: `i` is below `capacity`, for which the caller promises that it is writable.
        unsafe { bindings.add(i).write(binding) };
    }
    action.defaults().count()
}

/// The numbers of the actions of a category; like those on foot for an unknown one.
#[no_mangle]
pub extern "C" fn prs_category_actions(category: i32, count: &mut usize) -> *const Action {
    let actions = Category::from_number(category).unwrap_or(Category::OnFoot).actions();
    *count = actions.len();
    actions.as_ptr()
}

/// The numbers of the contexts of a category; like those on foot for an unknown one.
#[no_mangle]
pub extern "C" fn prs_category_contexts(category: i32, count: &mut usize) -> *const Context {
    let contexts = Category::from_number(category).unwrap_or(Category::OnFoot).contexts();
    *count = contexts.len();
    contexts.as_ptr()
}

#[no_mangle]
pub extern "C" fn prs_category_name(category: i32) -> *const c_char {
    Category::from_number(category).map_or(c"", Category::name).as_ptr()
}

#[no_mangle]
pub extern "C" fn prs_action_shown(action: i32, category: i32, gamepad: bool) -> bool {
    let shown = if gamepad { shown_for_gamepad } else { shown_for_keyboard };
    let category = Category::from_number(category);
    !Action::from_number(action).is_some_and(|action| !shown(action, category))
}

/// `prs_ui_dispatch`.
#[repr(C)]
pub struct UiDispatch {
    kind: i32,
    key: u32,
}

/// `layout` is one of `PRS_LAYOUT_...`.
#[no_mangle]
pub extern "C" fn prs_ui_layout_map(layout: i32, action: i32) -> UiDispatch {
    let map = match layout {
        0 => menu::in_menu,
        1 => menu::in_editor,
        _ => menu::in_game,
    };
    let dispatch = UiAction::from_number(action).map_or(menu::Dispatch::None, map);
    let (kind, key) = dispatch.number();
    UiDispatch { kind, key }
}

#[no_mangle]
pub extern "C" fn prs_ui_repeater_emit(
    repeater: &mut Repeater,
    action: i32,
    pressed: bool,
    now: UiTime,
) -> bool {
    UiAction::from_number(action).is_some_and(|action| repeater.emit(action, pressed, now))
}

#[no_mangle]
pub extern "C" fn prs_ui_repeater_reset(repeater: &mut Repeater, action: i32) {
    if let Some(action) = UiAction::from_number(action) {
        repeater.reset_one(action);
    }
}

#[no_mangle]
pub extern "C" fn prs_ui_repeater_reset_all(repeater: &mut Repeater) {
    repeater.reset();
}

/// Without capabilities for a kind that has none of its own.
#[no_mangle]
pub extern "C" fn prs_section_new(kind: i32, owner: i32) -> Section {
    Section::new(kind, owner).unwrap_or(Section { kind, capabilities: 0, owner })
}

/// The menu for a kind without a scene of its own.
#[no_mangle]
pub extern "C" fn prs_scene_new(kind: i32, owner: i32) -> Scene {
    Scene::new(kind, owner).unwrap_or_else(Scene::menu)
}

#[no_mangle]
pub extern "C" fn prs_scene_accepts(scene: &Scene, action: i32) -> bool {
    UiAction::from_number(action).is_some_and(|action| scene.accepts(action))
}

/// # Safety
/// `write` must be callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_scene_prompts(scene: &Scene, write: WriteFn, context: *mut c_void) {
    // SAFETY: promised by the caller.
    unsafe { send(scene.prompts().as_bytes(), write, context) };
}

#[no_mangle]
pub extern "C" fn prs_scene_name(kind: i32) -> *const c_char {
    scene_name(kind).as_ptr()
}

#[no_mangle]
pub extern "C" fn prs_section_name(kind: i32) -> *const c_char {
    section_name(kind).as_ptr()
}

#[no_mangle]
pub extern "C" fn prs_viewer_poll(input: &ViewerInput, help_held: &mut bool) -> ViewerControls {
    viewer::poll(input, help_held)
}

#[no_mangle]
pub extern "C" fn prs_viewer_apply(
    state: &mut ViewerState,
    controls: &ViewerControls,
    delta: f32,
    default_speed: f32,
) {
    state.apply(controls, delta, default_speed);
}

#[no_mangle]
pub extern "C" fn prs_foot_controls(input: &FootInput) -> VehicleControls {
    pilot::on_foot(input)
}
