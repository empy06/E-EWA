#include "Oracle.hpp"
#include "input_script.hpp"

#include <Poseidon/Foundation/PoseidonPCH.hpp>
#include <Poseidon/Foundation/Strings/RString.hpp>
#include <Poseidon/Input/ComboDetector.hpp>
#include <Poseidon/Input/MouseState.hpp>
#include <Poseidon/Input/ResponseCurve.hpp>
#include <Poseidon/Input/RumbleManager.hpp>

#include <vector>

// The names of keys come from the string table; here they are made up. All that the file defines
// is defined here instead, so that the linker leaves out the one in the engine.
namespace Poseidon
{
static RString NameForTest(int key)
{
    static const char* const names[8] = {"", "Space", "C", "ra", "SH", "FREEZE", "\xc4", "campaign"};
    return names[key & 7];
}
} // namespace Poseidon
#define GetKeyName NameForTest
#include <Poseidon/Input/KeyboardState.cpp>
#undef GetKeyName

using namespace Poseidon;

static void DumpKeyboard(Oracle::Dump& out, const KeyboardState& keyboard)
{
    for (int i = 0; i < SDL_SCANCODE_COUNT; i++)
    {
        const int flags =
            keyboard.keysToDo[i] | keyboard.keysDoubleTapToDo[i] << 1 | keyboard.keysDoubleTapActive[i] << 2;
        if (!keyboard.keyPressed[i] && !keyboard.keyLastPressed[i] && keyboard.keys[i] == 0 && !flags)
            continue;
        out.Int("key", i);
        out.Int(" pressed", keyboard.keyPressed[i]);
        out.Int(" last pressed", keyboard.keyLastPressed[i]);
        out.Float(" held", keyboard.keys[i]);
        out.Int(" flags", flags);
    }
    out.Int("cheat", keyboard.cheatActive);
    out.Int("waiting", keyboard.awaitCheat);
    out.Text("typed", (const char*)keyboard.cheatInProgress);
}

ORACLE_OP(input_keyboard)
{
    Oracle::Script script(in.data);
    KeyboardState keyboard;
    DWORD now = script.Int();
    while (!script.Done())
    {
        switch (script.Below(13))
        {
            case 0:
            case 1:
            case 2:
            case 3:
            {
                // Half of them are few keys, so that some are tapped twice.
                const int key = script.Below(8) ? script.Below(script.Flag() ? 4 : 48) : script.Int();
                const bool down = script.Below(3) != 0;
                const int offset = script.Byte();
                keyboard.BufferKeyEvent(key, down, now + (offset < 128 ? 0 : offset - 192));
                continue;
            }
            case 8:
            {
                const int key = script.Below(4);
                keyboard.BufferKeyEvent(key, true, now);
                keyboard.BufferKeyEvent(key, false, now + 1);
                keyboard.BufferKeyEvent(key, true, now + script.Passed());
                continue;
            }
            case 4:
                keyboard.cheatEntryTrigger = script.Flag();
                continue;
            case 5:
            { // The start of a cheat, with all keys released.
                static const char* const texts[] = {"CAMPAIGN",      "topography", "ENDMISSION", "SAVEGAME",
                                                    "IWILLBETHEONE", "CRASH",      "FREEZE",     "CAMP9IGN"};
                const char* text = texts[script.Below(8)];
                for (int i = script.Below(16); i > 0 && *text; i--, text++)
                {
                    const int key = *text == '9' ? SDL_SCANCODE_9 : SDL_SCANCODE_A + (*text & 31) - 1;
                    keyboard.BufferKeyEvent(key, true, now);
                    keyboard.BufferKeyEvent(key, false, now + 1);
                }
                continue;
            }
            case 6:
                if (script.Below(8) == 0)
                    keyboard.ForgetKeys();
                break;
            case 7:
                if (script.Below(8) == 0)
                    keyboard.DiscardBuffered();
                keyboard.CheatServed();
                continue;
            default:
            {
                const DWORD delta = script.Below(16) ? script.Passed() : script.Int();
                now += script.Below(8) ? delta : script.Byte();
                keyboard.Update(now, delta, script.Below(16) != 0);
            }
        }
        out.Int("now", now);
        DumpKeyboard(out, keyboard);
    }
}

static void DumpMouse(Oracle::Dump& out, const MouseState& mouse, const MouseState::CursorAccum& cursor)
{
    out.Floats("held", mouse.buttons, N_MOUSE_BUTTONS);
    for (int i = 0; i < N_MOUSE_BUTTONS; i++)
        out.Int(" flags", mouse.buttonsToDo[i] | mouse.buttonsDoubleToDo[i] << 1 | mouse.buttonsDoubleActive[i] << 2);
    const float delta[] = {mouse.deltaX, mouse.deltaY, mouse.deltaZ, mouse.rawDeltaX, mouse.rawDeltaY};
    out.Floats("delta", delta, 5);
    out.Int("left, right, middle", mouse.left | mouse.right << 1 | mouse.middle << 2 | mouse.leftToDo << 3 |
                                       mouse.rightToDo << 4 | mouse.middleToDo << 5 | mouse.doubleClickToDo << 6);
    out.Int("cursor active", mouse.cursorLastActive.toInt());
    out.Int("turn active", mouse.turnLastActive.toInt());
    const float accum[] = {cursor.cursorX, cursor.cursorY, cursor.aimDeltaX, cursor.aimDeltaY, cursor.aimDeltaZ};
    out.Floats("cursor", accum, 5);
}

ORACLE_OP(input_mouse)
{
    Oracle::Script script(in.data);
    MouseState mouse;
    MouseState::CursorAccum cursor;
    int now = script.Int() & 0x3fffffff;
    while (!script.Done())
    {
        switch (script.Below(12))
        {
            case 0:
            case 1:
                mouse.BufferButton(script.Below(8) ? script.Below(4) : script.Int(), script.Flag());
                continue;
            case 2:
            case 3:
            {
                const float dx = script.Number() * 100.0f;
                mouse.BufferMotion(dx, script.Number() * 100.0f);
                continue;
            }
            case 4:
                mouse.BufferWheel(script.Number());
                continue;
            case 5:
                mouse.sensitivityX = script.Number();
                mouse.sensitivityY = script.Number();
                mouse.reverseY = script.Flag();
                mouse.buttonsReversed = script.Flag();
                continue;
            case 6:
            {
                MouseTuning& tuning = mouse.tuning;
                tuning.baseScale = script.Number();
                tuning.dpiNormalize = script.Flag();
                tuning.mouseDpi = script.Below(4) ? script.Byte() * 20 : script.Int();
                tuning.referenceDpi = script.Below(4) ? script.Byte() * 20 : script.Int();
                tuning.smoothing = script.Flag() ? script.Unit() : 0.0f;
                tuning.acceleration = script.Flag();
                tuning.accelExponent = script.Number();
                tuning.menuCursorScale = script.Number();
                tuning.extendedRange = script.Flag();
                out.Float("dpi factor", tuning.DpiFactor());
                out.Float("least sensitivity", tuning.SensMin());
                out.Float("most sensitivity", tuning.SensMax());
                if (script.Below(4) != 0)
                    out.Int("normalized", tuning.Normalize());
                const float values[] = {tuning.baseScale, tuning.smoothing, tuning.accelExponent,
                                        tuning.menuCursorScale};
                out.Floats("tuning", values, 4);
                out.Int("mouse dpi", tuning.mouseDpi);
                out.Int("reference dpi", tuning.referenceDpi);
                continue;
            }
            case 7:
                if (script.Flag())
                    mouse.DiscardBuffered();
                else
                    mouse.FlushAndReset();
                break;
            default:
            {
                now += script.Passed();
                const int focus = script.Below(4) ? 0 : script.Below(5) - 2;
                const bool look = script.Below(4) == 0;
                MouseState::CursorClamp clamp;
                const bool clamped = script.Flag();
                if (clamped)
                {
                    clamp.minX = -script.Unit();
                    clamp.maxX = script.Unit();
                    clamp.minY = -script.Unit();
                    clamp.maxY = script.Unit();
                }
                const float cursorAspect = script.Below(4) ? 1.5f : script.Number();
                const float aimAspect = script.Below(4) ? 2.5f : script.Number();
                out.Int("keyboard turn", mouse.Update(cursor, focus, look, Foundation::UITime(now),
                                                      clamped ? &clamp : nullptr, cursorAspect, aimAspect));
            }
        }
        DumpMouse(out, mouse, cursor);
    }
}

// The parts that only the unit tests use.
ORACLE_OP(input_small)
{
    Oracle::Script script(in.data);
    ComboDetector combo;
    RumbleManager rumble;
    while (!script.Done())
    {
        switch (script.Below(10))
        {
            case 0:
                combo.OnPress();
                break;
            case 1:
                combo.OnRelease();
                break;
            case 2:
                if (script.Below(4) == 0)
                    combo.Reset();
                break;
            case 3:
                combo.doubleTapWindowMs = script.Byte() * 2.0f;
                combo.holdThresholdMs = script.Byte() * 2.0f;
                break;
            case 4:
            case 5:
                combo.Update(script.Below(8) ? script.Byte() : script.Number());
                break;
            case 6:
            {
                ResponseCurve curve;
                curve.type = static_cast<CurveType>(script.Below(5));
                curve.deadzone = script.Unit() / 4;
                curve.saturation = script.Unit() / 4;
                curve.exponent = script.Number();
                curve.sensitivity = script.Number();
                for (int i = 0; i < 4; i++)
                    out.Float("curve", curve.Apply(script.Unit()));
                out.Float("stick", ResponseCurve::Stick().Apply(script.Unit() / 4));
                out.Float("trigger", ResponseCurve::Trigger().Apply(script.Unit() / 4));
                out.Float("flight stick", ResponseCurve::FlightStick().Apply(script.Unit() / 4));
                continue;
            }
            case 7:
                rumble.SetEngineRumble(script.Number() / 4);
                break;
            case 8:
            {
                const float begin = script.Number() / 4;
                const float end = script.Number() / 4;
                rumble.PlayEffect(begin, end, script.Below(8) ? script.Byte() * 4.0f : script.Number());
                break;
            }
            default:
                if (script.Below(16) == 0)
                    rumble.StopAll();
                for (int i = 0; i < 3; i++)
                {
                    float motors[2];
                    rumble.Evaluate(script.Below(8) ? script.Byte() : script.Number(), motors[0], motors[1]);
                    out.Floats("motors", motors, 2);
                    out.Int("effect", rumble.IsEffectActive());
                }
                out.Float("engine", rumble.GetEngineMagnitude());
                continue;
        }
        out.Int("combo", static_cast<int>(combo.GetState()));
        out.Int("double tap", combo.IsDoubleTap());
        out.Int("hold", combo.IsHold());
        out.Float("held for", combo.HoldDurationMs());
    }
}
