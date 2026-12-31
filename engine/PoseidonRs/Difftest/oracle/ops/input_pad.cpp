#include "Oracle.hpp"
#include "input_script.hpp"

#include <Poseidon/Foundation/PoseidonPCH.hpp>
#include <Poseidon/Foundation/Strings/Mbcs.hpp>
#include <Poseidon/Graphics/Core/Engine.hpp>
#include <Poseidon/Input/ControllerUiLayout.hpp>
#include <Poseidon/Input/ControllerUiScene.hpp>
#include <Poseidon/Input/InputSubsystem.hpp>
#include <Poseidon/Input/KeyInput.hpp>
#include <Poseidon/UI/UITestEngine.hpp>
#include <Poseidon/World/World.hpp>

#include <SDL3/SDL.h>

#include <vector>

// InputProcessingSdl.cpp is compiled in here with its own SDL, world and engine, all driven by the
// script. The linker then leaves out the one in the engine.

static Oracle::Dump* sOut;

static Uint32 sTicks;
static bool sConnected;
static Sint16 sAxes[SDL_GAMEPAD_AXIS_COUNT];
static bool sButtons[SDL_GAMEPAD_BUTTON_COUNT];

static DWORD FakeTickCount()
{
    return sTicks;
}
static Uint64 FakeGetTicks()
{
    return 0x700000000 + sTicks; // the game takes the lower half
}
static SDL_Gamepad* FakeOpenGamepad(SDL_JoystickID)
{
    return reinterpret_cast<SDL_Gamepad*>(sAxes);
}
static void FakeCloseGamepad(SDL_Gamepad*) {}
static SDL_JoystickID FakeGetGamepadID(SDL_Gamepad*)
{
    return 1;
}
static bool FakeHasGamepad()
{
    return sConnected;
}
static SDL_JoystickID* FakeGetGamepads(int* count)
{
    *count = 1;
    return static_cast<SDL_JoystickID*>(SDL_calloc(2, sizeof(SDL_JoystickID)));
}
static Sint16 FakeGetGamepadAxis(SDL_Gamepad*, SDL_GamepadAxis axis)
{
    return sAxes[axis];
}
static bool FakeGetGamepadButton(SDL_Gamepad*, SDL_GamepadButton button)
{
    return sButtons[button];
}
static bool FakeRumbleGamepad(SDL_Gamepad*, Uint16 left, Uint16 right, Uint32 ms)
{
    sOut->Int("rumble left", left);
    sOut->Int("rumble right", right);
    sOut->Int("rumble time", ms);
    return true;
}
static SDL_InitFlags FakeWasInit(SDL_InitFlags flags)
{
    return flags;
}

namespace Poseidon
{
struct FakeWorld
{
    bool inputEnabled = true;
    CameraEffect* effect = nullptr;
    ControllerUiScene scene = MenuControllerScene();
    bool handles = false; // what is done with an action
    int again = 0;        // queue this many more events from within
    void More();

    bool IsUserInputEnabled() const { return inputEnabled; }
    CameraEffect* GetCameraEffect() const { return effect; }
    ControllerUiScene GetControllerUiScene() const { return scene; }
    bool IsEditorControllerUiActive() const
    {
        return scene.kind == ControllerSceneKind::EditorMap || scene.kind == ControllerSceneKind::EditorDialog;
    }
    bool DoControllerUiAction(ControllerUiAction action)
    {
        sOut->Int("world: action", static_cast<int>(action));
        More();
        return handles;
    }
    void DoKeyDown(unsigned key, unsigned, unsigned)
    {
        sOut->Int("world: key down", key);
        More();
    }
    void DoKeyUp(unsigned key, unsigned, unsigned) { sOut->Int("world: key up", key); }
    void DoChar(unsigned ch, unsigned, unsigned) { sOut->Int("world: char", ch); }
    void HandleVoiceChatShortcuts() {}
};

struct FakeEngine
{
    int width = 1600, height = 900, width2D = 1600, height2D = 900;
    AspectSettings aspect;

    int Width() const { return width; }
    int Height() const { return height; }
    int Width2D() const { return width2D; }
    int Height2D() const { return height2D; }
    void GetAspectSettings(AspectSettings& settings) const { settings = aspect; }
};

FakeWorld* gFakeWorld;
FakeEngine* gFakeEngine;
} // namespace Poseidon

#define World FakeWorld
#define GWorld gFakeWorld
#define Engine FakeEngine
#define GEngine gFakeEngine
#define GlobalTickCount FakeTickCount
#define SDL_GetTicks FakeGetTicks
#define SDL_OpenGamepad FakeOpenGamepad
#define SDL_CloseGamepad FakeCloseGamepad
#define SDL_GetGamepadID FakeGetGamepadID
#define SDL_HasGamepad FakeHasGamepad
#define SDL_GetGamepads FakeGetGamepads
#define SDL_GetGamepadAxis FakeGetGamepadAxis
#define SDL_GetGamepadButton FakeGetGamepadButton
#define SDL_RumbleGamepad FakeRumbleGamepad
#define SDL_WasInit FakeWasInit
#include <Poseidon/Input/InputProcessingSdl.cpp>
#undef World
#undef GWorld
#undef Engine
#undef GEngine

void FakeWorld::More()
{
    for (; again > 0; again--)
    {
        SDLInput_BufferUIKeyEvent(SDLK_A + again, false);
        SDLInput_BufferControllerUiAction(static_cast<ControllerUiAction>(again), true);
        SDLInput_BufferUICharEvent("z");
    }
}

static void DumpInput(Oracle::Dump& out)
{
    const GamepadState& pad = GInput.gamepad;
    out.Floats("buttons", pad.stickButtons, N_JOYSTICK_BUTTONS);
    std::string flags;
    for (bool edge : pad.stickButtonsToDo)
        flags += edge ? '1' : '0';
    for (int i = 0; i < N_JOYSTICK_POV; i++)
        flags += static_cast<char>('0' + (pad.stickPov[i] | pad.stickPovOld[i] << 1 | pad.stickPovToDo[i] << 2));
    out.Text("flags", flags);
    out.Floats("axes", pad.stickAxis, N_JOYSTICK_AXES);
    for (int i = 0; i < N_JOYSTICK_AXES; i++)
    {
        out.Int(" last", pad.jAxisLast[i]);
        out.Int(" last active", pad.jAxisLastActive[i].toInt());
        out.Int(" big last", pad.jAxisBigLast[i]);
        out.Int(" big last active", pad.jAxisBigLastActive[i].toInt());
    }
    out.Int("pad active", pad.moveLastActive.toInt());
    out.Int("cursor active", GInput.mouse.cursorLastActive.toInt());
    out.Int("turn active", GInput.mouse.turnLastActive.toInt());
    out.Int("keyboard turn active", GInput.keyboard.turnLastActive.toInt());
    const float cursor[] = {GInput.cursor.cursorX, GInput.cursor.cursorY, GInput.cursor.aimDeltaX,
                            GInput.cursor.aimDeltaY, GInput.cursor.aimDeltaZ};
    out.Floats("cursor", cursor, 5);
    out.Floats("mouse buttons", GInput.mouse.buttons, N_MOUSE_BUTTONS);
    out.Int("escape", GInput.keyboard.keysToDo[SDL_SCANCODE_ESCAPE]);
    out.Int("escape pressed", GInput.keyboard.keyLastPressed[SDL_SCANCODE_ESCAPE]);
}

ORACLE_OP(input_pad)
{
    static const SDL_GamepadButton buttons[] = {
        SDL_GAMEPAD_BUTTON_SOUTH,       SDL_GAMEPAD_BUTTON_EAST,          SDL_GAMEPAD_BUTTON_WEST,
        SDL_GAMEPAD_BUTTON_NORTH,       SDL_GAMEPAD_BUTTON_LEFT_SHOULDER, SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER,
        SDL_GAMEPAD_BUTTON_BACK,        SDL_GAMEPAD_BUTTON_START,         SDL_GAMEPAD_BUTTON_LEFT_STICK,
        SDL_GAMEPAD_BUTTON_RIGHT_STICK, SDL_GAMEPAD_BUTTON_DPAD_UP,       SDL_GAMEPAD_BUTTON_DPAD_DOWN,
        SDL_GAMEPAD_BUTTON_DPAD_LEFT,   SDL_GAMEPAD_BUTTON_DPAD_RIGHT};
    sOut = &out;
    Oracle::Script script(in.data);
    FakeWorld world;
    FakeEngine engine;
    gFakeWorld = &world;
    sTicks = script.Int();
    int now = script.Int() & 0x3fffffff;
    while (!script.Done())
    {
        Glob.uiTime = Foundation::UITime(now);
        switch (script.Below(24))
        {
            case 0:
            case 1:
            case 2:
            case 3:
            {
                static const Sint16 positions[] = {0, 0, 32767, -32768, -32767, 9000, -20000, 6900};
                Sint16& axis = sAxes[script.Below(SDL_GAMEPAD_AXIS_COUNT)];
                axis = script.Below(3) ? positions[script.Below(8)] : script.Short();
                break;
            }
            case 4:
            case 5:
            case 6:
            {
                const SDL_GamepadButton button = buttons[script.Below(14)];
                sButtons[button] = !sButtons[button];
                break;
            }
            case 7:
                sConnected = script.Below(4) != 0;
                if (sConnected)
                    SDLInput_GamepadAdded(1);
                else
                    SDLInput_GamepadRemoved(script.Below(4) ? 1 : 2);
                break;
            case 8:
                GInput.gamepad.reverseYStick = script.Flag();
                GInput.gamepad.deadzoneStick = script.Flag() ? 0.21f : script.Unit() / 4;
                GInput.gamepad.deadzoneTrigger = script.Flag() ? 0.1f : script.Unit() / 4;
                GInput.gamepad.lookSensitivity = script.Number();
                GInput.gameFocusLost = script.Below(3) - 1;
                break;
            case 9:
            {
                const float x = script.Flag() ? script.Unit() : 0.0f;
                InputSubsystem::Instance().SetSyntheticLeftStick(x, script.Flag() ? script.Unit() : 0.0f);
                break;
            }
            case 10:
                world.inputEnabled = script.Below(8) != 0;
                world.effect = script.Flag() ? reinterpret_cast<CameraEffect*>(&world) : nullptr;
                gFakeWorld = script.Below(8) ? &world : nullptr;
                break;
            case 11:
            {
                switch (script.Below(6))
                {
                    case 0:
                        world.scene = MenuControllerScene();
                        break;
                    case 1:
                        world.scene = EditorMapControllerScene(script.Byte());
                        break;
                    case 2:
                        world.scene = EditorDialogControllerScene(script.Byte());
                        break;
                    case 3:
                        world.scene = GameplayControllerScene();
                        break;
                    case 4:
                        world.scene = PauseMenuControllerScene();
                        break;
                    default:
                        world.scene.kind = static_cast<ControllerSceneKind>(script.Below(18));
                        world.scene.sceneCapabilities = script.Short() & 0x3ff;
                        world.scene.menuFallbackAllowed = script.Flag();
                }
                world.handles = script.Flag();
                world.again = script.Below(4);
                break;
            }
            case 12:
            {
                const float begin = script.Number() / 4;
                const float end = script.Number() / 4;
                SDLGamepad_PlayRamp(begin, end,
                                    script.Below(8) ? static_cast<float>(script.Passed()) / 1000.0f : script.Unit());
                break;
            }
            case 13:
                SDLGamepad_SetEngine(script.Number() / 4);
                break;
            case 14:
            {
                const SDL_Keycode key = script.Byte();
                const bool down = script.Flag();
                // Sometimes about as many as fit.
                for (int i = script.Below(8) ? 1 : 56 + script.Below(12); i > 0; i--)
                    SDLInput_BufferUIKeyEvent(key, down);
                break;
            }
            case 15:
            {
                std::string text;
                for (int i = script.Below(20); i > 0; i--)
                    text += static_cast<char>(script.Below(4) ? script.Byte() | 0x80 : script.Byte());
                SDLInput_BufferUICharEvent(text.c_str());
                break;
            }
            case 16:
            {
                const ControllerUiAction action = static_cast<ControllerUiAction>(script.Below(16));
                const bool fallback = script.Flag();
                for (int i = script.Below(8) ? 1 : 56 + script.Below(12); i > 0; i--)
                    SDLInput_BufferControllerUiAction(action, fallback);
                break;
            }
            case 17:
                engine.width = script.Short();
                engine.height = script.Short();
                engine.width2D = script.Short();
                engine.height2D = script.Short();
                engine.aspect.uiTopLeftX = script.Unit() / 8;
                engine.aspect.uiTopLeftY = script.Unit() / 8;
                engine.aspect.uiBottomRightX = script.Unit() / 8;
                engine.aspect.uiBottomRightY = script.Unit() / 8;
                gFakeEngine = script.Below(4) ? &engine : nullptr;
                break;
            case 18:
            {
                GInput.lookAroundEnabled = script.Flag();
                const float dx = script.Unit() * 50.0f;
                SDLInput_BufferMouseMotion(dx, script.Unit() * 50.0f);
                SDLInput_BufferMouseWheel(script.Unit());
                if (gFakeWorld)
                    ProcessMouse_SDL(16);
                DumpInput(out);
                break;
            }
            case 19:
                SDLInput_DispatchUIKeys();
                if (gFakeWorld)
                    ProcessKeyboard_SDL(0, 16);
                DumpInput(out);
                break;
            default:
            {
                const int passed = script.Passed();
                now += passed;
                sTicks += passed;
                Glob.uiTime = Foundation::UITime(now);
                if (!gFakeWorld)
                    gFakeWorld = &world;
                ProcessJoystick_SDL();
                DumpInput(out);
            }
        }
    }
    SDLInput_DispatchUIKeys();
}
