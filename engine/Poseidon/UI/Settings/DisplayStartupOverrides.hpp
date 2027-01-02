#pragma once

#include <Poseidon/UI/Settings/DisplayConfig.hpp>

#include <optional>
#if POSEIDON_USE_RUST
#include <PoseidonRs/UiLeaf.h>
#endif

namespace Poseidon
{
struct DisplayStartupOverrides
{
    std::optional<DisplayConfig::WindowMode> windowMode;
    std::optional<int> resolutionWidth;
    std::optional<int> resolutionHeight;
};

struct DisplayStartupOverrideRequest
{
    bool windowFlagExplicit = false;
    std::optional<DisplayConfig::WindowMode> windowMode;
    std::optional<int> resolutionWidth;
    std::optional<int> resolutionHeight;
    int defaultWindowWidth = 800;
    int defaultWindowHeight = 600;
};

inline DisplayStartupOverrides BuildDisplayStartupOverrides(const DisplayStartupOverrideRequest& request)
{
#if POSEIDON_USE_RUST
    PoseidonDisplayStartupOverrideRequest ffiReq{};
    ffiReq.window_flag_explicit = request.windowFlagExplicit;
    ffiReq.has_window_mode = request.windowMode.has_value();
    ffiReq.window_mode = request.windowMode ? static_cast<int32_t>(*request.windowMode) : 0;
    ffiReq.has_resolution_width = request.resolutionWidth.has_value();
    ffiReq.resolution_width = request.resolutionWidth.value_or(0);
    ffiReq.has_resolution_height = request.resolutionHeight.has_value();
    ffiReq.resolution_height = request.resolutionHeight.value_or(0);
    ffiReq.default_window_width = request.defaultWindowWidth;
    ffiReq.default_window_height = request.defaultWindowHeight;

    const PoseidonDisplayStartupOverrides ffiOut = prs_ui_display_build_startup_overrides(&ffiReq);
    DisplayStartupOverrides overrides;
    if (ffiOut.has_window_mode)
        overrides.windowMode = static_cast<DisplayConfig::WindowMode>(ffiOut.window_mode);
    if (ffiOut.has_resolution_width)
        overrides.resolutionWidth = ffiOut.resolution_width;
    if (ffiOut.has_resolution_height)
        overrides.resolutionHeight = ffiOut.resolution_height;
    return overrides;
#else
    DisplayStartupOverrides overrides;
    overrides.windowMode = request.windowMode;
    overrides.resolutionWidth = request.resolutionWidth;
    overrides.resolutionHeight = request.resolutionHeight;

    if (request.windowFlagExplicit)
    {
        if (!overrides.resolutionWidth)
            overrides.resolutionWidth = request.defaultWindowWidth;
        if (!overrides.resolutionHeight)
            overrides.resolutionHeight = request.defaultWindowHeight;
    }

    return overrides;
#endif
}

inline bool ApplyDisplayStartupOverrides(DisplayConfig& cfg, const DisplayStartupOverrides& overrides)
{
#if POSEIDON_USE_RUST
    PoseidonDisplayStartupOverrides ffiOverrides{};
    ffiOverrides.has_window_mode = overrides.windowMode.has_value();
    ffiOverrides.window_mode = overrides.windowMode ? static_cast<int32_t>(*overrides.windowMode) : 0;
    ffiOverrides.has_resolution_width = overrides.resolutionWidth.has_value();
    ffiOverrides.resolution_width = overrides.resolutionWidth.value_or(0);
    ffiOverrides.has_resolution_height = overrides.resolutionHeight.has_value();
    ffiOverrides.resolution_height = overrides.resolutionHeight.value_or(0);

    int32_t wm = static_cast<int32_t>(cfg.windowMode);
    int32_t rw = cfg.resolutionWidth;
    int32_t rh = cfg.resolutionHeight;
    const bool changed = prs_ui_display_apply_startup_overrides(&wm, &rw, &rh, &ffiOverrides);
    cfg.windowMode = static_cast<DisplayConfig::WindowMode>(wm);
    cfg.resolutionWidth = rw;
    cfg.resolutionHeight = rh;
    return changed;
#else
    bool changed = false;

    if (overrides.windowMode && cfg.windowMode != *overrides.windowMode)
    {
        cfg.windowMode = *overrides.windowMode;
        changed = true;
    }

    if (overrides.resolutionWidth && cfg.resolutionWidth != *overrides.resolutionWidth)
    {
        cfg.resolutionWidth = *overrides.resolutionWidth;
        changed = true;
    }

    if (overrides.resolutionHeight && cfg.resolutionHeight != *overrides.resolutionHeight)
    {
        cfg.resolutionHeight = *overrides.resolutionHeight;
        changed = true;
    }

    return changed;
#endif
}

} // namespace Poseidon
