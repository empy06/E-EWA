//! Where the window of the game goes: `WindowPlacement` and `WindowMetrics` in
//! `engine/Poseidon/Graphics/Shared`.

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowMode {
    Fullscreen,
    #[default]
    Borderless,
    Windowed,
}

/// A size in pixels and how often it is shown per second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisplayMode {
    pub width: i32,
    pub height: i32,
    /// 0 if it is not known, or left to the driver.
    pub refresh: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowPlacement {
    pub mode: WindowMode,
    pub display: DisplayMode,
    /// `None` is the middle of the screen.
    pub position: Option<(i32, i32)>,
}

/// On Windows, drivers take over the whole screen if a window covers exactly that, and then other
/// programs cannot show anything on top.
pub const BORDERLESS_RIGHT_EDGE_OFFSET: i32 = if cfg!(windows) { 1 } else { 0 };

/// `mode` is "windowed", "exclusive" or "borderless", which is also what everything else means.
pub fn resolve_window_placement(
    mode: &[u8],
    wanted: DisplayMode,
    desktop: DisplayMode,
) -> WindowPlacement {
    let desktop = DisplayMode {
        width: desktop.width.max(1),
        height: desktop.height.max(1),
        refresh: desktop.refresh.max(0),
    };
    let or = |value: i32, default: i32| if value > 0 { value } else { default };
    match mode {
        b"windowed" => WindowPlacement {
            mode: WindowMode::Windowed,
            display: DisplayMode {
                width: or(wanted.width, 800).min(desktop.width),
                height: or(wanted.height, 600).min(desktop.height),
                refresh: 0,
            },
            position: None,
        },
        b"exclusive" => WindowPlacement {
            mode: WindowMode::Fullscreen,
            display: DisplayMode {
                width: or(wanted.width, desktop.width),
                height: or(wanted.height, desktop.height),
                refresh: or(wanted.refresh, desktop.refresh),
            },
            position: Some((0, 0)),
        },
        _ => WindowPlacement {
            mode: WindowMode::Borderless,
            display: DisplayMode {
                // DIVERGENCE: undefined in C++ if it does not fit. This wraps.
                width: desktop.width.wrapping_add(BORDERLESS_RIGHT_EDGE_OFFSET),
                ..desktop
            },
            position: Some((0, 0)),
        },
    }
}

/// The size of a window in the units of the desktop and in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowMetrics {
    pub logical_width: i32,
    pub logical_height: i32,
    pub drawable_width: i32,
    pub drawable_height: i32,
}

impl WindowMetrics {
    /// `GetWindowedModeSize`.
    pub fn windowed_mode_size(&self) -> (i32, i32) {
        if self.logical_width > 0 && self.logical_height > 0 {
            (self.logical_width, self.logical_height)
        } else {
            (self.drawable_width, self.drawable_height)
        }
    }

    /// `WindowedResolutionAlreadyApplied`.
    pub fn is_applied(&self, width: i32, height: i32) -> bool {
        (self.logical_width, self.logical_height) == (width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: DisplayMode = DisplayMode { width: 1920, height: 1080, refresh: 144 };

    fn place(mode: &str, width: i32, height: i32) -> (WindowMode, [i32; 3], Option<(i32, i32)>) {
        let wanted = DisplayMode { width, height, refresh: 0 };
        let placement = resolve_window_placement(mode.as_bytes(), wanted, DESKTOP);
        let DisplayMode { width, height, refresh } = placement.display;
        (placement.mode, [width, height, refresh], placement.position)
    }

    #[test]
    fn modes() {
        let whole = [1920 + BORDERLESS_RIGHT_EDGE_OFFSET, 1080, 144];
        for mode in ["borderless", "", "Windowed"] {
            assert_eq!(place(mode, 800, 600), (WindowMode::Borderless, whole, Some((0, 0))));
        }
        assert_eq!(place("windowed", 1280, 720), (WindowMode::Windowed, [1280, 720, 0], None));
        assert_eq!(place("windowed", 9999, 0), (WindowMode::Windowed, [1920, 600, 0], None));
        let exclusive = (WindowMode::Fullscreen, [2560, 1080, 144], Some((0, 0)));
        assert_eq!(place("exclusive", 2560, 0), exclusive);

        let nothing = resolve_window_placement(b"", DESKTOP, DisplayMode::default());
        assert_eq!((nothing.display.height, nothing.display.refresh), (1, 0));
    }

    #[test]
    fn metrics() {
        let mut metrics = WindowMetrics {
            logical_width: 800,
            logical_height: 600,
            drawable_width: 1600,
            drawable_height: 1200,
        };
        assert_eq!(metrics.windowed_mode_size(), (800, 600));
        assert!(metrics.is_applied(800, 600) && !metrics.is_applied(1600, 1200));
        metrics.logical_height = 0;
        assert_eq!(metrics.windowed_mode_size(), (1600, 1200));
    }
}
