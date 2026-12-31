#include "Oracle.hpp"
#include "input_script.hpp"

#include <Poseidon/Foundation/PoseidonPCH.hpp>
#include <Poseidon/Core/Global.hpp>
#include <Poseidon/Input/InfantryController.hpp>
#include <Poseidon/Input/InputSubsystem.hpp>
#include <Poseidon/Input/KeyInput.hpp>
#include <Poseidon/Input/UserActionDesc.hpp>

#include <vector>

namespace Poseidon
{
extern Input GInput;
}

using namespace Poseidon;

static constexpr int CONTEXTS = static_cast<int>(InputContext::Count);

// Often one of a few, so that bindings and what is held have something in common.
static int ReadKey(Oracle::Script& script)
{
    static const int keys[] = {0, 26, 22, 225};
    return script.Below(8) ? keys[script.Below(4)] : script.Short() & 511;
}

static uint32_t ReadCode(Oracle::Script& script)
{
    static const uint32_t codes[] = {26, 26, 22, 225, 0x801a, 0x10000, 0x20003, 0x30001, 0x40000};
    if (script.Below(4) != 0)
        return codes[script.Below(9)];
    const int device = script.Below(6);
    const int choice = script.Byte();
    uint32_t value;
    if (device == 2)
        value = script.Below(12); // C++ does not check these
    else if (choice % 16 == 0)
        value = script.Short() & 0x7fff;
    else
        value = device == 0 ? ReadKey(script) : script.Below(8);
    return value | device << 16 | (choice & 0x60 ? 0 : 0x8000) | (choice == 0xff ? 0x01000000 : 0);
}

static InputBinding ReadBinding(Oracle::Script& script)
{
    InputBinding binding{InputCode(ReadCode(script))};
    if (script.Below(3) == 0)
        binding.modifier = InputCode(ReadCode(script));
    if (script.Below(4) == 0)
        binding.mode = static_cast<ActivationMode>(script.Below(3));
    const int scale = script.Below(4);
    binding.scale = scale == 0 ? script.Unit() : scale == 1 ? -1.0f : 1.0f;
    return binding;
}

static UserAction ReadAction(Oracle::Script& script)
{
    static const UserAction actions[] = {UAMoveForward,      UATurbo,    UAFire,       UALookAround,
                                         UALookAroundToggle, UAAxisDive, UACheatEntry, UAMoveBack};
    return script.Below(4) ? actions[script.Below(8)] : UserAction(script.Below(UAN));
}

static void DumpTimes(Oracle::Dump& out)
{
    const Foundation::UITime times[] = {GInput.keyboard.moveLastActive, GInput.keyboard.cursorLastActive,
                                        GInput.keyboard.turnLastActive, GInput.keyboard.thrustLastActive,
                                        GInput.mouse.cursorLastActive,  GInput.mouse.turnLastActive,
                                        GInput.gamepad.moveLastActive,  GInput.gamepad.thrustLastActive};
    for (const Foundation::UITime& time : times)
        out.Int(" time", time.toInt());
    for (int i = 0; i < N_JOYSTICK_AXES; i++)
    {
        out.Int(" axis time", GInput.gamepad.jAxisLastActive[i].toInt());
        out.Int(" axis big time", GInput.gamepad.jAxisBigLastActive[i].toInt());
        out.Int(" axis big last", GInput.gamepad.jAxisBigLast[i]);
    }
    out.Floats("axes", GInput.gamepad.stickAxis, N_JOYSTICK_AXES);
}

ORACLE_OP(input_actions)
{
    Oracle::Script script(in.data);
    InputSubsystem& input = InputSubsystem::Instance();
    int now = script.Int() & 0x3fffffff;
    while (!script.Done())
    {
        Glob.uiTime = Foundation::UITime(now);
        switch (script.Below(27))
        {
            case 0:
            case 1:
            case 2:
            {
                const int key = ReadKey(script);
                const int flags = script.Byte();
                GInput.keyboard.keys[key] = flags & 1 ? script.Unit() : 0.0f;
                GInput.keyboard.keysToDo[key] = flags & 2;
                GInput.keyboard.keysDoubleTapToDo[key] = flags & 4;
                GInput.keyboard.keysDoubleTapActive[key] = flags & 8;
                continue;
            }
            case 3:
            {
                const int button = script.Flag() ? 0 : script.Below(N_MOUSE_BUTTONS);
                const int flags = script.Byte();
                GInput.mouse.buttons[button] = flags & 1;
                GInput.mouse.buttonsToDo[button] = flags & 2;
                GInput.mouse.buttonsDoubleToDo[button] = flags & 4;
                GInput.mouse.buttonsDoubleActive[button] = flags & 8;
                continue;
            }
            case 4:
            {
                const int button = script.Flag() ? 3 * script.Below(2) : script.Below(N_JOYSTICK_BUTTONS);
                const int flags = script.Byte();
                GInput.gamepad.stickButtons[button] = flags & 1;
                GInput.gamepad.stickButtonsToDo[button] = flags & 2;
                GInput.gamepad.stickPov[button & 7] = flags & 4;
                GInput.gamepad.stickPovToDo[button & 7] = flags & 8;
                continue;
            }
            case 5:
            {
                const int axis = script.Flag() ? 1 : script.Below(N_JOYSTICK_AXES);
                GInput.gamepad.stickAxis[axis] = script.Unit() / 2;
                continue;
            }
            case 6:
                GInput.gameFocusLost = script.Below(4) - 2;
                GInput.keyboard.awaitCheat = script.Below(8) == 0;
                GInput.gamepad.enabled = script.Below(4) != 0;
                continue;
            case 7:
            case 8:
            case 9:
            case 10:
            case 11:
            {
                const InputContext context =
                    script.Below(4) ? input.GetContext() : static_cast<InputContext>(script.Below(CONTEXTS));
                const UserAction action = ReadAction(script);
                if (script.Below(16) == 0)
                    input.GetProfile(context).ClearBindings(action);
                input.GetProfile(context).Bind(action, ReadBinding(script));
                continue;
            }
            case 12:
                input.SetContext(static_cast<InputContext>(script.Below(3)));
                continue;
            case 13:
            {
                const InputContext context = static_cast<InputContext>(script.Below(3));
                const UserAction action = ReadAction(script);
                out.Float("action", input.GetAction(context, action, script.Flag()));
                out.Float("action in context", input.GetAction(action, script.Flag()));
                continue;
            }
            case 14:
            case 15:
            {
                const UserAction action = ReadAction(script);
                const bool reset = script.Flag();
                out.Int("action to do", input.GetActionToDo(action, reset, script.Flag()));
                out.Int("done", GInput.actionDone[action]);
                continue;
            }
            case 16:
            {
                const int code = ReadCode(script);
                out.Float("key", input.GetKey(code, script.Flag()));
                const bool reset = script.Flag();
                out.Int("key to do", input.GetKeyToDo(code, reset, script.Flag()));
                const int key = InputBindingValue(code) & 511;
                out.Int("edge", GInput.keyboard.keysToDo[key]);
                out.Int("double edge", GInput.keyboard.keysDoubleTapToDo[key]);
                continue;
            }
            case 17:
            case 18:
            {
                GInput.cursor.aimDeltaX = script.Unit();
                GInput.cursor.cursorX = script.Unit();
                if (script.Below(4) == 0)
                    input.ResetLookAroundToggle();
                input.Update();
                const float moves[] = {input.GetMoveForward(), input.GetMoveFastForward(), input.GetMoveSlowForward(),
                                       input.GetMoveBack(),    input.GetMoveLeft(),        input.GetMoveRight(),
                                       input.GetMoveUp(),      input.GetMoveDown(),        input.GetTurnLeft(),
                                       input.GetTurnRight()};
                out.Floats("moves", moves, 10);
                const float shown[] = {GInput.keyMoveForward, GInput.keyMoveFastForward, GInput.keyMoveSlowForward,
                                       GInput.keyMoveBack,    GInput.keyMoveLeft,        GInput.keyMoveRight,
                                       GInput.keyMoveUp,      GInput.keyMoveDown,        GInput.keyTurnLeft,
                                       GInput.keyTurnRight};
                out.Floats("moves in GInput", shown, 10);
                out.Int("fire",
                        input.IsFiring() | input.IsFirePressed() << 1 | GInput.fire << 2 | GInput.fireToDo << 3);
                out.Int("look around", input.IsLookAroundEnabled() | input.IsLookAroundToggled() << 1 |
                                           input.FreelookChanged() << 2 | GInput.lookAroundEnabled << 3 |
                                           GInput.lookAroundToggleEnabled << 4);
                out.Int("cheat entry", GInput.keyboard.cheatEntryTrigger);
                const float cursor[] = {GInput.cursor.aimDeltaX, GInput.cursor.cursorX};
                out.Floats("cursor", cursor, 2);
                std::string done;
                for (bool flag : GInput.actionDone)
                    done += flag ? '1' : '0';
                out.Text("done", done);
                continue;
            }
            case 19:
                switch (script.Below(8))
                {
                    case 0:
                        input.MarkKeyboardMoveActive();
                        break;
                    case 1:
                        input.MarkKeyboardTurnActive();
                        break;
                    case 2:
                        input.MarkKeyboardCursorActive();
                        break;
                    case 3:
                        input.MarkKeyboardThrustActive();
                        break;
                    case 4:
                        input.MarkJoystickMoveActive();
                        break;
                    case 5:
                        input.MarkJoystickThrustActive();
                        break;
                    case 6:
                        GInput.mouse.cursorLastActive = Glob.uiTime;
                        break;
                    default:
                        GInput.mouse.turnLastActive = Glob.uiTime;
                }
                break;
            case 20:
                out.Int("mouse turn", input.IsMouseTurnActive());
                out.Int("mouse cursor", input.IsMouseCursorActive());
                out.Int("joystick", input.IsJoystickActive());
                out.Int("joystick thrust", input.IsJoystickThrustActive());
                out.Int("keyboard cursor", input.IsKeyboardCursorMoreRecent());
                out.Int("mouse cursor recently", input.IsMouseCursorRecentlyActive());
                continue;
            case 21:
                if (script.Below(4) == 0)
                    input.ForgetKeys();
                break;
            case 22:
            {
                const InputContext context = static_cast<InputContext>(script.Below(3));
                const float sticks[] = {input.GetStickForward(),       input.GetStickLeft(),
                                        input.GetStickThrust(),        input.GetStickRudder(),
                                        input.GetMoveForward(context), input.GetMoveFastForward(context)};
                out.Floats("sticks", sticks, 6);
                continue;
            }
            case 23:
            {
                const float x = script.Number();
                input.SetSyntheticLeftStick(x, script.Number());
                float stick[2];
                out.Int("has stick", input.GetSyntheticLeftStick(stick[0], stick[1]));
                out.Floats("stick", stick, 2);
                break;
            }
            case 24:
            {
                const int axis = script.Flag() ? 1 : script.Below(N_JOYSTICK_AXES);
                if (script.Flag())
                    GInput.gamepad.jAxisLastActive[axis] = Foundation::UITime(now - script.Passed());
                if (script.Flag())
                    GInput.gamepad.jAxisBigLastActive[axis] = Foundation::UITime(now - script.Passed());
                out.Int("big step", input.ConsumeAxisBigActive(axis));
                out.Int("recent axis", input.IsActionBoundToRecentAxis(ReadAction(script)));
                break;
            }
            case 25:
            {
                GInput.mouse.deltaX = script.Unit();
                GInput.mouse.deltaY = script.Unit();
                const VehicleControls controls = InfantryController().Poll(0.1f);
                const float values[] = {controls.throttle,   controls.steering, controls.steeringR,
                                        controls.pitch,      controls.roll,     controls.yaw,
                                        controls.collective, controls.lookX,    controls.lookY};
                out.Floats("on foot", values, 9);
                out.Int("on foot, actions", controls.fire | controls.toggleWeapons << 1 | controls.reloadMagazine << 2 |
                                                controls.lockTarget << 3 | controls.headlights << 4 |
                                                controls.optics << 5 | controls.lookAround << 6 | controls.turbo << 7 |
                                                controls.slow << 8);
                continue;
            }
            default:
                now += script.Passed();
                continue;
        }
        DumpTimes(out);
    }
}

static void DumpBindings(Oracle::Dump& out, const InputProfile& profile, UserAction action)
{
    std::vector<InputCode> codes = profile.GetBindings(action);
    out.Int("bindings", profile.BindingCount(action));
    for (size_t i = 0; i < codes.size(); i++)
    {
        const InputBinding& binding = profile.GetBindingEntries(action)[i];
        out.Int(" code", codes[i].toLegacy());
        out.Int(" same code", binding.code.toLegacy());
        out.Int(" modifier", binding.modifier.toLegacy());
        out.Int(" mode", static_cast<int>(binding.mode));
        out.Float(" scale", binding.scale);
    }
}

// Also of numbers that are nothing.
static void DumpTables(Oracle::Dump& out)
{
    for (int i = -1; i < 7; i++)
    {
        const ControlsCategory category = static_cast<ControlsCategory>(i);
        out.Text("category", GetControlsCategoryName(category));
        out.Int("actions", GetControlsCategoryActionCount(category));
        for (const UserAction* action = GetControlsCategoryActions(category); *action != UAN; action++)
            out.Int(" action", *action);
        for (int action = 0; action < UAN + 2; action++)
        {
            out.Int(" flags", IsActionInControlsCategory(UserAction(action), category) |
                                  IsActionVisibleOnKeyboard(UserAction(action), category) << 1 |
                                  IsActionVisibleOnGamepad(UserAction(action), category) << 2);
        }
    }
    const UserActionDesc* descs = InputSubsystem::GetUserActionDesc();
    for (int i = 0; i < UAN; i++)
    {
        out.Text("action", descs[i].name);
        out.Int(" axis", descs[i].axis);
        for (int j = 0; j < descs[i].keys.Size(); j++)
        {
            out.Int(" key", descs[i].keys[j]);
            out.Int(" modifier", DefaultModifierForDefaultKey(UserAction(i), descs[i].keys[j]));
        }
    }
}

ORACLE_OP(input_bindings)
{
    Oracle::Script script(in.data);
    if (script.Below(4) == 0)
        DumpTables(out);
    InputSubsystem& input = InputSubsystem::Instance();
    while (!script.Done())
    {
        InputProfile& profile = input.GetProfile(input.GetContext());
        const UserAction action = UserAction(script.Below(8) ? script.Below(3) : script.Below(UAN));
        switch (script.Below(16))
        {
            case 0:
            case 1:
            case 2:
            case 3:
                profile.Bind(action, ReadBinding(script));
                break;
            case 4:
                profile.Bind(action, InputCode(ReadCode(script)));
                break;
            case 5:
                profile.Unbind(action, ReadBinding(script));
                break;
            case 6:
                profile.Unbind(action, InputCode(ReadCode(script)));
                break;
            case 7:
                out.Int("has binding", profile.HasBinding(action, ReadBinding(script)));
                continue;
            case 8:
                out.Int("has code", profile.HasBinding(action, InputCode(ReadCode(script))));
                continue;
            case 9:
                if (script.Below(4) == 0)
                    profile.ClearBindings(action);
                if (script.Below(8) == 0)
                    profile.ClearAll();
                break;
            case 10:
                if (script.Below(4) != 0)
                    break;
                profile.LoadDefaults();
                for (int i = 0; i < UAN; i++)
                    DumpBindings(out, profile, UserAction(i));
                break;
            case 11:
            {
                int keys[3];
                for (int& key : keys)
                    key = script.Flag() ? ReadCode(script) : 0;
                profile.SetBindingsFromLegacy(action, keys, 3);
                break;
            }
            case 12:
            case 13:
            {
                const int code = script.Below(16) ? ReadCode(script) : -1;
                const UserAction except = UserAction(script.Flag() ? action : UserAction(UAN));
                const int slot = script.Below(4) - 1;
                const int modifier = script.Flag() ? ReadCode(script) : -1;
                out.Int("conflict", input.FindBindingConflict(code, except, slot, modifier));
                continue;
            }
            case 14:
                input.SetContext(static_cast<InputContext>(script.Below(CONTEXTS)));
                continue;
            default:
                if (script.Below(4) != 0)
                    break;
                input.ResetCategoryDefaults(static_cast<ControlsCategory>(script.Below(8) - 1));
                for (int context = 0; context < CONTEXTS; context++)
                    for (int i = 0; i < UAN; i++)
                        DumpBindings(out, input.GetProfile(static_cast<InputContext>(context)), UserAction(i));
        }
        DumpBindings(out, profile, action);
    }
}
