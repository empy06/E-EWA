#pragma once

#if POSEIDON_USE_RUST

// How the input code in C++ lends its state to PoseidonRs/Input.h.

#include <PoseidonRs/Bridge.hpp>
#include <PoseidonRs/Input.h>

#include <Poseidon/Input/ControllerUiScene.hpp>
#include <Poseidon/Input/GamepadState.hpp>
#include <Poseidon/Input/InputProfile.hpp>
#include <Poseidon/Input/MouseState.hpp>

namespace Poseidon::Rust
{

// The Rust side checks the same numbers.
static_assert(sizeof(prs_key_event) == 12 && sizeof(prs_button_event) == 8);
static_assert(sizeof(prs_motion) == 48 && sizeof(prs_mouse_settings) == 48);
static_assert(sizeof(prs_cursor) == 20 && sizeof(prs_bounds) == 16);
static_assert(sizeof(prs_pad_settings) == 16 && sizeof(prs_pad_reading) == 28 && sizeof(prs_pad_outcome) == 3);
static_assert(sizeof(prs_rumble_effect) == 20 && sizeof(prs_scene) == 24 && sizeof(prs_ui_key) == 8);
static_assert(sizeof(prs_binding) == 16 && sizeof(prs_movement) == 48);
static_assert(sizeof(prs_activity) == 36 && sizeof(prs_active) == 6);
static_assert(sizeof(prs_ui_repeater) == 32 && sizeof(prs_section) == 12);
static_assert(sizeof(prs_viewer_input) == 28 && sizeof(prs_viewer_controls) == 40 && sizeof(prs_viewer_state) == 92);
static_assert(sizeof(prs_foot_input) == 56 && sizeof(prs_vehicle_controls) == 48);
static_assert(UAN == PRS_ACTIONS && sizeof(UserAction) == sizeof(int32_t));

// The same values under another name.
template <class To, class From>
To* Same(From* from)
{
    static_assert(sizeof(To) == sizeof(From) && alignof(To) == alignof(From));
    static_assert(std::is_standard_layout_v<From>);
    return reinterpret_cast<To*>(from);
}

inline prs_cursor* Cursor(MouseState::CursorAccum& cursor)
{
    return Same<prs_cursor>(&cursor);
}

inline int32_t* Times(Foundation::UITime (&times)[N_JOYSTICK_AXES])
{
    static_assert(N_JOYSTICK_AXES == PRS_PAD_AXES);
    return Same<int32_t>(&times[0]);
}

inline prs_gamepad Lend(GamepadState& pad)
{
    static_assert(N_JOYSTICK_POV == PRS_PAD_POV && N_JOYSTICK_BUTTONS == PRS_PAD_BUTTONS);
    return {
        pad.stickPov,  pad.stickPovOld, pad.stickPovToDo,           pad.stickButtons, pad.stickButtonsToDo,
        pad.stickAxis, pad.jAxisLast,   Times(pad.jAxisLastActive), pad.jAxisBigLast, Times(pad.jAxisBigLastActive)};
}

inline prs_scene Lend(const ControllerUiScene& scene)
{
    return {static_cast<int32_t>(scene.kind), static_cast<int32_t>(scene.activeSection.kind),
            scene.activeSection.capabilities, scene.activeSection.ownerIdc,
            scene.sceneCapabilities,          scene.menuFallbackAllowed,
            scene.consumesLeftStick,          scene.consumesRightStick,
            scene.consumesConfirmAsPointer};
}

inline prs_bindings Lend(const std::vector<InputBinding>& bindings)
{
    return {Same<const prs_binding>(bindings.data()), bindings.size()};
}

// For keyboard and mouse.
inline std::vector<InputBinding> DefaultBindings(UserAction action)
{
    std::vector<InputBinding> bindings(prs_action_defaults(action, nullptr, 0));
    prs_action_defaults(action, Same<prs_binding>(bindings.data()), bindings.size());
    return bindings;
}

} // namespace Poseidon::Rust

#endif
