//! Controls of the player. Replaces `Input/InfantryController.cpp`; `Input/PilotController.hpp`
//! has no code of its own besides the [response curves](crate::curve).

/// What the bindings of the actions with these names answer in a frame, and the mouse.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct FootInput {
    pub forward: f32,
    pub back: f32,
    pub turn_left: f32,
    pub turn_right: f32,
    pub up: f32,
    pub down: f32,
    pub left: f32,
    pub right: f32,
    pub turbo: f32,
    pub slow: f32,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub fire: bool,
    pub toggle_weapons: bool,
    pub reload_magazine: bool,
    pub optics: bool,
    pub look_around: bool,
}

/// `VehicleControls`: mostly from -1 to 1.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct VehicleControls {
    pub throttle: f32,
    pub steering: f32,
    /// Of the right track.
    pub steering_right: f32,
    pub pitch: f32,
    pub roll: f32,
    pub yaw: f32,
    pub collective: f32,
    pub fire: bool,
    pub toggle_weapons: bool,
    pub reload_magazine: bool,
    pub lock_target: bool,
    pub headlights: bool,
    pub optics: bool,
    pub look_x: f32,
    pub look_y: f32,
    pub look_around: bool,
    pub turbo: bool,
    pub slow: bool,
}

/// `InfantryController::Poll`.
pub fn on_foot(input: &FootInput) -> VehicleControls {
    VehicleControls {
        throttle: input.forward - input.back,
        steering: input.turn_right - input.turn_left,
        collective: input.up - input.down,
        roll: input.right - input.left,
        fire: input.fire,
        toggle_weapons: input.toggle_weapons,
        reload_magazine: input.reload_magazine,
        optics: input.optics,
        look_x: input.mouse_x,
        look_y: input.mouse_y,
        look_around: input.look_around,
        turbo: input.turbo > 0.0,
        slow: input.slow > 0.0,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walking() {
        let input = FootInput { forward: 1.0, back: 0.25, left: 1.0, slow: 0.5, ..<_>::default() };
        let controls = on_foot(&input);
        assert_eq!((controls.throttle, controls.roll), (0.75, -1.0));
        assert!(controls.slow && !controls.turbo && !controls.fire);
    }
}
