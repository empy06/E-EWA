//! Settings config normalization helpers ported from:
//! - `engine/Poseidon/UI/Settings/GamepadConfig.cpp`
//! - `engine/Poseidon/UI/Settings/AudioConfig.cpp`
//! - `engine/Poseidon/UI/Settings/ViewDistance.hpp`
//! - `engine/Poseidon/UI/Settings/MouseConfig.cpp`
//! - `engine/Poseidon/UI/Settings/GraphicsConfig.cpp`
//! - `engine/Poseidon/UI/Settings/DisplayConfig.cpp`
//! - `engine/Poseidon/UI/Settings/DisplayStartupOverrides.hpp`
//! - `engine/Poseidon/UI/Settings/GameSettingsConfig.cpp`

use crate::widgets::cpp_clamp;

pub const INPUT_DEVICE_MASK: i32 = 0x00ff_0000;
pub const INPUT_DEVICE_STICK: i32 = 0x0002_0000;
pub const INPUT_DEVICE_STICK_AXIS: i32 = 0x0003_0000;
pub const INPUT_DEVICE_STICK_POV: i32 = 0x0004_0000;

pub const K_MIN_DEADZONE: f32 = 0.0;
pub const K_MAX_DEADZONE: f32 = 0.5;
pub const K_MIN_LOOK_SENS: f32 = 0.1;
pub const K_MAX_LOOK_SENS: f32 = 5.0;

/// Mirrors `GamepadConfig::IsGamepadCode`.
pub fn is_gamepad_code(packed_code: i32) -> bool {
    if packed_code < 0 {
        return false;
    }
    let dev = packed_code & INPUT_DEVICE_MASK;
    dev == INPUT_DEVICE_STICK || dev == INPUT_DEVICE_STICK_AXIS || dev == INPUT_DEVICE_STICK_POV
}

/// Mirrors `GamepadConfig::Normalize`.
///
/// Matches C++ `std::clamp` + `if (c != v)` semantics (including NaN: `c` stays
/// `NaN` and `changed` becomes `true`).
pub fn normalize_gamepad_config(
    deadzone_stick: &mut f32,
    deadzone_trigger: &mut f32,
    look_sensitivity: &mut f32,
) -> bool {
    let mut changed = false;
    let mut clamp_f = |v: &mut f32, lo: f32, hi: f32| {
        let c = cpp_clamp(*v, lo, hi);
        if c != *v {
            *v = c;
            changed = true;
        }
    };
    clamp_f(deadzone_stick, K_MIN_DEADZONE, K_MAX_DEADZONE);
    clamp_f(deadzone_trigger, K_MIN_DEADZONE, K_MAX_DEADZONE);
    clamp_f(look_sensitivity, K_MIN_LOOK_SENS, K_MAX_LOOK_SENS);
    changed
}

/// Mirrors `ClampVolume` in `AudioConfig.cpp`.
#[inline]
pub fn clamp_audio_volume(v: i32) -> i32 {
    v.clamp(0, 100)
}

/// Mirrors the volume-clamping half of `AudioConfig::Normalize`.
pub fn normalize_audio_volumes(music: &mut i32, effects: &mut i32, speech: &mut i32) -> bool {
    let mut changed = false;
    let mut clamp_field = |v: &mut i32| {
        let c = clamp_audio_volume(*v);
        if c != *v {
            *v = c;
            changed = true;
        }
    };
    clamp_field(music);
    clamp_field(effects);
    clamp_field(speech);
    changed
}

/// The three render distances derived from a master view distance.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewDistances {
    pub view: f32,
    pub objects: f32,
    pub shadows: f32,
}

impl Default for ViewDistances {
    fn default() -> Self {
        Self { view: 900.0, objects: 600.0, shadows: 250.0 }
    }
}

/// Clamp and ratio parameters for [`ViewDistanceResolver`]-equivalent functions.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewDistanceLimits {
    pub min_view: f32,
    pub max_view: f32,
    pub min_object: f32,
    pub object_cap: f32,
    pub min_shadow: f32,
    pub shadow_cap: f32,
    pub object_ratio: f32,
    pub shadow_ratio: f32,
}

impl Default for ViewDistanceLimits {
    fn default() -> Self {
        Self {
            min_view: 100.0,
            max_view: 5000.0,
            min_object: 100.0,
            object_cap: 3000.0,
            min_shadow: 50.0,
            shadow_cap: 500.0,
            object_ratio: 600.0 / 900.0,
            shadow_ratio: 250.0 / 900.0,
        }
    }
}

#[inline]
fn view_clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Mirrors C++ `std::min(a, b)` including NaN behavior (`b < a ? b : a`).
#[inline]
fn cpp_min(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

/// Mirrors C++ `std::max(a, b)` including NaN behavior (`a < b ? b : a`).
#[inline]
fn cpp_max(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// Mirrors `ViewDistanceResolver::EffectiveView`.
pub fn effective_view(
    preferred_view: f32,
    respect_mission: bool,
    mission_view: Option<f32>,
    limits: &ViewDistanceLimits,
) -> f32 {
    let v = if respect_mission { mission_view.unwrap_or(preferred_view) } else { preferred_view };
    view_clamp(v, limits.min_view, limits.max_view)
}

/// Mirrors `ViewDistanceResolver::Derive`.
pub fn derive_view_distances(view: f32, limits: &ViewDistanceLimits) -> ViewDistances {
    let view = view_clamp(view, limits.min_view, limits.max_view);
    let objects = view_clamp(view * limits.object_ratio, limits.min_object, limits.object_cap);
    let mut shadows = view * limits.shadow_ratio;
    shadows = cpp_min(shadows, limits.shadow_cap);
    shadows = cpp_max(shadows, limits.min_shadow);
    shadows = cpp_min(shadows, objects);
    ViewDistances { view, objects, shadows }
}

/// Mirrors `ViewDistanceResolver::Resolve`.
pub fn resolve_view_distances(
    preferred_view: f32,
    respect_mission: bool,
    mission_view: Option<f32>,
    limits: &ViewDistanceLimits,
) -> ViewDistances {
    derive_view_distances(
        effective_view(preferred_view, respect_mission, mission_view, limits),
        limits,
    )
}

// --- MouseConfig ---

/// Mirrors `MouseConfig::MigrateSensitivity`.
///
/// Keeps `new_sens * new_base_scale == legacy_sens * legacy_base_scale` when
/// `new_base_scale > 0.0f` (and also divides by NaN, matching C++ `<= 0.0f`).
#[inline]
pub fn migrate_mouse_sensitivity(
    legacy_sens: f32,
    legacy_base_scale: f32,
    new_base_scale: f32,
) -> f32 {
    if new_base_scale <= 0.0_f32 {
        return legacy_sens;
    }
    legacy_sens * (legacy_base_scale / new_base_scale)
}

/// Subset of `MouseConfig` normalized by `MouseConfig::Normalize`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MouseConfigTuning {
    pub sensitivity_x: f32,
    pub sensitivity_y: f32,
    pub base_scale: f32,
    pub mouse_dpi: i32,
    pub reference_dpi: i32,
    pub smoothing: f32,
    pub accel_exponent: f32,
    pub menu_cursor_scale: f32,
    pub extended_range: bool,
}

/// Mirrors `MouseConfig::Normalize`.
///
/// Matches C++ `std::clamp` + `if (c != v)` semantics (including NaN: `c` stays
/// `NaN` and `changed` becomes `true`).
pub fn normalize_mouse_config(cfg: &mut MouseConfigTuning) -> bool {
    let mut changed = false;
    let clamp_f = |v: &mut f32, lo: f32, hi: f32, changed: &mut bool| {
        let c = cpp_clamp(*v, lo, hi);
        if c != *v {
            *v = c;
            *changed = true;
        }
    };
    let clamp_i = |v: &mut i32, lo: i32, hi: i32, changed: &mut bool| {
        let c = (*v).clamp(lo, hi);
        if c != *v {
            *v = c;
            *changed = true;
        }
    };

    let sens_lo = if cfg.extended_range { 0.05_f32 } else { 0.5_f32 };
    let sens_hi = if cfg.extended_range { 3.0_f32 } else { 2.0_f32 };
    clamp_f(&mut cfg.sensitivity_x, sens_lo, sens_hi, &mut changed);
    clamp_f(&mut cfg.sensitivity_y, sens_lo, sens_hi, &mut changed);

    clamp_f(&mut cfg.base_scale, 0.1_f32, 3.0_f32, &mut changed);
    clamp_i(&mut cfg.mouse_dpi, 100, 32000, &mut changed);
    clamp_i(&mut cfg.reference_dpi, 100, 32000, &mut changed);
    clamp_f(&mut cfg.smoothing, 0.0_f32, 0.95_f32, &mut changed);
    clamp_f(&mut cfg.accel_exponent, 1.0_f32, 2.0_f32, &mut changed);
    clamp_f(&mut cfg.menu_cursor_scale, 0.1_f32, 4.0_f32, &mut changed);

    changed
}

// --- GraphicsConfig ---

pub const GRAPHICS_PRESET_LOW: i32 = 0;
pub const GRAPHICS_PRESET_MEDIUM: i32 = 1;
pub const GRAPHICS_PRESET_HIGH: i32 = 2;
pub const GRAPHICS_PRESET_ULTRA: i32 = 3;
pub const GRAPHICS_PRESET_CUSTOM: i32 = 4;

pub const GRAPHICS_TIER_OFF: i32 = 0;
pub const GRAPHICS_TIER_LOW: i32 = 1;
pub const GRAPHICS_TIER_MEDIUM: i32 = 2;
pub const GRAPHICS_TIER_HIGH: i32 = 3;
pub const GRAPHICS_TIER_ULTRA: i32 = 4;
pub const GRAPHICS_TIER_EXTREME: i32 = 5;

pub const GRAPHICS_VSYNC_OFF: i32 = 0;
pub const GRAPHICS_VSYNC_ON: i32 = 1;
pub const GRAPHICS_VSYNC_ADAPTIVE: i32 = 2;

pub const GRAPHICS_CONFIG_VERSION: i32 = 2;

const GRAPHICS_ALLOWED_REFRESH_FPS: [i32; 6] = [30, 60, 90, 120, 144, 240];
const GRAPHICS_ALLOWED_FPS: [i32; 7] = [0, 30, 60, 90, 120, 144, 240];

/// `[terrain, objectLod, shadow, particles]` per preset (`Low`..=`Ultra`).
const GRAPHICS_TIER_BUNDLES: [[i32; 4]; 4] = [
    [GRAPHICS_TIER_LOW, GRAPHICS_TIER_LOW, GRAPHICS_TIER_OFF, GRAPHICS_TIER_OFF],
    [GRAPHICS_TIER_MEDIUM, GRAPHICS_TIER_MEDIUM, GRAPHICS_TIER_LOW, GRAPHICS_TIER_LOW],
    [GRAPHICS_TIER_HIGH, GRAPHICS_TIER_HIGH, GRAPHICS_TIER_MEDIUM, GRAPHICS_TIER_LOW],
    [GRAPHICS_TIER_ULTRA, GRAPHICS_TIER_ULTRA, GRAPHICS_TIER_HIGH, GRAPHICS_TIER_HIGH],
];

/// Subset of `GraphicsConfig` normalized by `GraphicsConfig::Normalize`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphicsConfigFields {
    pub quality_preset: i32,
    pub terrain_detail: i32,
    pub object_lod: i32,
    pub shadow_quality: i32,
    pub particles_quality: i32,
    pub vsync: i32,
    pub fps_cap: i32,
    pub render_scale: f32,
    pub msaa_samples: i32,
    pub brightness: f32,
    pub gamma: f32,
}

#[inline]
fn is_valid_graphics_tier(v: i32, allow_off: bool) -> bool {
    if allow_off && v == GRAPHICS_TIER_OFF {
        return true;
    }
    matches!(v, GRAPHICS_TIER_LOW | GRAPHICS_TIER_MEDIUM | GRAPHICS_TIER_HIGH | GRAPHICS_TIER_ULTRA)
}

#[inline]
fn is_valid_graphics_vsync(v: i32) -> bool {
    matches!(v, GRAPHICS_VSYNC_OFF | GRAPHICS_VSYNC_ON | GRAPHICS_VSYNC_ADAPTIVE)
}

#[inline]
fn is_allowed_graphics_fps(v: i32) -> bool {
    GRAPHICS_ALLOWED_FPS.contains(&v)
}

fn nearest_allowed_graphics_fps(v: i32) -> i32 {
    if v <= 0 {
        return 0;
    }
    let mut best = GRAPHICS_ALLOWED_FPS[0];
    let mut best_diff = v.wrapping_sub(best).wrapping_abs();
    for allowed in GRAPHICS_ALLOWED_FPS {
        let diff = v.wrapping_sub(allowed).wrapping_abs();
        if diff < best_diff {
            best = allowed;
            best_diff = diff;
        }
    }
    best
}

/// Mirrors `GraphicsConfig::FpsCapForRefreshRate`.
pub fn graphics_fps_cap_for_refresh_rate(refresh_hz: i32) -> i32 {
    const UNKNOWN_REFRESH_CAP: i32 = 144;
    if refresh_hz <= 0 {
        return UNKNOWN_REFRESH_CAP;
    }
    for allowed in GRAPHICS_ALLOWED_REFRESH_FPS {
        if allowed >= refresh_hz {
            return allowed;
        }
    }
    GRAPHICS_ALLOWED_REFRESH_FPS[GRAPHICS_ALLOWED_REFRESH_FPS.len() - 1]
}

/// Mirrors `GraphicsConfig::Migrate`.
pub fn migrate_graphics_config(
    version: &mut i32,
    gamma: &mut f32,
    fps_cap: &mut i32,
    refresh_hz: i32,
) -> bool {
    if *version >= GRAPHICS_CONFIG_VERSION {
        return false;
    }
    if *version < 1 && *gamma == 1.0_f32 {
        *gamma = 1.2_f32;
    }
    if *fps_cap == 0 {
        *fps_cap = graphics_fps_cap_for_refresh_rate(refresh_hz);
    }
    *version = GRAPHICS_CONFIG_VERSION;
    true
}

/// Mirrors `GraphicsConfig::PickPresetFromRam`.
pub fn pick_graphics_preset_from_ram(ram_mb: i32) -> i32 {
    if ram_mb <= 0 {
        return GRAPHICS_PRESET_HIGH;
    }
    if ram_mb < 4 * 1024 {
        return GRAPHICS_PRESET_LOW;
    }
    if ram_mb < 8 * 1024 {
        return GRAPHICS_PRESET_MEDIUM;
    }
    if ram_mb < 16 * 1024 {
        return GRAPHICS_PRESET_HIGH;
    }
    GRAPHICS_PRESET_ULTRA
}

/// Mirrors `GraphicsConfig::ApplyPresetToTiers`.
pub fn apply_graphics_preset_to_tiers(
    preset: i32,
    terrain_detail: &mut i32,
    object_lod: &mut i32,
    shadow_quality: &mut i32,
    particles_quality: &mut i32,
) {
    if !(GRAPHICS_PRESET_LOW..=GRAPHICS_PRESET_ULTRA).contains(&preset) {
        return;
    }
    let b = GRAPHICS_TIER_BUNDLES[preset as usize];
    *terrain_detail = b[0];
    *object_lod = b[1];
    *shadow_quality = b[2];
    *particles_quality = b[3];
}

/// Mirrors `GraphicsConfig::DerivePresetFromTiers`.
pub fn derive_graphics_preset_from_tiers(
    terrain_detail: i32,
    object_lod: i32,
    shadow_quality: i32,
    particles_quality: i32,
) -> i32 {
    for (p, b) in GRAPHICS_TIER_BUNDLES.iter().enumerate() {
        if terrain_detail == b[0]
            && object_lod == b[1]
            && shadow_quality == b[2]
            && particles_quality == b[3]
        {
            return p as i32;
        }
    }
    GRAPHICS_PRESET_CUSTOM
}

/// Mirrors `GraphicsConfig::Normalize`.
pub fn normalize_graphics_config(cfg: &mut GraphicsConfigFields) -> bool {
    let mut changed = false;

    if cfg.quality_preset < GRAPHICS_PRESET_LOW || cfg.quality_preset > GRAPHICS_PRESET_CUSTOM {
        cfg.quality_preset = derive_graphics_preset_from_tiers(
            cfg.terrain_detail,
            cfg.object_lod,
            cfg.shadow_quality,
            cfg.particles_quality,
        );
        changed = true;
    }

    if cfg.terrain_detail != GRAPHICS_TIER_EXTREME
        && !is_valid_graphics_tier(cfg.terrain_detail, false)
    {
        cfg.terrain_detail = GRAPHICS_TIER_ULTRA;
        changed = true;
    }
    if !is_valid_graphics_tier(cfg.object_lod, false) {
        cfg.object_lod = GRAPHICS_TIER_ULTRA;
        changed = true;
    }
    if !is_valid_graphics_tier(cfg.shadow_quality, true) {
        cfg.shadow_quality = GRAPHICS_TIER_HIGH;
        changed = true;
    }
    if !is_valid_graphics_tier(cfg.particles_quality, true) {
        cfg.particles_quality = GRAPHICS_TIER_HIGH;
        changed = true;
    }

    if !is_valid_graphics_vsync(cfg.vsync) {
        cfg.vsync = GRAPHICS_VSYNC_ON;
        changed = true;
    }
    if !is_allowed_graphics_fps(cfg.fps_cap) {
        cfg.fps_cap = nearest_allowed_graphics_fps(cfg.fps_cap);
        changed = true;
    }

    let mut clamp_f = |v: &mut f32, lo: f32, hi: f32| {
        let c = cpp_clamp(*v, lo, hi);
        if c != *v {
            *v = c;
            changed = true;
        }
    };
    clamp_f(&mut cfg.brightness, 0.4_f32, 1.8_f32);
    clamp_f(&mut cfg.gamma, 0.5_f32, 2.3_f32);
    clamp_f(&mut cfg.render_scale, 1.0_f32, 2.0_f32);

    if !matches!(cfg.msaa_samples, 0 | 2 | 4 | 8) {
        cfg.msaa_samples = if cfg.msaa_samples >= 8 {
            8
        } else if cfg.msaa_samples >= 4 {
            4
        } else if cfg.msaa_samples >= 2 {
            2
        } else {
            0
        };
        changed = true;
    }

    changed
}

/// Mirrors `TerrainGridForTier` (`GraphicsApply.cpp`).
#[inline]
pub fn graphics_terrain_grid_for_tier(tier: i32) -> f32 {
    match tier {
        GRAPHICS_TIER_LOW => 50.0_f32,
        GRAPHICS_TIER_MEDIUM => 25.0_f32,
        GRAPHICS_TIER_HIGH => 12.5_f32,
        GRAPHICS_TIER_ULTRA => 6.25_f32,
        GRAPHICS_TIER_EXTREME => 3.125_f32,
        _ => 6.25_f32,
    }
}

/// Mirrors `ObjectLodTierToBias` (`GraphicsApply.cpp`).
#[inline]
pub fn graphics_object_lod_tier_to_bias(tier: i32) -> f32 {
    match tier {
        GRAPHICS_TIER_LOW => 0.5_f32,
        GRAPHICS_TIER_MEDIUM => 0.75_f32,
        GRAPHICS_TIER_HIGH => 1.0_f32,
        GRAPHICS_TIER_ULTRA => 2.0_f32,
        _ => 1.0_f32,
    }
}

/// Mirrors `VsyncToInterval` (`GraphicsApply.cpp`).
#[inline]
pub fn graphics_vsync_to_interval(mode: i32) -> i32 {
    match mode {
        GRAPHICS_VSYNC_OFF => 0,
        GRAPHICS_VSYNC_ON => 1,
        GRAPHICS_VSYNC_ADAPTIVE => -1,
        _ => 1,
    }
}

// --- DisplayConfig ---

pub const DISPLAY_WINDOW_MODE_FULLSCREEN: i32 = 0;
pub const DISPLAY_WINDOW_MODE_BORDERLESS: i32 = 1;
pub const DISPLAY_WINDOW_MODE_WINDOWED: i32 = 2;

pub const DISPLAY_STYLE_MODERN: i32 = 0;
pub const DISPLAY_STYLE_LEGACY: i32 = 1;
pub const DISPLAY_STYLE_COUNT: i32 = 2;

pub const ULTRAWIDE_CLAMP_OFF: i32 = 0;
pub const ULTRAWIDE_CLAMP_21X9: i32 = 1;
pub const ULTRAWIDE_CLAMP_16X9: i32 = 2;
pub const ULTRAWIDE_CLAMP_COUNT: i32 = 3;

pub const ASPECT_PRESET_AUTO: i32 = 0;

/// Curated window sizes offered in `Windowed` mode (`DisplayConfig::WindowedSizes`).
pub const DISPLAY_WINDOWED_SIZES: [(i32, i32); 7] =
    [(800, 600), (1024, 768), (1280, 720), (1280, 800), (1366, 768), (1600, 900), (1920, 1080)];

/// Mirrors `MigrateLegacyDisplayStyle` in `DisplayConfig.cpp`.
#[inline]
pub fn migrate_legacy_display_style(has_legacy_aspect_policy: bool, legacy_preset: i32) -> i32 {
    if !has_legacy_aspect_policy {
        return DISPLAY_STYLE_MODERN;
    }
    if legacy_preset == ASPECT_PRESET_AUTO {
        DISPLAY_STYLE_MODERN
    } else {
        DISPLAY_STYLE_LEGACY
    }
}

/// Mirrors `DisplayConfig::IsWindowedSize`.
#[inline]
pub fn is_display_windowed_size(w: i32, h: i32) -> bool {
    DISPLAY_WINDOWED_SIZES.contains(&(w, h))
}

/// First stage of `DisplayConfig::Normalize`: clamps `monitor` and `window_mode`.
/// Returns `(monitor, window_mode, changed)`.
#[inline]
pub fn normalize_display_monitor_and_mode(
    monitor: i32,
    monitor_count: i32,
    window_mode: i32,
) -> (i32, i32, bool) {
    let mut changed = false;
    let mut m = monitor;
    if m < 0 || m >= monitor_count {
        m = 0;
        changed = true;
    }
    let mut wm = window_mode;
    if wm != DISPLAY_WINDOW_MODE_FULLSCREEN
        && wm != DISPLAY_WINDOW_MODE_BORDERLESS
        && wm != DISPLAY_WINDOW_MODE_WINDOWED
    {
        wm = DISPLAY_WINDOW_MODE_BORDERLESS;
        changed = true;
    }
    (m, wm, changed)
}

/// Second stage of `DisplayConfig::Normalize`: validates `(res_w, res_h)` against
/// `listed_resolutions` (empty slice means "any") and, in `Windowed` mode, curated sizes.
/// Returns `(res_w, res_h, changed)`.
pub fn normalize_display_resolution(
    window_mode: i32,
    res_w: i32,
    res_h: i32,
    listed_resolutions: &[(i32, i32)],
) -> (i32, i32, bool) {
    if res_w == 0 && res_h == 0 {
        return (0, 0, false);
    }
    let listed = listed_resolutions.is_empty()
        || listed_resolutions.contains(&(res_w, res_h))
        || (window_mode == DISPLAY_WINDOW_MODE_WINDOWED && is_display_windowed_size(res_w, res_h));
    if res_w <= 0 || res_h <= 0 || !listed {
        (0, 0, true)
    } else {
        (res_w, res_h, false)
    }
}

/// Third stage of `DisplayConfig::Normalize`: validates `refresh_rate` against `listed_rates`
/// (empty slice means "any"), `display_style`, and `ultrawide_clamp`.
/// Returns `(refresh_rate, display_style, ultrawide_clamp, changed)`.
pub fn normalize_display_refresh_and_aspect(
    refresh_rate: i32,
    listed_rates: &[i32],
    display_style: i32,
    ultrawide_clamp: i32,
) -> (i32, i32, i32, bool) {
    let mut changed = false;
    let mut rr = refresh_rate;
    if rr != 0 {
        let listed = listed_rates.is_empty() || listed_rates.contains(&rr);
        if rr < 0 || !listed {
            rr = 0;
            changed = true;
        }
    }
    let mut ds = display_style;
    if !(DISPLAY_STYLE_MODERN..DISPLAY_STYLE_COUNT).contains(&ds) {
        ds = DISPLAY_STYLE_MODERN;
        changed = true;
    }
    let mut uw = ultrawide_clamp;
    if !(ULTRAWIDE_CLAMP_OFF..ULTRAWIDE_CLAMP_COUNT).contains(&uw) {
        uw = ULTRAWIDE_CLAMP_21X9;
        changed = true;
    }
    (rr, ds, uw, changed)
}

// --- DisplayStartupOverrides ---

/// Mirrors `DisplayStartupOverrides` (`DisplayStartupOverrides.hpp`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisplayStartupOverrides {
    pub window_mode: Option<i32>,
    pub resolution_width: Option<i32>,
    pub resolution_height: Option<i32>,
}

/// Mirrors `DisplayStartupOverrideRequest` (`DisplayStartupOverrides.hpp`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayStartupOverrideRequest {
    pub window_flag_explicit: bool,
    pub window_mode: Option<i32>,
    pub resolution_width: Option<i32>,
    pub resolution_height: Option<i32>,
    pub default_window_width: i32,
    pub default_window_height: i32,
}

impl Default for DisplayStartupOverrideRequest {
    fn default() -> Self {
        Self {
            window_flag_explicit: false,
            window_mode: None,
            resolution_width: None,
            resolution_height: None,
            default_window_width: 800,
            default_window_height: 600,
        }
    }
}

/// Mirrors `BuildDisplayStartupOverrides` (`DisplayStartupOverrides.hpp`).
pub fn build_display_startup_overrides(
    request: &DisplayStartupOverrideRequest,
) -> DisplayStartupOverrides {
    let mut overrides = DisplayStartupOverrides {
        window_mode: request.window_mode,
        resolution_width: request.resolution_width,
        resolution_height: request.resolution_height,
    };
    if request.window_flag_explicit {
        if overrides.resolution_width.is_none() {
            overrides.resolution_width = Some(request.default_window_width);
        }
        if overrides.resolution_height.is_none() {
            overrides.resolution_height = Some(request.default_window_height);
        }
    }
    overrides
}

/// Mirrors `ApplyDisplayStartupOverrides` (`DisplayStartupOverrides.hpp`).
pub fn apply_display_startup_overrides(
    window_mode: &mut i32,
    resolution_width: &mut i32,
    resolution_height: &mut i32,
    overrides: &DisplayStartupOverrides,
) -> bool {
    let mut changed = false;
    if let Some(wm) = overrides.window_mode {
        if *window_mode != wm {
            *window_mode = wm;
            changed = true;
        }
    }
    if let Some(rw) = overrides.resolution_width {
        if *resolution_width != rw {
            *resolution_width = rw;
            changed = true;
        }
    }
    if let Some(rh) = overrides.resolution_height {
        if *resolution_height != rh {
            *resolution_height = rh;
            changed = true;
        }
    }
    changed
}

// --- GameSettingsConfig ---

pub const K_DEFAULT_VIEW_DISTANCE: f32 = 900.0;
pub const K_MIN_VIEW_DISTANCE: f32 = 100.0;
pub const K_MAX_VIEW_DISTANCE: f32 = 5000.0;

/// Mirrors `ClampPreferredViewDistance` (`GameSettingsConfig.cpp`).
///
/// Non-finite values (`NaN`, `+inf`, `-inf`) fall back to `900.0f`; finite
/// values saturate to `[kMinViewDistance, kMaxViewDistance]`.
#[inline]
pub fn clamp_preferred_view_distance(distance: f32) -> f32 {
    if !distance.is_finite() {
        return K_DEFAULT_VIEW_DISTANCE;
    }
    distance.clamp(K_MIN_VIEW_DISTANCE, K_MAX_VIEW_DISTANCE)
}

// --- ControlsConfig & ContextControlsConfig ---

pub const INPUT_DEVICE_KEYBOARD: i32 = 0x0000_0000;
pub const INPUT_DEVICE_MOUSE: i32 = 0x0001_0000;
pub const K_CONTEXT_CONTROLS_VERSION: i32 = 3;

/// Mirrors `IsKbmCode` (`ControlsConfig.cpp`).
///
/// True if `packed_code` is non-negative and its device class matches
/// `device_keyboard` or `device_mouse`.
#[inline]
pub fn is_kbm_code(
    packed_code: i32,
    device_mask: i32,
    device_keyboard: i32,
    device_mouse: i32,
) -> bool {
    if packed_code < 0 {
        return false;
    }
    let dev = packed_code & device_mask;
    dev == device_keyboard || dev == device_mouse
}

/// Mirrors modifier list pad/truncate in `ControlsConfig::Load` (`ControlsConfig.cpp`).
///
/// Pads with `-1` when `mods.len() < target_len` and truncates when longer.
pub fn normalize_modifier_list(mods: &mut Vec<i32>, target_len: usize) {
    while mods.len() < target_len {
        mods.push(-1);
    }
    if mods.len() > target_len {
        mods.truncate(target_len);
    }
}

/// Mirrors the modifier emission check in `ControlsConfig::Save` (`ControlsConfig.cpp`).
#[inline]
pub fn has_any_modifier(mods: &[i32]) -> bool {
    mods.iter().any(|&m| m >= 0)
}

/// Mirrors `ContextPrefix` (`ContextControlsConfig.cpp`).
///
/// Returns a NUL-terminated static C string matching all 13 `InputContext`
/// enum values (`0..=12`), or `b"ctxUnknown\0"` for anything else.
#[inline]
pub fn context_controls_prefix(ctx: i32) -> &'static [u8] {
    match ctx {
        0 => b"ctxMenu\0",
        1 => b"ctxInfantry\0",
        2 => b"ctxCarDriver\0",
        3 => b"ctxTankDriver\0",
        4 => b"ctxTankGunner\0",
        5 => b"ctxHeliPilot\0",
        6 => b"ctxPlanePilot\0",
        7 => b"ctxShipDriver\0",
        8 => b"ctxGunner\0",
        9 => b"ctxSpectator\0",
        10 => b"ctxMap\0",
        11 => b"ctxChat\0",
        12 => b"ctxEditor\0",
        _ => b"ctxUnknown\0",
    }
}

/// Mirrors `version < kContextControlsVersion` in `ContextControlsConfig::Load`.
#[inline]
pub fn should_seed_context_defaults(version: i32) -> bool {
    version < K_CONTEXT_CONTROLS_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamepad_code_classification() {
        assert!(!is_gamepad_code(-1));
        assert!(!is_gamepad_code(0x0000_0001)); // keyboard
        assert!(!is_gamepad_code(0x0001_0001)); // mouse
        assert!(is_gamepad_code(INPUT_DEVICE_STICK));
        assert!(is_gamepad_code(INPUT_DEVICE_STICK_AXIS | 3));
        assert!(is_gamepad_code(INPUT_DEVICE_STICK_POV | 0x8000));
        assert!(!is_gamepad_code(0x0005_0000));
    }

    #[test]
    fn gamepad_normalize_clamps_and_handles_nan_inf() {
        let (mut ds, mut dt, mut ls) = (0.21_f32, 0.10_f32, 1.0_f32);
        assert!(!normalize_gamepad_config(&mut ds, &mut dt, &mut ls));

        let (mut ds, mut dt, mut ls) = (-0.5_f32, f32::INFINITY, 0.0_f32);
        assert!(normalize_gamepad_config(&mut ds, &mut dt, &mut ls));
        assert_eq!(ds, 0.0);
        assert_eq!(dt, 0.5);
        assert_eq!(ls, 0.1);

        let (mut ds, mut dt, mut ls) = (f32::NAN, 0.2_f32, 9.0_f32);
        assert!(normalize_gamepad_config(&mut ds, &mut dt, &mut ls));
        assert!(ds.is_nan());
        assert_eq!(dt, 0.2);
        assert_eq!(ls, 5.0);
    }

    #[test]
    fn audio_volume_normalize() {
        let (mut m, mut e, mut s) = (0, 50, 100);
        assert!(!normalize_audio_volumes(&mut m, &mut e, &mut s));

        let (mut m, mut e, mut s) = (-10, 50, 150);
        assert!(normalize_audio_volumes(&mut m, &mut e, &mut s));
        assert_eq!((m, e, s), (0, 50, 100));
    }

    #[test]
    fn view_distance_resolver_defaults_and_clamps() {
        let limits = ViewDistanceLimits::default();
        let d = resolve_view_distances(900.0, false, Some(2000.0), &limits);
        assert_eq!(d.view, 900.0);
        assert_eq!(d.objects, 900.0 * (600.0_f32 / 900.0_f32));
        assert_eq!(d.shadows, 900.0 * (250.0_f32 / 900.0_f32));

        let m = resolve_view_distances(900.0, true, Some(2000.0), &limits);
        assert_eq!(m.view, 2000.0);
        assert_eq!(m.shadows, 500.0);

        let low = derive_view_distances(10.0, &limits);
        assert_eq!(low.view, 100.0);
        assert_eq!(low.objects, 100.0);
        assert_eq!(low.shadows, 50.0);

        let high = derive_view_distances(99999.0, &limits);
        assert_eq!(high.view, 5000.0);
        assert_eq!(high.objects, 3000.0);
        assert_eq!(high.shadows, 500.0);

        let nan_v = effective_view(f32::NAN, false, None, &limits);
        assert!(nan_v.is_nan());

        // Custom limits where minShadow > objects: shadows capped by objects last.
        let tight = ViewDistanceLimits { min_shadow: 200.0, object_cap: 150.0, ..limits };
        let t = derive_view_distances(1000.0, &tight);
        assert_eq!(t.objects, 150.0);
        assert_eq!(t.shadows, 150.0);
    }

    #[test]
    fn mouse_config_migrate_and_normalize() {
        assert_eq!(migrate_mouse_sensitivity(1.0, 1.5, 1.5), 1.0);
        assert_eq!(migrate_mouse_sensitivity(1.0, 1.5, 0.75), 2.0);
        assert_eq!(migrate_mouse_sensitivity(1.25, 1.5, 0.0), 1.25);
        assert_eq!(migrate_mouse_sensitivity(1.25, 1.5, -2.0), 1.25);
        assert!(migrate_mouse_sensitivity(1.0, 1.5, f32::NAN).is_nan());

        let mut ok = MouseConfigTuning {
            sensitivity_x: 1.0,
            sensitivity_y: 1.0,
            base_scale: 1.5,
            mouse_dpi: 1600,
            reference_dpi: 1600,
            smoothing: 0.0,
            accel_exponent: 1.0,
            menu_cursor_scale: 1.0,
            extended_range: false,
        };
        assert!(!normalize_mouse_config(&mut ok));

        let mut clamp_std = MouseConfigTuning {
            sensitivity_x: 0.1,
            sensitivity_y: 2.5,
            base_scale: 0.0,
            mouse_dpi: 50,
            reference_dpi: 64000,
            smoothing: 1.5,
            accel_exponent: 0.5,
            menu_cursor_scale: 9.0,
            extended_range: false,
        };
        assert!(normalize_mouse_config(&mut clamp_std));
        assert_eq!(clamp_std.sensitivity_x, 0.5);
        assert_eq!(clamp_std.sensitivity_y, 2.0);
        assert_eq!(clamp_std.base_scale, 0.1);
        assert_eq!(clamp_std.mouse_dpi, 100);
        assert_eq!(clamp_std.reference_dpi, 32000);
        assert_eq!(clamp_std.smoothing, 0.95);
        assert_eq!(clamp_std.accel_exponent, 1.0);
        assert_eq!(clamp_std.menu_cursor_scale, 4.0);

        let mut ext = MouseConfigTuning {
            sensitivity_x: 0.01,
            sensitivity_y: 2.5,
            extended_range: true,
            ..ok
        };
        assert!(normalize_mouse_config(&mut ext));
        assert_eq!(ext.sensitivity_x, 0.05);
        assert_eq!(ext.sensitivity_y, 2.5);

        let mut nan_cfg = MouseConfigTuning { sensitivity_x: f32::NAN, ..ok };
        assert!(normalize_mouse_config(&mut nan_cfg));
        assert!(nan_cfg.sensitivity_x.is_nan());
    }

    #[test]
    fn graphics_config_helpers_and_normalize() {
        assert_eq!(graphics_fps_cap_for_refresh_rate(0), 144);
        assert_eq!(graphics_fps_cap_for_refresh_rate(-60), 144);
        assert_eq!(graphics_fps_cap_for_refresh_rate(29), 30);
        assert_eq!(graphics_fps_cap_for_refresh_rate(60), 60);
        assert_eq!(graphics_fps_cap_for_refresh_rate(75), 90);
        assert_eq!(graphics_fps_cap_for_refresh_rate(165), 240);
        assert_eq!(graphics_fps_cap_for_refresh_rate(360), 240);

        let (mut ver, mut gamma, mut fps) = (0, 1.0_f32, 0);
        assert!(migrate_graphics_config(&mut ver, &mut gamma, &mut fps, 75));
        assert_eq!((ver, gamma, fps), (GRAPHICS_CONFIG_VERSION, 1.2, 90));
        assert!(!migrate_graphics_config(&mut ver, &mut gamma, &mut fps, 60));

        let (mut ver, mut gamma, mut fps) = (1, 1.0_f32, 0);
        assert!(migrate_graphics_config(&mut ver, &mut gamma, &mut fps, 0));
        assert_eq!((ver, gamma, fps), (GRAPHICS_CONFIG_VERSION, 1.0, 144));

        assert_eq!(pick_graphics_preset_from_ram(0), GRAPHICS_PRESET_HIGH);
        assert_eq!(pick_graphics_preset_from_ram(-1024), GRAPHICS_PRESET_HIGH);
        assert_eq!(pick_graphics_preset_from_ram(4095), GRAPHICS_PRESET_LOW);
        assert_eq!(pick_graphics_preset_from_ram(4096), GRAPHICS_PRESET_MEDIUM);
        assert_eq!(pick_graphics_preset_from_ram(8192), GRAPHICS_PRESET_HIGH);
        assert_eq!(pick_graphics_preset_from_ram(16384), GRAPHICS_PRESET_ULTRA);

        let (mut t, mut o, mut s, mut p) = (9, 9, 9, 9);
        apply_graphics_preset_to_tiers(GRAPHICS_PRESET_MEDIUM, &mut t, &mut o, &mut s, &mut p);
        assert_eq!(
            (t, o, s, p),
            (GRAPHICS_TIER_MEDIUM, GRAPHICS_TIER_MEDIUM, GRAPHICS_TIER_LOW, GRAPHICS_TIER_LOW)
        );
        assert_eq!(derive_graphics_preset_from_tiers(t, o, s, p), GRAPHICS_PRESET_MEDIUM);
        apply_graphics_preset_to_tiers(GRAPHICS_PRESET_CUSTOM, &mut t, &mut o, &mut s, &mut p);
        assert_eq!(derive_graphics_preset_from_tiers(t, o, s, p), GRAPHICS_PRESET_MEDIUM);
        assert_eq!(derive_graphics_preset_from_tiers(5, 4, 3, 3), GRAPHICS_PRESET_CUSTOM);

        let mut cfg = GraphicsConfigFields {
            quality_preset: 99,
            terrain_detail: GRAPHICS_TIER_OFF,
            object_lod: GRAPHICS_TIER_EXTREME,
            shadow_quality: GRAPHICS_TIER_EXTREME,
            particles_quality: -1,
            vsync: 42,
            fps_cap: 75, // tie between 60 and 90 -> picks 60
            render_scale: 0.5,
            msaa_samples: 6,
            brightness: 5.0,
            gamma: f32::NAN,
        };
        assert!(normalize_graphics_config(&mut cfg));
        assert_eq!(cfg.quality_preset, GRAPHICS_PRESET_CUSTOM);
        assert_eq!(cfg.terrain_detail, GRAPHICS_TIER_ULTRA);
        assert_eq!(cfg.object_lod, GRAPHICS_TIER_ULTRA);
        assert_eq!(cfg.shadow_quality, GRAPHICS_TIER_HIGH);
        assert_eq!(cfg.particles_quality, GRAPHICS_TIER_HIGH);
        assert_eq!(cfg.vsync, GRAPHICS_VSYNC_ON);
        assert_eq!(cfg.fps_cap, 60);
        assert_eq!(cfg.render_scale, 1.0);
        assert_eq!(cfg.msaa_samples, 4);
        assert_eq!(cfg.brightness, 1.8);
        assert!(cfg.gamma.is_nan());

        // Extreme terrain detail is valid; Off is valid for shadow and particles.
        let mut valid_edge = GraphicsConfigFields {
            quality_preset: GRAPHICS_PRESET_CUSTOM,
            terrain_detail: GRAPHICS_TIER_EXTREME,
            object_lod: GRAPHICS_TIER_LOW,
            shadow_quality: GRAPHICS_TIER_OFF,
            particles_quality: GRAPHICS_TIER_OFF,
            vsync: GRAPHICS_VSYNC_ADAPTIVE,
            fps_cap: 0,
            render_scale: 2.0,
            msaa_samples: 8,
            brightness: 0.4,
            gamma: 2.3,
        };
        assert!(!normalize_graphics_config(&mut valid_edge));
    }

    #[test]
    fn display_config_helpers_and_normalize() {
        assert_eq!(migrate_legacy_display_style(false, 1), DISPLAY_STYLE_MODERN);
        assert_eq!(migrate_legacy_display_style(true, ASPECT_PRESET_AUTO), DISPLAY_STYLE_MODERN);
        assert_eq!(migrate_legacy_display_style(true, 1), DISPLAY_STYLE_LEGACY);
        assert_eq!(migrate_legacy_display_style(true, 99), DISPLAY_STYLE_LEGACY);

        assert!(is_display_windowed_size(800, 600));
        assert!(is_display_windowed_size(1920, 1080));
        assert!(!is_display_windowed_size(2560, 1440));
        assert!(!is_display_windowed_size(0, 0));

        assert_eq!(
            normalize_display_monitor_and_mode(1, 2, DISPLAY_WINDOW_MODE_FULLSCREEN),
            (1, DISPLAY_WINDOW_MODE_FULLSCREEN, false)
        );
        assert_eq!(
            normalize_display_monitor_and_mode(-1, 2, DISPLAY_WINDOW_MODE_WINDOWED),
            (0, DISPLAY_WINDOW_MODE_WINDOWED, true)
        );
        assert_eq!(
            normalize_display_monitor_and_mode(2, 2, 99),
            (0, DISPLAY_WINDOW_MODE_BORDERLESS, true)
        );
        assert_eq!(
            normalize_display_monitor_and_mode(0, 0, DISPLAY_WINDOW_MODE_BORDERLESS),
            (0, DISPLAY_WINDOW_MODE_BORDERLESS, true)
        );

        assert_eq!(
            normalize_display_resolution(DISPLAY_WINDOW_MODE_FULLSCREEN, 0, 0, &[(1920, 1080)]),
            (0, 0, false)
        );
        // Empty list means "any", but negative/half-zero still resets.
        assert_eq!(
            normalize_display_resolution(DISPLAY_WINDOW_MODE_FULLSCREEN, 2560, 1440, &[]),
            (2560, 1440, false)
        );
        assert_eq!(
            normalize_display_resolution(DISPLAY_WINDOW_MODE_FULLSCREEN, 1920, 0, &[]),
            (0, 0, true)
        );
        assert_eq!(
            normalize_display_resolution(DISPLAY_WINDOW_MODE_FULLSCREEN, -800, 600, &[]),
            (0, 0, true)
        );
        // Curated size allowed in Windowed mode even if unlisted.
        assert_eq!(
            normalize_display_resolution(DISPLAY_WINDOW_MODE_WINDOWED, 800, 600, &[(1920, 1080)]),
            (800, 600, false)
        );
        assert_eq!(
            normalize_display_resolution(DISPLAY_WINDOW_MODE_FULLSCREEN, 800, 600, &[(1920, 1080)]),
            (0, 0, true)
        );

        assert_eq!(
            normalize_display_refresh_and_aspect(
                0,
                &[60, 144],
                DISPLAY_STYLE_LEGACY,
                ULTRAWIDE_CLAMP_16X9
            ),
            (0, DISPLAY_STYLE_LEGACY, ULTRAWIDE_CLAMP_16X9, false)
        );
        assert_eq!(
            normalize_display_refresh_and_aspect(
                144,
                &[60, 144],
                DISPLAY_STYLE_MODERN,
                ULTRAWIDE_CLAMP_OFF
            ),
            (144, DISPLAY_STYLE_MODERN, ULTRAWIDE_CLAMP_OFF, false)
        );
        assert_eq!(
            normalize_display_refresh_and_aspect(75, &[], -1, 99),
            (75, DISPLAY_STYLE_MODERN, ULTRAWIDE_CLAMP_21X9, true)
        );
        assert_eq!(
            normalize_display_refresh_and_aspect(75, &[60, 144], DISPLAY_STYLE_COUNT, -1),
            (0, DISPLAY_STYLE_MODERN, ULTRAWIDE_CLAMP_21X9, true)
        );
        assert_eq!(
            normalize_display_refresh_and_aspect(-60, &[], DISPLAY_STYLE_MODERN, 1),
            (0, DISPLAY_STYLE_MODERN, 1, true)
        );
    }

    #[test]
    fn display_startup_overrides_build_and_apply() {
        let req_empty = DisplayStartupOverrideRequest::default();
        let o_empty = build_display_startup_overrides(&req_empty);
        assert_eq!(o_empty, DisplayStartupOverrides::default());

        let req_explicit = DisplayStartupOverrideRequest {
            window_flag_explicit: true,
            window_mode: Some(DISPLAY_WINDOW_MODE_WINDOWED),
            resolution_width: None,
            resolution_height: None,
            default_window_width: 1024,
            default_window_height: 768,
        };
        let o_explicit = build_display_startup_overrides(&req_explicit);
        assert_eq!(o_explicit.window_mode, Some(DISPLAY_WINDOW_MODE_WINDOWED));
        assert_eq!(o_explicit.resolution_width, Some(1024));
        assert_eq!(o_explicit.resolution_height, Some(768));

        // Explicit width/height are preserved even when window_flag_explicit is true.
        let req_partial = DisplayStartupOverrideRequest {
            window_flag_explicit: true,
            window_mode: None,
            resolution_width: Some(1280),
            resolution_height: None,
            default_window_width: 800,
            default_window_height: 600,
        };
        let o_partial = build_display_startup_overrides(&req_partial);
        assert_eq!(o_partial.window_mode, None);
        assert_eq!(o_partial.resolution_width, Some(1280));
        assert_eq!(o_partial.resolution_height, Some(600));

        // Apply: no-op when values already match.
        let (mut wm, mut rw, mut rh) = (DISPLAY_WINDOW_MODE_WINDOWED, 1024, 768);
        assert!(!apply_display_startup_overrides(&mut wm, &mut rw, &mut rh, &o_explicit));
        assert_eq!((wm, rw, rh), (DISPLAY_WINDOW_MODE_WINDOWED, 1024, 768));

        // Apply: updates only present differing fields.
        let (mut wm, mut rw, mut rh) = (DISPLAY_WINDOW_MODE_FULLSCREEN, 1920, 600);
        assert!(apply_display_startup_overrides(&mut wm, &mut rw, &mut rh, &o_partial));
        assert_eq!((wm, rw, rh), (DISPLAY_WINDOW_MODE_FULLSCREEN, 1280, 600));

        // Apply: empty overrides never mutate.
        assert!(!apply_display_startup_overrides(&mut wm, &mut rw, &mut rh, &o_empty));
        assert_eq!((wm, rw, rh), (DISPLAY_WINDOW_MODE_FULLSCREEN, 1280, 600));
    }

    #[test]
    fn clamp_preferred_view_distance_edge_cases() {
        assert_eq!(clamp_preferred_view_distance(f32::NAN), K_DEFAULT_VIEW_DISTANCE);
        assert_eq!(clamp_preferred_view_distance(f32::INFINITY), K_DEFAULT_VIEW_DISTANCE);
        assert_eq!(clamp_preferred_view_distance(f32::NEG_INFINITY), K_DEFAULT_VIEW_DISTANCE);
        assert_eq!(clamp_preferred_view_distance(0.0), K_MIN_VIEW_DISTANCE);
        assert_eq!(clamp_preferred_view_distance(-0.0), K_MIN_VIEW_DISTANCE);
        assert_eq!(clamp_preferred_view_distance(-500.0), K_MIN_VIEW_DISTANCE);
        assert_eq!(clamp_preferred_view_distance(99.9), K_MIN_VIEW_DISTANCE);
        assert_eq!(clamp_preferred_view_distance(100.0), 100.0);
        assert_eq!(clamp_preferred_view_distance(1234.5), 1234.5);
        assert_eq!(clamp_preferred_view_distance(5000.0), 5000.0);
        assert_eq!(clamp_preferred_view_distance(5000.1), K_MAX_VIEW_DISTANCE);
        assert_eq!(clamp_preferred_view_distance(100_000.0), K_MAX_VIEW_DISTANCE);
    }

    #[test]
    fn controls_config_kbm_and_modifiers() {
        assert!(!is_kbm_code(-1, INPUT_DEVICE_MASK, INPUT_DEVICE_KEYBOARD, INPUT_DEVICE_MOUSE));
        assert!(is_kbm_code(
            0x0000_001e,
            INPUT_DEVICE_MASK,
            INPUT_DEVICE_KEYBOARD,
            INPUT_DEVICE_MOUSE
        ));
        assert!(is_kbm_code(
            INPUT_DEVICE_MOUSE | 2,
            INPUT_DEVICE_MASK,
            INPUT_DEVICE_KEYBOARD,
            INPUT_DEVICE_MOUSE
        ));
        assert!(!is_kbm_code(
            INPUT_DEVICE_STICK,
            INPUT_DEVICE_MASK,
            INPUT_DEVICE_KEYBOARD,
            INPUT_DEVICE_MOUSE
        ));
        assert!(!is_kbm_code(
            INPUT_DEVICE_STICK_AXIS | 1,
            INPUT_DEVICE_MASK,
            INPUT_DEVICE_KEYBOARD,
            INPUT_DEVICE_MOUSE
        ));
        assert!(!is_kbm_code(
            INPUT_DEVICE_STICK_POV | 4,
            INPUT_DEVICE_MASK,
            INPUT_DEVICE_KEYBOARD,
            INPUT_DEVICE_MOUSE
        ));

        let mut mods = vec![42];
        normalize_modifier_list(&mut mods, 4);
        assert_eq!(mods, vec![42, -1, -1, -1]);
        normalize_modifier_list(&mut mods, 2);
        assert_eq!(mods, vec![42, -1]);
        normalize_modifier_list(&mut mods, 0);
        assert!(mods.is_empty());

        assert!(!has_any_modifier(&[]));
        assert!(!has_any_modifier(&[-1, -2, i32::MIN]));
        assert!(has_any_modifier(&[-1, 0]));
        assert!(has_any_modifier(&[15]));
    }

    #[test]
    fn context_controls_prefix_and_seed_defaults() {
        let expected: &[(i32, &[u8])] = &[
            (0, b"ctxMenu\0"),
            (1, b"ctxInfantry\0"),
            (2, b"ctxCarDriver\0"),
            (3, b"ctxTankDriver\0"),
            (4, b"ctxTankGunner\0"),
            (5, b"ctxHeliPilot\0"),
            (6, b"ctxPlanePilot\0"),
            (7, b"ctxShipDriver\0"),
            (8, b"ctxGunner\0"),
            (9, b"ctxSpectator\0"),
            (10, b"ctxMap\0"),
            (11, b"ctxChat\0"),
            (12, b"ctxEditor\0"),
            (13, b"ctxUnknown\0"),
            (-1, b"ctxUnknown\0"),
            (999, b"ctxUnknown\0"),
        ];
        for &(ctx, prefix) in expected {
            assert_eq!(context_controls_prefix(ctx), prefix);
        }

        assert!(should_seed_context_defaults(-1));
        assert!(should_seed_context_defaults(0));
        assert!(should_seed_context_defaults(2));
        assert!(!should_seed_context_defaults(3));
        assert!(!should_seed_context_defaults(4));
    }

    #[test]
    fn graphics_apply_tier_and_vsync_mappings() {
        assert_eq!(graphics_terrain_grid_for_tier(GRAPHICS_TIER_LOW), 50.0_f32);
        assert_eq!(graphics_terrain_grid_for_tier(GRAPHICS_TIER_MEDIUM), 25.0_f32);
        assert_eq!(graphics_terrain_grid_for_tier(GRAPHICS_TIER_HIGH), 12.5_f32);
        assert_eq!(graphics_terrain_grid_for_tier(GRAPHICS_TIER_ULTRA), 6.25_f32);
        assert_eq!(graphics_terrain_grid_for_tier(GRAPHICS_TIER_EXTREME), 3.125_f32);
        assert_eq!(graphics_terrain_grid_for_tier(GRAPHICS_TIER_OFF), 6.25_f32);
        assert_eq!(graphics_terrain_grid_for_tier(-1), 6.25_f32);
        assert_eq!(graphics_terrain_grid_for_tier(99), 6.25_f32);

        assert_eq!(graphics_object_lod_tier_to_bias(GRAPHICS_TIER_LOW), 0.5_f32);
        assert_eq!(graphics_object_lod_tier_to_bias(GRAPHICS_TIER_MEDIUM), 0.75_f32);
        assert_eq!(graphics_object_lod_tier_to_bias(GRAPHICS_TIER_HIGH), 1.0_f32);
        assert_eq!(graphics_object_lod_tier_to_bias(GRAPHICS_TIER_ULTRA), 2.0_f32);
        assert_eq!(graphics_object_lod_tier_to_bias(GRAPHICS_TIER_EXTREME), 1.0_f32);
        assert_eq!(graphics_object_lod_tier_to_bias(GRAPHICS_TIER_OFF), 1.0_f32);
        assert_eq!(graphics_object_lod_tier_to_bias(-1), 1.0_f32);

        assert_eq!(graphics_vsync_to_interval(GRAPHICS_VSYNC_OFF), 0);
        assert_eq!(graphics_vsync_to_interval(GRAPHICS_VSYNC_ON), 1);
        assert_eq!(graphics_vsync_to_interval(GRAPHICS_VSYNC_ADAPTIVE), -1);
        assert_eq!(graphics_vsync_to_interval(-1), 1);
        assert_eq!(graphics_vsync_to_interval(3), 1);
    }
}
