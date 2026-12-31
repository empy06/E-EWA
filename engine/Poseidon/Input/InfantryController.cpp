#include <Poseidon/Input/InfantryController.hpp>
#include <Poseidon/Input/InputSubsystem.hpp>
#if POSEIDON_USE_RUST
#include <Poseidon/Input/RustInput.hpp>
#endif

namespace Poseidon
{

VehicleControls InfantryController::Poll(float deltaT)
{
#if POSEIDON_USE_RUST
    InputSubsystem& input = InputSubsystem::Instance();
    const prs_foot_input lent = {input.GetAction(UAMoveForward),
                                 input.GetAction(UAMoveBack),
                                 input.GetAction(UATurnLeft),
                                 input.GetAction(UATurnRight),
                                 input.GetAction(UAMoveUp),
                                 input.GetAction(UAMoveDown),
                                 input.GetAction(UAMoveLeft),
                                 input.GetAction(UAMoveRight),
                                 input.GetAction(UATurbo),
                                 input.GetAction(UASlow),
                                 input.GetMouseDeltaX(),
                                 input.GetMouseDeltaY(),
                                 input.GetActionToDo(UAFire, false),
                                 input.GetActionToDo(UAToggleWeapons, false),
                                 input.GetActionToDo(UAReloadMagazine, false),
                                 input.GetActionToDo(UAOptics, false),
                                 input.IsLookAroundEnabled()};
    const prs_vehicle_controls controls = prs_foot_controls(&lent);
    return *Rust::Same<const VehicleControls>(&controls);
#else
    auto& input = InputSubsystem::Instance();
    VehicleControls ctrl;

    ctrl.throttle = input.GetAction(UAMoveForward) - input.GetAction(UAMoveBack);
    ctrl.steering = input.GetAction(UATurnRight) - input.GetAction(UATurnLeft);

    ctrl.collective = input.GetAction(UAMoveUp) - input.GetAction(UAMoveDown);

    ctrl.roll = input.GetAction(UAMoveRight) - input.GetAction(UAMoveLeft);

    ctrl.fire = input.GetActionToDo(UAFire, false);
    ctrl.toggleWeapons = input.GetActionToDo(UAToggleWeapons, false);
    ctrl.reloadMagazine = input.GetActionToDo(UAReloadMagazine, false);
    ctrl.optics = input.GetActionToDo(UAOptics, false);

    ctrl.lookX = input.GetMouseDeltaX();
    ctrl.lookY = input.GetMouseDeltaY();
    ctrl.lookAround = input.IsLookAroundEnabled();

    ctrl.turbo = input.GetAction(UATurbo) > 0.0f;
    ctrl.slow = input.GetAction(UASlow) > 0.0f;

    return ctrl;
#endif
}
} // namespace Poseidon
