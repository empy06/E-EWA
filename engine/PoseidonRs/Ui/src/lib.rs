//! UI layout and widget leaf math for the Poseidon engine. See `engine/PoseidonRs/STEP5.md`.
//!
//! Windowing, drawing, and input state stay in C++ until later rounds.

pub mod layout;
pub mod widgets;

pub use layout::{
    calculate_main_menu_mods_placement, center_ratio_rect, logical_2d_rect, parse_rect_kind,
    physical_viewport_rect, rect_kind_name, resolve_rect, MainMenuControlRect,
    MainMenuModsPlacement, PresentationRect, RectKind, K_RATIO_16X9, K_RATIO_21X9, K_RATIO_4X3,
};
pub use widgets::{
    advance_meter_bar, cpp_clamp, meter_bar_geom, progress_fill_rect, progress_percent,
};
