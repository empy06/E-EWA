//! UI layout math ported from `MainMenuLayout.cpp` and `PresentationRects.cpp`.

pub const K_RATIO_4X3: f32 = 4.0_f32 / 3.0_f32;
pub const K_RATIO_16X9: f32 = 16.0_f32 / 9.0_f32;
pub const K_RATIO_21X9: f32 = 21.0_f32 / 9.0_f32;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MainMenuControlRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MainMenuModsPlacement {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub right_align: bool,
}

fn overlaps(a: &MainMenuControlRect, b: &MainMenuControlRect) -> bool {
    if !b.visible || b.w <= 0.0_f32 || b.h <= 0.0_f32 {
        return false;
    }
    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
}

fn overlaps_foreground(rect: &MainMenuControlRect, foreground: &[MainMenuControlRect]) -> bool {
    foreground.iter().any(|ctrl| overlaps(rect, ctrl))
}

pub fn calculate_main_menu_mods_placement(
    quit: &MainMenuControlRect,
    foreground: &[MainMenuControlRect],
) -> MainMenuModsPlacement {
    let mut placement = MainMenuModsPlacement {
        x: 0.0_f32,
        y: 0.0_f32,
        w: quit.w,
        h: quit.h,
        right_align: quit.x > 0.10_f32,
    };

    let gap = quit.w * 0.05_f32;
    if quit.x > 0.10_f32 {
        placement.x = quit.x - quit.w - gap;
        if placement.x < 0.0_f32 {
            placement.x = 0.0_f32;
        }
        placement.y = quit.y;
        return placement;
    }

    let y_above = quit.y - quit.h - gap;
    let above = MainMenuControlRect { x: quit.x, y: y_above, w: quit.w, h: quit.h, visible: true };
    if y_above >= 0.0_f32 && !overlaps_foreground(&above, foreground) {
        placement.x = above.x;
        placement.y = above.y;
        return placement;
    }

    if quit.y + quit.h * 2.0_f32 + gap <= 0.95_f32 {
        placement.x = quit.x;
        placement.y = quit.y + quit.h + gap;
        return placement;
    }

    placement.x = 0.0_f32;
    placement.y = if y_above >= 0.0_f32 { y_above } else { quit.y };
    placement
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RectKind {
    PhysicalViewport = 0,
    Logical2DViewport = 1,
    Safe4x3 = 2,
    Safe16x9 = 3,
    Safe21x9 = 4,
    HudSafe16x9 = 5,
    HudSafe21x9 = 6,
    TitleSafe16x9 = 7,
}

impl RectKind {
    pub const ALL: [RectKind; 8] = [
        RectKind::PhysicalViewport,
        RectKind::Logical2DViewport,
        RectKind::Safe4x3,
        RectKind::Safe16x9,
        RectKind::Safe21x9,
        RectKind::HudSafe16x9,
        RectKind::HudSafe21x9,
        RectKind::TitleSafe16x9,
    ];

    pub const fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::PhysicalViewport),
            1 => Some(Self::Logical2DViewport),
            2 => Some(Self::Safe4x3),
            3 => Some(Self::Safe16x9),
            4 => Some(Self::Safe21x9),
            5 => Some(Self::HudSafe16x9),
            6 => Some(Self::HudSafe21x9),
            7 => Some(Self::TitleSafe16x9),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PresentationRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for PresentationRect {
    fn default() -> Self {
        Self { x: 0.0_f32, y: 0.0_f32, w: 1.0_f32, h: 1.0_f32 }
    }
}

fn safe_ratio(ratio: f32) -> f32 {
    if ratio > 0.0_f32 {
        ratio
    } else {
        K_RATIO_4X3
    }
}

pub fn physical_viewport_rect() -> PresentationRect {
    PresentationRect::default()
}

pub fn logical_2d_rect(
    top_left_x: f32,
    top_left_y: f32,
    bottom_right_x: f32,
    bottom_right_y: f32,
) -> PresentationRect {
    PresentationRect {
        x: top_left_x,
        y: top_left_y,
        w: bottom_right_x - top_left_x,
        h: bottom_right_y - top_left_y,
    }
}

pub fn center_ratio_rect(
    target_ratio: f32,
    viewport_width: i32,
    viewport_height: i32,
) -> PresentationRect {
    let target_ratio = safe_ratio(target_ratio);
    if viewport_width <= 0 || viewport_height <= 0 {
        return PresentationRect::default();
    }

    let viewport_ratio = viewport_width as f32 / viewport_height as f32;
    let mut rect = PresentationRect::default();
    if viewport_ratio > target_ratio {
        rect.w = target_ratio / viewport_ratio;
        rect.x = (1.0_f32 - rect.w) * 0.5_f32;
        return rect;
    }

    rect.h = viewport_ratio / target_ratio;
    rect.y = (1.0_f32 - rect.h) * 0.5_f32;
    rect
}

pub fn resolve_rect(
    kind: RectKind,
    viewport_width: i32,
    viewport_height: i32,
    top_left_x: f32,
    top_left_y: f32,
    bottom_right_x: f32,
    bottom_right_y: f32,
) -> PresentationRect {
    match kind {
        RectKind::Logical2DViewport => {
            logical_2d_rect(top_left_x, top_left_y, bottom_right_x, bottom_right_y)
        }
        RectKind::Safe4x3 => center_ratio_rect(K_RATIO_4X3, viewport_width, viewport_height),
        RectKind::Safe16x9 | RectKind::HudSafe16x9 | RectKind::TitleSafe16x9 => {
            center_ratio_rect(K_RATIO_16X9, viewport_width, viewport_height)
        }
        RectKind::Safe21x9 | RectKind::HudSafe21x9 => {
            center_ratio_rect(K_RATIO_21X9, viewport_width, viewport_height)
        }
        RectKind::PhysicalViewport => physical_viewport_rect(),
    }
}

pub const fn rect_kind_name(kind: RectKind) -> &'static str {
    match kind {
        RectKind::PhysicalViewport => "PhysicalViewport",
        RectKind::Logical2DViewport => "Logical2DViewport",
        RectKind::Safe4x3 => "Safe4x3",
        RectKind::Safe16x9 => "Safe16x9",
        RectKind::Safe21x9 => "Safe21x9",
        RectKind::HudSafe16x9 => "HudSafe16x9",
        RectKind::HudSafe21x9 => "HudSafe21x9",
        RectKind::TitleSafe16x9 => "TitleSafe16x9",
    }
}

pub fn parse_rect_kind(name: &str) -> Option<RectKind> {
    RectKind::ALL.into_iter().find(|&kind| name.eq_ignore_ascii_case(rect_kind_name(kind)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_menu_right_aligned_places_left_of_quit() {
        let quit = MainMenuControlRect { x: 0.70, y: 0.80, w: 0.20, h: 0.05, visible: true };
        let got = calculate_main_menu_mods_placement(&quit, &[]);
        assert!(got.right_align);
        assert_eq!(got.w, 0.20);
        assert_eq!(got.h, 0.05);
        assert_eq!(got.y, 0.80);
        assert_eq!(got.x, 0.70_f32 - 0.20_f32 - 0.20_f32 * 0.05_f32);
    }

    #[test]
    fn main_menu_right_aligned_clamps_negative_x_to_zero() {
        let quit = MainMenuControlRect { x: 0.15, y: 0.80, w: 0.20, h: 0.05, visible: true };
        let got = calculate_main_menu_mods_placement(&quit, &[]);
        assert!(got.right_align);
        assert_eq!(got.x, 0.0);
        assert_eq!(got.y, 0.80);
    }

    #[test]
    fn main_menu_left_aligned_places_above_when_clear() {
        let quit = MainMenuControlRect { x: 0.05, y: 0.80, w: 0.20, h: 0.05, visible: true };
        let invisible_blocker =
            MainMenuControlRect { x: 0.05, y: 0.74, w: 0.20, h: 0.05, visible: false };
        let zero_w_blocker =
            MainMenuControlRect { x: 0.05, y: 0.74, w: 0.0, h: 0.05, visible: true };
        let zero_h_blocker =
            MainMenuControlRect { x: 0.05, y: 0.74, w: 0.20, h: 0.0, visible: true };
        let got = calculate_main_menu_mods_placement(
            &quit,
            &[invisible_blocker, zero_w_blocker, zero_h_blocker],
        );
        assert!(!got.right_align);
        assert_eq!(got.x, 0.05);
        assert_eq!(got.y, 0.80_f32 - 0.05_f32 - 0.20_f32 * 0.05_f32);
    }

    #[test]
    fn main_menu_left_aligned_places_below_on_overlap_and_touching_is_not_overlap() {
        let quit = MainMenuControlRect { x: 0.05, y: 0.80, w: 0.20, h: 0.05, visible: true };
        let gap = 0.20_f32 * 0.05_f32;
        let y_above = 0.80_f32 - 0.05_f32 - gap;
        let touching = MainMenuControlRect { x: 0.25, y: y_above, w: 0.10, h: 0.05, visible: true };
        let got_clear = calculate_main_menu_mods_placement(&quit, &[touching]);
        assert_eq!(got_clear.y, y_above);

        let overlapping =
            MainMenuControlRect { x: 0.10, y: y_above, w: 0.10, h: 0.05, visible: true };
        let got_below = calculate_main_menu_mods_placement(&quit, &[overlapping]);
        assert_eq!(got_below.x, 0.05);
        assert_eq!(got_below.y, 0.80_f32 + 0.05_f32 + gap);
    }

    #[test]
    fn main_menu_fallback_when_above_blocked_and_below_overflows() {
        let quit = MainMenuControlRect { x: 0.05, y: 0.88, w: 0.20, h: 0.05, visible: true };
        let blocker = MainMenuControlRect { x: 0.0, y: 0.70, w: 0.50, h: 0.25, visible: true };
        let got = calculate_main_menu_mods_placement(&quit, &[blocker]);
        assert_eq!(got.x, 0.0);
        assert_eq!(got.y, 0.88_f32 - 0.05_f32 - 0.20_f32 * 0.05_f32);

        let quit_top = MainMenuControlRect { x: 0.05, y: 0.10, w: 0.20, h: 0.50, visible: true };
        let got_top = calculate_main_menu_mods_placement(&quit_top, &[]);
        assert_eq!(got_top.x, 0.0);
        assert_eq!(got_top.y, 0.10);
    }

    #[test]
    fn presentation_center_ratio_edge_cases() {
        // Invalid viewport dimensions -> default full rect.
        assert_eq!(center_ratio_rect(K_RATIO_16X9, 0, 1080), PresentationRect::default());
        assert_eq!(center_ratio_rect(K_RATIO_16X9, 1920, -1), PresentationRect::default());

        // Non-positive target ratio falls back to 4:3.
        assert_eq!(center_ratio_rect(0.0, 1920, 1080), center_ratio_rect(K_RATIO_4X3, 1920, 1080));
        assert_eq!(center_ratio_rect(-2.0, 1920, 1080), center_ratio_rect(K_RATIO_4X3, 1920, 1080));

        // Ultrawide pillarboxes 16:9.
        let uw = center_ratio_rect(K_RATIO_16X9, 3440, 1440);
        assert_eq!(uw.y, 0.0);
        assert_eq!(uw.h, 1.0);
        assert!(uw.w < 1.0 && uw.x > 0.0);

        // Portrait letterboxes 16:9.
        let portrait = center_ratio_rect(K_RATIO_16X9, 1080, 1920);
        assert_eq!(portrait.x, 0.0);
        assert_eq!(portrait.w, 1.0);
        assert!(portrait.h < 1.0 && portrait.y > 0.0);
    }

    #[test]
    fn presentation_resolve_and_parse_case_insensitive() {
        let log = resolve_rect(RectKind::Logical2DViewport, 1920, 1080, 0.1, 0.2, 0.9, 0.8);
        assert_eq!(log, logical_2d_rect(0.1, 0.2, 0.9, 0.8));

        assert_eq!(
            resolve_rect(RectKind::PhysicalViewport, 800, 600, 0.1, 0.2, 0.9, 0.8),
            PresentationRect::default()
        );
        assert_eq!(
            resolve_rect(RectKind::HudSafe16x9, 3440, 1440, 0.0, 0.0, 1.0, 1.0),
            resolve_rect(RectKind::TitleSafe16x9, 3440, 1440, 0.0, 0.0, 1.0, 1.0)
        );
        assert_eq!(
            resolve_rect(RectKind::Safe21x9, 1920, 1080, 0.0, 0.0, 1.0, 1.0),
            resolve_rect(RectKind::HudSafe21x9, 1920, 1080, 0.0, 0.0, 1.0, 1.0)
        );

        for kind in RectKind::ALL {
            assert_eq!(RectKind::from_i32(kind as i32), Some(kind));
            let name = rect_kind_name(kind);
            assert_eq!(parse_rect_kind(name), Some(kind));
            assert_eq!(parse_rect_kind(&name.to_ascii_lowercase()), Some(kind));
            assert_eq!(parse_rect_kind(&name.to_ascii_uppercase()), Some(kind));
        }
        assert_eq!(RectKind::from_i32(-1), None);
        assert_eq!(RectKind::from_i32(8), None);
        assert_eq!(parse_rect_kind("unknown"), None);
        assert_eq!(parse_rect_kind(""), None);
    }
}
