#include <Poseidon/Input/ControlsCategory.hpp>
#if POSEIDON_USE_RUST
#include <Poseidon/Input/RustInput.hpp>
#include <algorithm>
#include <vector>
#endif

namespace Poseidon
{

#if POSEIDON_USE_RUST

const UserAction* GetControlsCategoryActions(ControlsCategory cat)
{
    // As in Rust, with UAN at the end.
    static const std::vector<std::vector<UserAction>> lists = []
    {
        std::vector<std::vector<UserAction>> lists;
        for (int i = 0; i < ControlsCategoryCount; i++)
        {
            size_t count;
            const int32_t* actions = prs_category_actions(i, &count);
            std::vector<UserAction>& list = lists.emplace_back();
            for (size_t j = 0; j < count; j++)
                list.push_back(static_cast<UserAction>(actions[j]));
            list.push_back(static_cast<UserAction>(UAN));
        }
        return lists;
    }();
    return lists[cat < 0 || cat >= ControlsCategoryCount ? ControlsCategoryOnFoot : cat].data();
}

int GetControlsCategoryActionCount(ControlsCategory cat)
{
    size_t count;
    prs_category_actions(cat, &count);
    return static_cast<int>(count);
}

bool IsActionInControlsCategory(UserAction action, ControlsCategory cat)
{
    size_t count;
    const int32_t* actions = prs_category_actions(cat, &count);
    return std::find(actions, actions + count, static_cast<int32_t>(action)) != actions + count;
}

const char* GetControlsCategoryName(ControlsCategory cat)
{
    return prs_category_name(cat);
}

bool IsActionVisibleOnKeyboard(UserAction action, ControlsCategory cat)
{
    return prs_action_shown(action, cat, false);
}

bool IsActionVisibleOnGamepad(UserAction action, ControlsCategory cat)
{
    return prs_action_shown(action, cat, true);
}

#else

namespace
{
// Per-category UserAction lists.  Terminated by UAN.  Order within each
// list is the order rows appear on the screen (so it's also the
// control-table order — keep them in sync).

const UserAction kOnFoot[] = {
    // Movement
    UAMoveForward, UAMoveBack, UATurnLeft, UATurnRight, UAMoveLeft, UAMoveRight, UAMoveUp, UAMoveDown,
    UAMoveFastForward, UAMoveSlowForward, UATurbo,
    UASlow, // "Walk" — the slow-movement toggle (label/default key live in UserActionDesc)
    // Weapons & combat
    UAFire, UAReloadMagazine, UAToggleWeapons, UAHandgun, UALockTarget, UALockTargets, UARevealTarget, UAOptics,
    UAZoomIn, UAZoomOut,
    // Actions
    UAAction,
    // Gamepad aim grouping; hidden on KB&M on-foot rows.
    UAAimUp, UAAimDown, UAAimLeft, UAAimRight,
    // View / freelook
    UALookAround, UALookAroundToggle, UALookCenter, UALookLeft, UALookRight, UALookUp, UALookDown, UALookLeftUp,
    UALookRightUp, UALookLeftDown, UALookRightDown,
    // HUD
    UABinocular, UANightVision, UAN};

const UserAction kVehicles[] = {UAMoveForward,     UAMoveBack,     UAMoveFastForward,
                                UAMoveSlowForward, UATurbo,        UATurnLeft,
                                UATurnRight,       UAFire,         UALockTarget,
                                UALockTargets,     UAAction,       UAZoomIn,
                                UAZoomOut,         UALookAround,   UALookAroundToggle,
                                UALookCenter,      UALookLeft,     UALookRight,
                                UALookUp,          UALookDown,     UALookLeftUp,
                                UALookRightUp,     UALookLeftDown, UALookRightDown,
                                UAHeadlights,      UANightVision,  UAN};

const UserAction kPilot[] = {
    UAMoveForward,      UAMoveBack,     UATurnLeft,      UATurnRight,   UAMoveLeft, UAMoveRight, UAMoveUp,
    UAMoveDown,         UAFire,         UALockTarget,    UALockTargets, UAZoomIn,   UAZoomOut,   UALookAround,
    UALookAroundToggle, UALookCenter,   UALookLeft,      UALookRight,   UALookUp,   UALookDown,  UALookLeftUp,
    UALookRightUp,      UALookLeftDown, UALookRightDown, UAHeadlights,  UAN};

const UserAction kGunner[] = {UAFire,       UAReloadMagazine, UAToggleWeapons, UALockTarget,    UALockTargets,
                              UAAction,     UAOptics,         UAZoomIn,        UAZoomOut,       UAAimUp,
                              UAAimDown,    UAAimLeft,        UAAimRight,      UALookAround,    UALookAroundToggle,
                              UALookCenter, UALookLeft,       UALookRight,     UALookUp,        UALookDown,
                              UALookLeftUp, UALookRightUp,    UALookLeftDown,  UALookRightDown, UAN};

const UserAction kCommon[] = {UAPrevAction,   UANextAction,
                              UAPersonView,   UATacticalView,
                              UAMap,          UACompass,
                              UAWatch,        UAHelp,
                              UATimeInc,      UATimeDec,
                              UASelectAll,    UAChat,
                              UAVoiceOverNet, UAVoiceOverNetPushToTalk,
                              UAPrevChannel,  UANextChannel,
                              UANetworkStats, UANetworkPlayers,
                              UAMapZoomIn,    UAMapZoomOut,
                              UACheatEntry,   UAN};

const UserAction* const kCategoryTable[ControlsCategoryCount] = {
    kOnFoot, kVehicles, kPilot, kGunner, kCommon,
};

int Count(const UserAction* list)
{
    int n = 0;
    while (list[n] != UAN)
        ++n;
    return n;
}
} // namespace

const UserAction* GetControlsCategoryActions(ControlsCategory cat)
{
    if (cat < 0 || cat >= ControlsCategoryCount)
        return kOnFoot;
    return kCategoryTable[cat];
}

int GetControlsCategoryActionCount(ControlsCategory cat)
{
    return Count(GetControlsCategoryActions(cat));
}

bool IsActionInControlsCategory(UserAction action, ControlsCategory cat)
{
    const UserAction* list = GetControlsCategoryActions(cat);
    for (int i = 0; list[i] != UAN; ++i)
        if (list[i] == action)
            return true;
    return false;
}

const char* GetControlsCategoryName(ControlsCategory cat)
{
    switch (cat)
    {
        case ControlsCategoryOnFoot:
            return "On foot";
        case ControlsCategoryVehicles:
            return "Vehicles";
        case ControlsCategoryPilot:
            return "Pilot";
        case ControlsCategoryGunner:
            return "Gunner";
        case ControlsCategoryCommon:
            return "Common";
        default:
            return "";
    }
}

bool IsActionVisibleOnKeyboard(UserAction action, ControlsCategory cat)
{
    // On-foot aim is the mouse on keyboard, so the four aim rows are hidden there.
    if (cat == ControlsCategoryOnFoot &&
        (action == UAAimUp || action == UAAimDown || action == UAAimLeft || action == UAAimRight))
        return false;
    return true;
}

bool IsActionVisibleOnGamepad(UserAction action, ControlsCategory cat)
{
    // Analog-stick group heads (movement / aim / freelook) are always shown.
    const bool movementHead = cat == ControlsCategoryOnFoot && action == UAMoveForward;
    const bool aimHead = (cat == ControlsCategoryOnFoot || cat == ControlsCategoryGunner) && action == UAAimRight;
    const bool freelookHead = action == UALookAround;
    if (movementHead || aimHead || freelookHead)
        return true;
    // Direction rows folded into a stick head are hidden on gamepad.
    if (cat == ControlsCategoryOnFoot && (action == UAMoveBack || action == UAMoveLeft || action == UAMoveRight ||
                                          action == UAAimUp || action == UAAimDown || action == UAAimLeft))
        return false;
    if (cat == ControlsCategoryGunner && (action == UAAimUp || action == UAAimDown || action == UAAimLeft))
        return false;
    if (action == UALookLeft || action == UALookRight || action == UALookUp || action == UALookDown ||
        action == UALookLeftUp || action == UALookRightUp || action == UALookLeftDown || action == UALookRightDown)
        return false;
    return true;
}

#endif
} // namespace Poseidon
