#include <Poseidon/Input/ControllerUiScene.hpp>
#if POSEIDON_USE_RUST
#include <Poseidon/Input/RustInput.hpp>
#endif

namespace Poseidon
{

#if POSEIDON_USE_RUST
static ControllerUiSection NewSection(ControllerSectionKind kind, int ownerIdc)
{
    const prs_section section = prs_section_new(static_cast<int32_t>(kind), ownerIdc);
    return {kind, section.capabilities, section.owner};
}

static ControllerUiScene NewScene(ControllerSceneKind kind, int ownerIdc = -1)
{
    const prs_scene lent = prs_scene_new(static_cast<int32_t>(kind), ownerIdc);
    ControllerUiScene scene;
    scene.kind = static_cast<ControllerSceneKind>(lent.kind);
    scene.activeSection = {static_cast<ControllerSectionKind>(lent.section_kind), lent.section_capabilities,
                           lent.section_owner};
    scene.sceneCapabilities = lent.capabilities;
    scene.menuFallbackAllowed = lent.menu_fallback;
    scene.consumesLeftStick = lent.consumes_left_stick;
    scene.consumesRightStick = lent.consumes_right_stick;
    scene.consumesConfirmAsPointer = lent.confirm_is_pointer;
    return scene;
}
#else
namespace
{
unsigned SceneCaps(const ControllerUiScene& scene)
{
    return scene.sceneCapabilities | scene.activeSection.capabilities;
}
} // namespace
#endif

ControllerUiSection FocusListSection(int ownerIdc)
{
#if POSEIDON_USE_RUST
    return NewSection(ControllerSectionKind::FocusList, ownerIdc);
#else
    return {ControllerSectionKind::FocusList, CtrlNav | CtrlConfirm | CtrlCancel, ownerIdc};
#endif
}

ControllerUiSection PagerSection(int ownerIdc)
{
#if POSEIDON_USE_RUST
    return NewSection(ControllerSectionKind::Pager, ownerIdc);
#else
    return {ControllerSectionKind::Pager, CtrlNav | CtrlConfirm | CtrlCancel | CtrlPage, ownerIdc};
#endif
}

ControllerUiSection ModalButtonsSection(int ownerIdc)
{
#if POSEIDON_USE_RUST
    return NewSection(ControllerSectionKind::ModalButtons, ownerIdc);
#else
    return {ControllerSectionKind::ModalButtons, CtrlNav | CtrlConfirm | CtrlCancel, ownerIdc};
#endif
}

ControllerUiSection SpatialCursorSection(int ownerIdc)
{
#if POSEIDON_USE_RUST
    return NewSection(ControllerSectionKind::SpatialCursor, ownerIdc);
#else
    return {ControllerSectionKind::SpatialCursor,
            CtrlNav | CtrlConfirm | CtrlCancel | CtrlPointer | CtrlEditorMode | CtrlPreview | CtrlDelete, ownerIdc};
#endif
}

ControllerUiSection TextFieldSection(int ownerIdc)
{
#if POSEIDON_USE_RUST
    return NewSection(ControllerSectionKind::TextField, ownerIdc);
#else
    return {ControllerSectionKind::TextField, CtrlNav | CtrlConfirm | CtrlCancel, ownerIdc};
#endif
}

ControllerUiSection CaptureSection(int ownerIdc)
{
#if POSEIDON_USE_RUST
    return NewSection(ControllerSectionKind::Capture, ownerIdc);
#else
    return {ControllerSectionKind::Capture, CtrlCapture | CtrlCancel, ownerIdc};
#endif
}

ControllerUiSection GameplaySection(int ownerIdc)
{
#if POSEIDON_USE_RUST
    return NewSection(ControllerSectionKind::Gameplay, ownerIdc);
#else
    return {ControllerSectionKind::Gameplay, CtrlPause, ownerIdc};
#endif
}

ControllerUiScene MenuControllerScene()
{
#if POSEIDON_USE_RUST
    return NewScene(ControllerSceneKind::Menu);
#else
    ControllerUiScene scene;
    scene.kind = ControllerSceneKind::Menu;
    scene.activeSection = FocusListSection();
    scene.sceneCapabilities = scene.activeSection.capabilities;
    scene.menuFallbackAllowed = true;
    return scene;
#endif
}

ControllerUiScene EditorMapControllerScene(int ownerIdc)
{
#if POSEIDON_USE_RUST
    return NewScene(ControllerSceneKind::EditorMap, ownerIdc);
#else
    ControllerUiScene scene;
    scene.kind = ControllerSceneKind::EditorMap;
    scene.activeSection = SpatialCursorSection(ownerIdc);
    scene.sceneCapabilities = scene.activeSection.capabilities;
    scene.menuFallbackAllowed = false;
    scene.consumesLeftStick = true;
    scene.consumesConfirmAsPointer = true;
    return scene;
#endif
}

ControllerUiScene EditorDialogControllerScene(int ownerIdc)
{
#if POSEIDON_USE_RUST
    return NewScene(ControllerSceneKind::EditorDialog, ownerIdc);
#else
    ControllerUiScene scene = MenuControllerScene();
    scene.kind = ControllerSceneKind::EditorDialog;
    scene.activeSection.ownerIdc = ownerIdc;
    return scene;
#endif
}

ControllerUiScene GameplayControllerScene()
{
#if POSEIDON_USE_RUST
    return NewScene(ControllerSceneKind::Gameplay);
#else
    ControllerUiScene scene;
    scene.kind = ControllerSceneKind::Gameplay;
    scene.activeSection = GameplaySection();
    scene.sceneCapabilities = scene.activeSection.capabilities;
    scene.menuFallbackAllowed = false;
    return scene;
#endif
}

ControllerUiScene PauseMenuControllerScene()
{
#if POSEIDON_USE_RUST
    return NewScene(ControllerSceneKind::PauseMenu);
#else
    ControllerUiScene scene = MenuControllerScene();
    scene.kind = ControllerSceneKind::PauseMenu;
    scene.sceneCapabilities |= CtrlPause;
    return scene;
#endif
}

bool ControllerUiSceneAccepts(const ControllerUiScene& scene, ControllerUiAction action)
{
#if POSEIDON_USE_RUST
    const prs_scene lent = Rust::Lend(scene);
    return prs_scene_accepts(&lent, static_cast<int32_t>(action));
#else
    const unsigned caps = SceneCaps(scene);
    switch (action)
    {
        case ControllerUiAction::NavigateUp:
        case ControllerUiAction::NavigateDown:
        case ControllerUiAction::NavigateLeft:
        case ControllerUiAction::NavigateRight:
            return (caps & CtrlNav) != 0;
        case ControllerUiAction::Confirm:
            return (caps & (CtrlConfirm | CtrlPointer | CtrlCapture)) != 0;
        case ControllerUiAction::Cancel:
            return (caps & CtrlCancel) != 0;
        case ControllerUiAction::PagePrevious:
        case ControllerUiAction::PageNext:
            return (caps & CtrlPage) != 0;
        case ControllerUiAction::PrimaryDown:
        case ControllerUiAction::PrimaryUp:
        case ControllerUiAction::PrimaryClick:
            return (caps & CtrlPointer) != 0;
        case ControllerUiAction::PreviousTab:
        case ControllerUiAction::NextTab:
            return (caps & CtrlEditorMode) != 0;
        case ControllerUiAction::Preview:
            return (caps & CtrlPreview) != 0;
        case ControllerUiAction::Delete:
            return (caps & CtrlDelete) != 0;
        case ControllerUiAction::Pause:
            return (caps & CtrlPause) != 0;
        default:
            return false;
    }
#endif
}

std::string BuildControllerPromptString(const ControllerUiScene& scene)
{
#if POSEIDON_USE_RUST
    const prs_scene lent = Rust::Lend(scene);
    std::string prompts;
    prs_scene_prompts(&lent, Rust::Append<std::string>, &prompts);
    return prompts;
#else
    const unsigned caps = SceneCaps(scene);
    std::string out;
    auto add = [&out](const char* prompt)
    {
        if (!out.empty())
            out += "|";
        out += prompt;
    };

    if (caps & CtrlConfirm)
        add("A Select");
    else if (caps & CtrlPointer)
        add("A Place");
    else if (caps & CtrlCapture)
        add("A Capture");

    if (caps & CtrlCancel)
        add("B Back");
    if (caps & CtrlPage)
        add("LT/RT Page");
    if (caps & CtrlEditorMode)
    {
        if (scene.kind == ControllerSceneKind::Multiplayer || scene.kind == ControllerSceneKind::ModsCatalog)
            add("LB/RB Source");
        else
            add("LB/RB Mode");
    }
    if (caps & CtrlPreview)
    {
        if (scene.kind == ControllerSceneKind::Multiplayer)
            add("X Refresh");
        else if (scene.kind == ControllerSceneKind::ModsCatalog)
            add("X Apply");
        else
            add("X Preview");
    }
    if (caps & CtrlDelete)
    {
        if (scene.kind == ControllerSceneKind::Multiplayer || scene.kind == ControllerSceneKind::ModsCatalog)
            add("Y Filter");
        else
            add("Y Delete");
    }
    if (caps & CtrlPause)
    {
        if (scene.kind == ControllerSceneKind::Menu)
            add("Start Options");
        else
            add("Start Pause");
    }

    return out;
#endif
}

const char* ControllerSceneKindName(ControllerSceneKind kind)
{
#if POSEIDON_USE_RUST
    return prs_scene_name(static_cast<int32_t>(kind));
#else
    switch (kind)
    {
        case ControllerSceneKind::None:
            return "None";
        case ControllerSceneKind::Menu:
            return "Menu";
        case ControllerSceneKind::Modal:
            return "Modal";
        case ControllerSceneKind::TextEntry:
            return "TextEntry";
        case ControllerSceneKind::Gameplay:
            return "Gameplay";
        case ControllerSceneKind::PauseMenu:
            return "PauseMenu";
        case ControllerSceneKind::Notebook:
            return "Notebook";
        case ControllerSceneKind::Map:
            return "Map";
        case ControllerSceneKind::EditorMap:
            return "EditorMap";
        case ControllerSceneKind::EditorDialog:
            return "EditorDialog";
        case ControllerSceneKind::Multiplayer:
            return "Multiplayer";
        case ControllerSceneKind::ModsCatalog:
            return "ModsCatalog";
        case ControllerSceneKind::DownloadModal:
            return "DownloadModal";
        case ControllerSceneKind::CommandMenu:
            return "CommandMenu";
        case ControllerSceneKind::Chat:
            return "Chat";
        case ControllerSceneKind::Viewer:
            return "Viewer";
        default:
            return "Unknown";
    }
#endif
}

const char* ControllerSectionKindName(ControllerSectionKind kind)
{
#if POSEIDON_USE_RUST
    return prs_section_name(static_cast<int32_t>(kind));
#else
    switch (kind)
    {
        case ControllerSectionKind::None:
            return "None";
        case ControllerSectionKind::FocusList:
            return "FocusList";
        case ControllerSectionKind::Pager:
            return "Pager";
        case ControllerSectionKind::SpatialCursor:
            return "SpatialCursor";
        case ControllerSectionKind::TextField:
            return "TextField";
        case ControllerSectionKind::ModalButtons:
            return "ModalButtons";
        case ControllerSectionKind::Gameplay:
            return "Gameplay";
        case ControllerSectionKind::Capture:
            return "Capture";
        default:
            return "Unknown";
    }
#endif
}

} // namespace Poseidon
