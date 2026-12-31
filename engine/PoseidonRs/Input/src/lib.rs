//! Input: keyboard, mouse and gamepad state, bindings and actions.
//! See `engine/PoseidonRs/STEP3.md`.
//!
//! The state of the devices belongs to C++ for now, where other parts of the engine read it
//! directly. The types with a lifetime here ([`Keyboard`], [`Mouse`], [`Gamepad`]) borrow it for
//! one call. Calls to SDL and to the world stay in C++, which passes in what they answered.

pub mod action;
pub mod activity;
pub mod binding;
pub mod category;
pub mod combo;
pub mod controller;
pub mod curve;
pub mod gamepad;
pub mod keyboard;
pub mod menu;
pub mod mouse;
pub mod pilot;
pub mod query;
pub mod queue;
pub mod rumble;
pub mod scene;
pub mod time;
pub mod viewer;

pub use action::{Action, ACTIONS};
pub use gamepad::Gamepad;
pub use keyboard::Keyboard;
pub use mouse::Mouse;
pub use time::UiTime;

/// `saturate` of the engine: unlike `f32::clamp`, it allows bounds in the wrong order.
fn saturate(value: f32, min: f32, max: f32) -> f32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}
