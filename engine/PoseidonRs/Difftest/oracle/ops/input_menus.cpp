#include "Oracle.hpp"
#include "input_script.hpp"

#include <Poseidon/Foundation/PoseidonPCH.hpp>
#include <Poseidon/Input/ControllerUiLayout.hpp>
#include <Poseidon/Input/ControllerUiScene.hpp>
#include <Poseidon/Input/ViewerController.hpp>
#include <Poseidon/Input/ViewerControlsApply.hpp>

using namespace Poseidon;

static constexpr int ACTIONS = 16;

static void DumpSection(Oracle::Dump& out, const ControllerUiSection& section)
{
    out.Int("section", static_cast<int>(section.kind));
    out.Text(" name", ControllerSectionKindName(section.kind));
    out.Int(" capabilities", section.capabilities);
    out.Int(" owner", section.ownerIdc);
}

static void DumpScene(Oracle::Dump& out, const ControllerUiScene& scene)
{
    out.Int("scene", static_cast<int>(scene.kind));
    out.Text(" name", ControllerSceneKindName(scene.kind));
    DumpSection(out, scene.activeSection);
    out.Int(" capabilities", scene.sceneCapabilities);
    out.Int(" flags", scene.menuFallbackAllowed | scene.consumesLeftStick << 1 | scene.consumesRightStick << 2 |
                          scene.consumesConfirmAsPointer << 3);
    int accepted = 0;
    for (int i = -1; i <= ACTIONS; i++)
        accepted |= ControllerUiSceneAccepts(scene, static_cast<ControllerUiAction>(i)) << (i + 1);
    out.Int(" accepts", accepted);
    out.Text(" prompts", BuildControllerPromptString(scene));
}

static void DumpDispatch(Oracle::Dump& out, const ControllerUiDispatch& dispatch)
{
    out.Int("dispatch", static_cast<int>(dispatch.kind));
    out.Int(" key", dispatch.key);
}

ORACLE_OP(input_menus)
{
    for (int i = -1; i <= ACTIONS; i++)
    {
        const ControllerUiAction action = static_cast<ControllerUiAction>(i);
        DumpDispatch(out, ControllerMenuUiLayout().Map(action));
        DumpDispatch(out, ControllerEditorUiLayout().Map(action));
        DumpDispatch(out, ControllerInGameUiLayout().Map(action));
    }

    Oracle::Script script(in.data);
    ControllerUiRepeater repeater;
    int now = script.Int() & 0x3fffffff;
    while (!script.Done())
    {
        switch (script.Below(8))
        {
            case 0:
            {
                const int owner = script.Short();
                const ControllerUiSection sections[] = {FocusListSection(owner),    PagerSection(owner),
                                                        ModalButtonsSection(owner), SpatialCursorSection(owner),
                                                        TextFieldSection(owner),    CaptureSection(owner),
                                                        GameplaySection(owner)};
                DumpSection(out, sections[script.Below(7)]);
                break;
            }
            case 1:
            {
                const int owner = script.Short();
                const ControllerUiScene scenes[] = {MenuControllerScene(), EditorMapControllerScene(owner),
                                                    EditorDialogControllerScene(owner), GameplayControllerScene(),
                                                    PauseMenuControllerScene()};
                DumpScene(out, scenes[script.Below(5)]);
                break;
            }
            case 2:
            {
                ControllerUiScene scene;
                scene.kind = static_cast<ControllerSceneKind>(script.Below(18) - 1);
                scene.activeSection.kind = static_cast<ControllerSectionKind>(script.Below(10) - 1);
                scene.activeSection.capabilities = script.Short() & script.Short();
                scene.sceneCapabilities = script.Short() & script.Short();
                DumpScene(out, scene);
                break;
            }
            case 3:
                if (script.Below(4) == 0)
                    repeater.ResetDirections();
                else
                    repeater.ResetDirection(static_cast<ControllerUiAction>(script.Below(8) - 1));
                break;
            default:
            {
                // A held direction comes up again, so that it gets to repeat.
                const ControllerUiAction action =
                    static_cast<ControllerUiAction>(script.Below(4) ? script.Below(2) : script.Below(18) - 1);
                for (int i = script.Below(8); i >= 0; i--)
                {
                    now += script.Byte();
                    out.Int("emit",
                            repeater.ShouldEmitDirection(action, script.Below(16) != 0, Foundation::UITime(now)));
                }
            }
        }
    }
}

namespace
{
struct ScriptedInput : IViewerInputProvider
{
    float x = 0, y = 0, wheel = 0;
    int buttons = 0;
    bool down[SDL_SCANCODE_COUNT] = {};
    bool pressed[SDL_SCANCODE_COUNT] = {};

    bool MouseLeft() const override { return buttons & 1; }
    bool MouseRight() const override { return buttons & 2; }
    bool MouseMiddle() const override { return buttons & 4; }
    float MouseDeltaX() const override { return x; }
    float MouseDeltaY() const override { return y; }
    float ConsumeWheel() override
    {
        const float value = wheel;
        wheel = 0;
        return value;
    }
    bool KeyDown(SDL_Scancode key) const override { return down[key]; }
    bool KeyPressed(SDL_Scancode key) const override { return pressed[key]; }
    void ConsumeKeyPress(SDL_Scancode key) override { pressed[key] = false; }
};
} // namespace

static void DumpViewer(Oracle::Dump& out, const ViewerControls& c)
{
    const float values[] = {c.translateX, c.translateY, c.rotateX, c.rotateY, c.panX, c.panY, c.zoom, c.animScrub};
    out.Floats("controls", values, 8);
    out.Int(" keys", c.playPauseAnim | c.resetAnim << 1 | c.openAnim << 2 | c.reloadTextures << 3 | c.toggleHelp << 4 |
                         c.toggleCursorLock << 5 | c.resetViewer << 6 | c.exitViewer << 7);
}

// Finite, as motion is in the game. Turning by an infinite angle makes NaNs, and compilers differ in the sign of those.
static float ReadMotion(Oracle::Script& script)
{
    return script.Below(8) ? script.Unit() * 100.0f : script.Number();
}

static Vector3 ReadVector(Oracle::Script& script)
{
    const float x = script.Number();
    const float y = script.Number();
    return Vector3(x, y, script.Number());
}

static void DumpVector(Oracle::Dump& out, const char* name, const Vector3& vector)
{
    const float values[] = {vector.X(), vector.Y(), vector.Z()};
    out.Floats(name, values, 3);
}

ORACLE_OP(input_viewer)
{
    static const SDL_Scancode held[] = {SDL_SCANCODE_LEFTBRACKET, SDL_SCANCODE_RIGHTBRACKET, SDL_SCANCODE_F1,
                                        SDL_SCANCODE_SLASH,       SDL_SCANCODE_LSHIFT,       SDL_SCANCODE_RSHIFT};
    static const SDL_Scancode edges[] = {SDL_SCANCODE_SPACE, SDL_SCANCODE_R, SDL_SCANCODE_O,     SDL_SCANCODE_F5,
                                         SDL_SCANCODE_F6,    SDL_SCANCODE_L, SDL_SCANCODE_ESCAPE};
    Oracle::Script script(in.data);
    ViewerController controller;
    ScriptedInput input;
    ViewerStateIO state;
    while (!script.Done())
    {
        switch (script.Below(8))
        {
            case 0:
            {
                const SDL_Scancode key = held[script.Below(6)];
                input.down[key] = script.Flag();
                continue;
            }
            case 1:
                input.pressed[edges[script.Below(7)]] = true;
                continue;
            case 2:
                state.objectPos = ReadVector(script);
                state.cameraPos = ReadVector(script);
                break;
            case 3:
                state.cameraAside = ReadVector(script);
                state.cameraUp = ReadVector(script);
                state.objectOrient.SetDirection(ReadVector(script));
                break;
            case 4:
                state.animPhase = script.Number();
                state.animSpeed = script.Number();
                break;
            default:
            {
                input.buttons = script.Below(8);
                input.x = ReadMotion(script);
                input.y = ReadMotion(script);
                if (script.Flag())
                    input.wheel = script.Number();
                const ViewerControls controls = controller.Poll(input);
                DumpViewer(out, controls);
                out.Float("wheel left", input.wheel);
                int left = 0;
                for (int i = 0; i < 7; i++)
                    left |= input.pressed[edges[i]] << i;
                out.Int("keys left", left);
                const float delta = script.Byte() / 100.0f;
                state = ApplyViewerControls(controls, state, delta, script.Number());
                out.Int("side effects", state.didReloadTextures | state.didExitViewer << 1);
            }
        }
        DumpVector(out, "position", state.objectPos);
        DumpVector(out, "aside", state.objectOrient.DirectionAside());
        DumpVector(out, "up", state.objectOrient.DirectionUp());
        DumpVector(out, "forward", state.objectOrient.Direction());
        const float animation[] = {state.animPhase, state.animSpeed};
        out.Floats("animation", animation, 2);
        DumpVector(out, "camera", state.cameraPos);
        DumpVector(out, "camera forward", state.cameraDirection);
        DumpVector(out, "camera aside", state.cameraAside);
        DumpVector(out, "camera up", state.cameraUp);
    }
}
