//! Checks of what the graphics card really did.

use super::*;

/// A picture with something in it should not be black in the middle.
pub fn detect_black_frame(
    had_3d_content: bool,
    center_pixel: [u8; 3],
    threshold: i32,
) -> Option<Violation> {
    let is_black = center_pixel.iter().all(|&channel| i32::from(channel) <= threshold);
    (had_3d_content && is_black).then(|| {
        let [r, g, b] = center_pixel;
        let detail =
            format!("scene had 3D draws but center pixel RGB=({r},{g},{b}) <= {threshold}");
        Violation::new(c"I-29", detail)
    })
}

/// Draws whose mesh is missing are skipped, so there should be none.
pub fn detect_missing_mesh_handles(draws: u32, without_mesh: u32) -> Option<Violation> {
    (without_mesh != 0).then(|| {
        let detail = format!(
            "{without_mesh} of {draws} TL draws reached the frame layer with mesh.vao == 0"
        );
        Violation::new(c"I-22", detail)
    })
}

/// Compares the viewport of OpenGL with the one the scene asked for.
pub fn detect_viewport_mismatch(
    expected: Viewport,
    live: Viewport,
    tolerance: i32,
) -> Option<Violation> {
    let numbers = |v: Viewport| [v.x, v.y, v.width, v.height];
    // DIVERGENCE: a difference that does not fit in an int is undefined in C++. It counts as the big
    // difference it is.
    let difference = |(a, b): (i32, i32)| i64::from(a.abs_diff(b));
    let mut pairs = numbers(expected).into_iter().zip(numbers(live));
    pairs.any(|pair| difference(pair) > i64::from(tolerance)).then(|| {
        let text = |v: Viewport| format!("({},{},{},{})", v.x, v.y, v.width, v.height);
        let detail = format!("GL viewport {} != SceneInputs {}", text(live), text(expected));
        Violation::new(c"I-24", detail)
    })
}

/// Compares the texture that a unit is believed to have with the one it has.
pub fn detect_bind_cache_divergence(unit: i32, cached: u32, live: u32) -> Option<Violation> {
    (cached != live).then(|| {
        let detail = format!(
            "bind cache says unit {unit} holds texture {cached} but GL has {live} \
             (deleted/recycled handle or bind outside the cache)"
        );
        Violation::new(c"B-007", detail)
    })
}
