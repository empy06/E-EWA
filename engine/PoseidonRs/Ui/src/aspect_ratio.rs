//! Pure aspect-ratio math and policy functions ported from
//! `engine/Poseidon/UI/Settings/AspectRatio.cpp`.
//!
//! Global state accessors (`ArePillarboxBarsEnabled`, `SetPillarboxBarsEnabled`,
//! `IsGameplayActive`, `SetGameplayActive`, `Live`, `PresetDefinitions`,
//! `PresetDefinitionCount`, `GetPresetDefinition`) remain in C++.

pub const K_BASE_LEFT_FOV: f32 = 1.0;
pub const K_BASE_TOP_FOV: f32 = 0.75;
pub const K_BASE_RATIO: f32 = 4.0 / 3.0;
pub const K_MODERN_FULL_WIDTH_UI_MAX_RATIO: f32 = 16.0 / 9.0;
pub const K_MODERN_FULL_WIDTH_UI_TOLERANCE: f32 = 0.02;
pub const K_PRESET_TOLERANCE: f32 = 0.01;

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayStyle {
    #[default]
    Modern = 0,
    Legacy = 1,
}

impl DisplayStyle {
    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Modern),
            1 => Some(Self::Legacy),
            _ => None,
        }
    }
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UltrawideClamp {
    ClampOff = 0,
    #[default]
    Clamp21x9 = 1,
    Clamp16x9 = 2,
}

impl UltrawideClamp {
    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::ClampOff),
            1 => Some(Self::Clamp21x9),
            2 => Some(Self::Clamp16x9),
            _ => None,
        }
    }
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preset {
    #[default]
    Auto = 0,
    Ratio4x3 = 1,
    Ratio5x4 = 2,
    Ratio16x10 = 3,
    Ratio15x9 = 4,
    Ratio16x9 = 5,
    Ratio21x9 = 6,
    Ratio32x9 = 7,
    Custom = 8,
}

impl Preset {
    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Auto),
            1 => Some(Self::Ratio4x3),
            2 => Some(Self::Ratio5x4),
            3 => Some(Self::Ratio16x10),
            4 => Some(Self::Ratio15x9),
            5 => Some(Self::Ratio16x9),
            6 => Some(Self::Ratio21x9),
            7 => Some(Self::Ratio32x9),
            8 => Some(Self::Custom),
            _ => None,
        }
    }

    pub fn ratio(self) -> f32 {
        match self {
            Self::Auto => 0.0,
            Self::Ratio4x3 => 4.0 / 3.0,
            Self::Ratio5x4 => 5.0 / 4.0,
            Self::Ratio16x10 => 16.0 / 10.0,
            Self::Ratio15x9 => 15.0 / 9.0,
            Self::Ratio16x9 => 16.0 / 9.0,
            Self::Ratio21x9 => 21.0 / 9.0,
            Self::Ratio32x9 => 32.0 / 9.0,
            Self::Custom => 0.0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AspectSettings {
    pub left_fov: f32,
    pub top_fov: f32,
    pub ui_top_left_x: f32,
    pub ui_top_left_y: f32,
    pub ui_bottom_right_x: f32,
    pub ui_bottom_right_y: f32,
    pub world_left: f32,
    pub world_top: f32,
    pub world_right: f32,
    pub world_bottom: f32,
}

impl Default for AspectSettings {
    fn default() -> Self {
        Self {
            left_fov: 0.0,
            top_fov: 0.0,
            ui_top_left_x: 0.0,
            ui_top_left_y: 0.0,
            ui_bottom_right_x: 0.0,
            ui_bottom_right_y: 0.0,
            world_left: 0.0,
            world_top: 0.0,
            world_right: 1.0,
            world_bottom: 1.0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolicyInput {
    pub viewport_width: i32,
    pub viewport_height: i32,
    pub style: DisplayStyle,
    pub ultrawide_clamp: UltrawideClamp,
}

impl Default for PolicyInput {
    fn default() -> Self {
        Self {
            viewport_width: 0,
            viewport_height: 0,
            style: DisplayStyle::Modern,
            ultrawide_clamp: UltrawideClamp::Clamp21x9,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PolicyResult {
    pub viewport_ratio: f32,
    pub effective_ratio: f32,
    pub settings: AspectSettings,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveControls {
    pub override_enabled: bool,
    pub style: DisplayStyle,
    pub clamp: UltrawideClamp,
    pub pillarbox: bool,
    pub hud_clamp: bool,
    pub manual_rect: bool,
    pub rect_l: f32,
    pub rect_t: f32,
    pub rect_r: f32,
    pub rect_b: f32,
}

impl Default for LiveControls {
    fn default() -> Self {
        Self {
            override_enabled: false,
            style: DisplayStyle::Modern,
            clamp: UltrawideClamp::Clamp21x9,
            pillarbox: false,
            hud_clamp: true,
            manual_rect: false,
            rect_l: 0.0,
            rect_t: 0.0,
            rect_r: 1.0,
            rect_b: 1.0,
        }
    }
}

#[inline]
fn nearly_equal(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

#[inline]
fn clamp_unit(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// Mirrors `AspectRatio::SanitizeRatio`.
#[inline]
pub fn sanitize_ratio(ratio: f32) -> f32 {
    if ratio > 0.0 {
        ratio
    } else {
        K_BASE_RATIO
    }
}

/// Mirrors `AspectRatio::RatioFromDimensions`.
#[inline]
pub fn ratio_from_dimensions(width: i32, height: i32) -> f32 {
    if width <= 0 || height <= 0 {
        return K_BASE_RATIO;
    }
    (width as f32) / (height as f32)
}

/// Mirrors `AspectRatio::RatioForClamp`.
#[inline]
pub fn ratio_for_clamp(clamp: UltrawideClamp) -> f32 {
    match clamp {
        UltrawideClamp::Clamp21x9 => 21.0 / 9.0,
        UltrawideClamp::Clamp16x9 => 16.0 / 9.0,
        UltrawideClamp::ClampOff => 0.0,
    }
}

/// Mirrors `AspectRatio::ApplyCenteredUiBand`.
pub fn apply_centered_ui_band(
    settings: &mut AspectSettings,
    target_ratio: f32,
    viewport_width: i32,
    viewport_height: i32,
) {
    if target_ratio <= 0.0 || viewport_width <= 0 || viewport_height <= 0 {
        return;
    }

    let viewport_ratio = ratio_from_dimensions(viewport_width, viewport_height);
    if viewport_ratio > target_ratio {
        let ui_width = target_ratio / viewport_ratio;
        let inset_x = (1.0 - ui_width) * 0.5;
        settings.ui_top_left_x = inset_x;
        settings.ui_top_left_y = 0.0;
        settings.ui_bottom_right_x = 1.0 - inset_x;
        settings.ui_bottom_right_y = 1.0;
        return;
    }

    if viewport_ratio < target_ratio {
        let ui_height = viewport_ratio / target_ratio;
        let inset_y = (1.0 - ui_height) * 0.5;
        settings.ui_top_left_x = 0.0;
        settings.ui_top_left_y = inset_y;
        settings.ui_bottom_right_x = 1.0;
        settings.ui_bottom_right_y = 1.0 - inset_y;
        return;
    }

    settings.ui_top_left_x = 0.0;
    settings.ui_top_left_y = 0.0;
    settings.ui_bottom_right_x = 1.0;
    settings.ui_bottom_right_y = 1.0;
}

/// Mirrors `AspectRatio::SuggestDimensions`.
pub fn suggest_dimensions(ratio: f32) -> (i32, i32) {
    let ratio = sanitize_ratio(ratio);

    let mut best_error = f32::MAX;
    let mut best_width = 16_i32;
    let mut best_height = 9_i32;
    for h in 1..=64 {
        for w in 1..=64 {
            let error = (ratio_from_dimensions(w, h) - ratio).abs();
            if error < best_error {
                best_error = error;
                best_width = w;
                best_height = h;
            }
        }
    }

    (best_width, best_height)
}

/// Mirrors `AspectRatio::BuildSettingsForRatio`.
pub fn build_settings_for_ratio(ratio: f32) -> AspectSettings {
    let ratio = sanitize_ratio(ratio);

    let mut settings = AspectSettings::default();
    if ratio >= K_BASE_RATIO {
        settings.left_fov = K_BASE_TOP_FOV * ratio;
        settings.top_fov = K_BASE_TOP_FOV;

        let ui_width = K_BASE_RATIO / ratio;
        let inset_x = (1.0 - ui_width) * 0.5;
        settings.ui_top_left_x = inset_x;
        settings.ui_top_left_y = 0.0;
        settings.ui_bottom_right_x = 1.0 - inset_x;
        settings.ui_bottom_right_y = 1.0;
        return settings;
    }

    settings.left_fov = K_BASE_LEFT_FOV;
    settings.top_fov = K_BASE_LEFT_FOV / ratio;

    let ui_height = ratio / K_BASE_RATIO;
    let inset_y = (1.0 - ui_height) * 0.5;
    settings.ui_top_left_x = 0.0;
    settings.ui_top_left_y = inset_y;
    settings.ui_bottom_right_x = 1.0;
    settings.ui_bottom_right_y = 1.0 - inset_y;
    settings
}

/// Mirrors `AspectRatio::ResolvePolicy`.
pub fn resolve_policy(input: &PolicyInput) -> PolicyResult {
    let viewport_ratio = ratio_from_dimensions(input.viewport_width, input.viewport_height);
    let mut effective_ratio = viewport_ratio;

    if input.style == DisplayStyle::Modern {
        let clamp_ratio = ratio_for_clamp(input.ultrawide_clamp);
        if clamp_ratio > 0.0 && effective_ratio > clamp_ratio {
            effective_ratio = clamp_ratio;
        }
    }

    let mut settings = build_settings_for_ratio(viewport_ratio);
    if viewport_ratio > effective_ratio {
        apply_centered_ui_band(
            &mut settings,
            effective_ratio,
            input.viewport_width,
            input.viewport_height,
        );
    }

    let upper_bound = K_MODERN_FULL_WIDTH_UI_MAX_RATIO * (1.0 + K_MODERN_FULL_WIDTH_UI_TOLERANCE);
    if input.style == DisplayStyle::Modern
        && viewport_ratio >= K_BASE_RATIO
        && viewport_ratio <= upper_bound
    {
        settings.ui_top_left_x = 0.0;
        settings.ui_bottom_right_x = 1.0;
    }
    if input.style == DisplayStyle::Modern && input.ultrawide_clamp == UltrawideClamp::ClampOff {
        settings.ui_top_left_x = 0.0;
        settings.ui_top_left_y = 0.0;
        settings.ui_bottom_right_x = 1.0;
        settings.ui_bottom_right_y = 1.0;
    }
    if input.style == DisplayStyle::Legacy {
        settings.ui_top_left_x = 0.0;
        settings.ui_top_left_y = 0.0;
        settings.ui_bottom_right_x = 1.0;
        settings.ui_bottom_right_y = 1.0;
    }

    PolicyResult { viewport_ratio, effective_ratio, settings }
}

/// Mirrors `AspectRatio::ResolveSettings`.
pub fn resolve_settings(
    preset: Preset,
    width: i32,
    height: i32,
    custom_ratio: f32,
) -> AspectSettings {
    if preset == Preset::Custom {
        return build_settings_for_ratio(custom_ratio);
    }

    let mut ratio = 0.0_f32;
    if preset == Preset::Auto {
        if width > 0 && height > 0 {
            ratio = (width as f32) / (height as f32);
        }
    } else {
        ratio = preset.ratio();
    }

    build_settings_for_ratio(ratio)
}

/// Mirrors `AspectRatio::InferPresetFromSettings`.
pub fn infer_preset_from_settings(settings: &AspectSettings) -> Preset {
    let base = build_settings_for_ratio(K_BASE_RATIO);
    if nearly_equal(settings.left_fov, base.left_fov, K_PRESET_TOLERANCE)
        && nearly_equal(settings.top_fov, base.top_fov, K_PRESET_TOLERANCE)
    {
        return Preset::Auto;
    }

    for preset in [
        Preset::Ratio4x3,
        Preset::Ratio5x4,
        Preset::Ratio16x10,
        Preset::Ratio15x9,
        Preset::Ratio16x9,
        Preset::Ratio21x9,
        Preset::Ratio32x9,
    ] {
        let expected = build_settings_for_ratio(preset.ratio());
        if nearly_equal(settings.left_fov, expected.left_fov, K_PRESET_TOLERANCE)
            && nearly_equal(settings.top_fov, expected.top_fov, K_PRESET_TOLERANCE)
        {
            return preset;
        }
    }

    Preset::Custom
}

/// Mirrors `AspectRatio::MatchesPreset`.
pub fn matches_preset(ratio: f32, preset: Preset, tolerance: f32) -> bool {
    if preset == Preset::Auto || preset == Preset::Custom {
        return true;
    }
    (sanitize_ratio(ratio) - preset.ratio()).abs() <= tolerance
}

/// Mirrors `AspectRatio::LateralPillarboxWidth`.
pub fn lateral_pillarbox_width(viewport_width: i32, viewport_height: i32) -> f32 {
    if viewport_width <= 0 || viewport_height <= 0 {
        return 0.0;
    }
    let w = viewport_width as f32;
    let h = viewport_height as f32;
    let center_w = h * K_BASE_RATIO;
    if w <= center_w {
        return 0.0;
    }
    (w - center_w) * 0.5
}

/// Mirrors `AspectRatio::ResolveLive`.
pub fn resolve_live(c: &LiveControls, viewport_width: i32, viewport_height: i32) -> AspectSettings {
    let viewport_ratio = ratio_from_dimensions(viewport_width, viewport_height);

    let mut band_frac = 1.0_f32;
    let mut band_ratio = viewport_ratio;
    {
        let band = if c.style == DisplayStyle::Modern { ratio_for_clamp(c.clamp) } else { 0.0_f32 };
        if band > 0.0 && band < viewport_ratio {
            band_frac = band / viewport_ratio;
            band_ratio = band;
        }
    }
    let band_l = (1.0 - band_frac) * 0.5;
    let band_r = 1.0 - band_l;

    let mut wl = 0.0_f32;
    let mut wt = 0.0_f32;
    let mut wr = 1.0_f32;
    let mut wb = 1.0_f32;
    let mut world_ratio = viewport_ratio;
    if c.manual_rect {
        wl = clamp_unit(c.rect_l);
        wt = clamp_unit(c.rect_t);
        wr = clamp_unit(c.rect_r);
        wb = clamp_unit(c.rect_b);
        if wr <= wl {
            wr = clamp_unit(wl + 0.01);
        }
        if wb <= wt {
            wb = clamp_unit(wt + 0.01);
        }
        let rw = (wr - wl) * (viewport_width as f32);
        let rh = (wb - wt) * (viewport_height as f32);
        world_ratio = if rw > 0.0 && rh > 0.0 { rw / rh } else { viewport_ratio };
    } else if c.pillarbox {
        wl = band_l;
        wr = band_r;
        world_ratio = band_ratio;
    }

    let mut settings = build_settings_for_ratio(world_ratio);
    settings.world_left = wl;
    settings.world_top = wt;
    settings.world_right = wr;
    settings.world_bottom = wb;

    if c.manual_rect {
        settings.ui_top_left_x = wl;
        settings.ui_top_left_y = wt;
        settings.ui_bottom_right_x = wr;
        settings.ui_bottom_right_y = wb;
    } else if c.pillarbox || c.hud_clamp {
        let ui_full_width_max =
            K_MODERN_FULL_WIDTH_UI_MAX_RATIO * (1.0 + K_MODERN_FULL_WIDTH_UI_TOLERANCE);
        if viewport_ratio > ui_full_width_max {
            apply_centered_ui_band(&mut settings, band_ratio, viewport_width, viewport_height);
        } else {
            settings.ui_top_left_x = 0.0;
            settings.ui_top_left_y = 0.0;
            settings.ui_bottom_right_x = 1.0;
            settings.ui_bottom_right_y = 1.0;
        }
    } else {
        let pin = PolicyInput {
            viewport_width,
            viewport_height,
            style: c.style,
            ultrawide_clamp: c.clamp,
        };
        let pr = resolve_policy(&pin);
        settings.ui_top_left_x = pr.settings.ui_top_left_x;
        settings.ui_top_left_y = pr.settings.ui_top_left_y;
        settings.ui_bottom_right_x = pr.settings.ui_bottom_right_x;
        settings.ui_bottom_right_y = pr.settings.ui_bottom_right_y;
    }

    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_and_dimensions() {
        assert_eq!(sanitize_ratio(0.0), K_BASE_RATIO);
        assert_eq!(sanitize_ratio(-1.5), K_BASE_RATIO);
        assert_eq!(sanitize_ratio(f32::NAN), K_BASE_RATIO);
        assert_eq!(sanitize_ratio(16.0 / 9.0), 16.0 / 9.0);

        assert_eq!(ratio_from_dimensions(0, 1080), K_BASE_RATIO);
        assert_eq!(ratio_from_dimensions(1920, -1), K_BASE_RATIO);
        assert_eq!(ratio_from_dimensions(1920, 1080), 1920.0_f32 / 1080.0_f32);

        assert_eq!(ratio_for_clamp(UltrawideClamp::ClampOff), 0.0);
        assert_eq!(ratio_for_clamp(UltrawideClamp::Clamp16x9), 16.0_f32 / 9.0_f32);
        assert_eq!(ratio_for_clamp(UltrawideClamp::Clamp21x9), 21.0_f32 / 9.0_f32);
    }

    #[test]
    fn suggest_and_build() {
        assert_eq!(suggest_dimensions(16.0 / 9.0), (16, 9));
        assert_eq!(suggest_dimensions(4.0 / 3.0), (4, 3));
        assert_eq!(suggest_dimensions(5.0 / 4.0), (5, 4));
        assert_eq!(suggest_dimensions(0.0), (4, 3));

        let wide = build_settings_for_ratio(16.0 / 9.0);
        assert_eq!(wide.top_fov, 0.75);
        assert!((wide.left_fov - 0.75 * (16.0 / 9.0)).abs() < 1e-6);
        assert!(wide.ui_top_left_x > 0.0);
        assert_eq!(wide.world_right, 1.0);
        assert_eq!(wide.world_bottom, 1.0);

        let tall = build_settings_for_ratio(1.0);
        assert_eq!(tall.left_fov, 1.0);
        assert_eq!(tall.top_fov, 1.0);
        assert!(tall.ui_top_left_y > 0.0);
    }

    #[test]
    fn centered_band_and_policy() {
        let mut s = AspectSettings::default();
        apply_centered_ui_band(&mut s, 4.0 / 3.0, 1920, 1080);
        assert!(s.ui_top_left_x > 0.0);
        assert_eq!(s.ui_top_left_y, 0.0);

        apply_centered_ui_band(&mut s, 21.0 / 9.0, 1920, 1080);
        assert_eq!(s.ui_top_left_x, 0.0);
        assert!(s.ui_top_left_y > 0.0);

        apply_centered_ui_band(&mut s, 16.0 / 9.0, 1920, 1080);
        assert_eq!(s.ui_top_left_x, 0.0);
        assert_eq!(s.ui_top_left_y, 0.0);
        assert_eq!(s.ui_bottom_right_x, 1.0);
        assert_eq!(s.ui_bottom_right_y, 1.0);

        // 1921x1080 stays full-width under Modern tolerance band.
        let p = resolve_policy(&PolicyInput {
            viewport_width: 1921,
            viewport_height: 1080,
            style: DisplayStyle::Modern,
            ultrawide_clamp: UltrawideClamp::Clamp21x9,
        });
        assert_eq!(p.settings.ui_top_left_x, 0.0);
        assert_eq!(p.settings.ui_bottom_right_x, 1.0);

        // Ultrawide 3440x1440 with Clamp16x9 bands the UI.
        let uw = resolve_policy(&PolicyInput {
            viewport_width: 3440,
            viewport_height: 1440,
            style: DisplayStyle::Modern,
            ultrawide_clamp: UltrawideClamp::Clamp16x9,
        });
        assert!(uw.settings.ui_top_left_x > 0.0);
        assert_eq!(uw.effective_ratio, 16.0_f32 / 9.0_f32);

        // Legacy forces full UI.
        let leg = resolve_policy(&PolicyInput {
            viewport_width: 3440,
            viewport_height: 1440,
            style: DisplayStyle::Legacy,
            ultrawide_clamp: UltrawideClamp::Clamp16x9,
        });
        assert_eq!(leg.settings.ui_top_left_x, 0.0);
        assert_eq!(leg.settings.ui_bottom_right_x, 1.0);
    }

    #[test]
    fn resolve_infer_match_pillarbox_live() {
        let s169 = resolve_settings(Preset::Ratio16x9, 800, 600, 0.0);
        assert_eq!(infer_preset_from_settings(&s169), Preset::Ratio16x9);

        let s43 = resolve_settings(Preset::Auto, 1024, 768, 0.0);
        assert_eq!(infer_preset_from_settings(&s43), Preset::Auto);

        let sc = resolve_settings(Preset::Custom, 800, 600, 2.5);
        assert_eq!(infer_preset_from_settings(&sc), Preset::Custom);

        assert!(matches_preset(1.0, Preset::Auto, 0.01));
        assert!(matches_preset(1.0, Preset::Custom, 0.01));
        assert!(matches_preset(16.0 / 9.0, Preset::Ratio16x9, 0.01));
        assert!(!matches_preset(4.0 / 3.0, Preset::Ratio16x9, 0.01));

        assert_eq!(lateral_pillarbox_width(1024, 768), 0.0);
        assert_eq!(lateral_pillarbox_width(0, 1080), 0.0);
        assert_eq!(lateral_pillarbox_width(1920, 1080), (1920.0 - 1080.0 * K_BASE_RATIO) * 0.5);

        let live_manual = LiveControls {
            override_enabled: true,
            style: DisplayStyle::Modern,
            clamp: UltrawideClamp::Clamp21x9,
            pillarbox: false,
            hud_clamp: true,
            manual_rect: true,
            rect_l: 0.2,
            rect_t: 0.1,
            rect_r: 0.2,
            rect_b: 0.1,
        };
        let sm = resolve_live(&live_manual, 1920, 1080);
        assert_eq!(sm.world_left, 0.2);
        assert_eq!(sm.world_right, clamp_unit(0.2 + 0.01));
        assert_eq!(sm.ui_top_left_x, sm.world_left);
        assert_eq!(sm.ui_bottom_right_x, sm.world_right);

        let live_pill = LiveControls {
            override_enabled: true,
            style: DisplayStyle::Modern,
            clamp: UltrawideClamp::Clamp16x9,
            pillarbox: true,
            hud_clamp: true,
            manual_rect: false,
            ..LiveControls::default()
        };
        let sp = resolve_live(&live_pill, 3440, 1440);
        assert!(sp.world_left > 0.0);
        assert!(sp.world_right < 1.0);
        assert!(sp.ui_top_left_x > 0.0);
    }
}
