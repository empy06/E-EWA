use super::*;
use crate::{matrix::Transform, number::min};

type Vector = [f32; 3];

fn add(a: Vector, b: Vector) -> Vector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vector, b: Vector) -> Vector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scaled(a: Vector, factor: f32) -> Vector {
    a.map(|value| value * factor)
}

/// A place in the world, and the part of a text that may be seen: left, top, right and bottom, in
/// heights of the font.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TextPlane {
    pub up: Vector,
    pub direction: Vector,
    pub window: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpaceLetter {
    /// The number of the glyph, or of the quad.
    pub index: i32,
    pub position: Vector,
    /// From `position`: two at the top, two at the bottom, each from left to right.
    pub corners: [Vector; 4],
    /// Left, top, right and bottom in the texture; in pixels for picture fonts.
    pub texture: [f32; 4],
}

/// The width of a space, before it is divided by the height of the font.
fn wide_space(glyphs: &[Glyph]) -> f64 {
    0.8 * f64::from(space_width(glyphs))
}

/// `Engine::DrawText3D`: the characters that can be seen of a text in the world.
///
/// DIVERGENCE: a character that the font does not have, for which C++ reads behind the end of the
/// font, has no width here.
pub fn layout_in_space(
    glyphs: &[Glyph],
    max_height: i32,
    text: &[u8],
    start: Vector,
    plane: &TextPlane,
) -> Vec<SpaceLetter> {
    let &TextPlane { up, direction, window: [left, top, right, bottom] } = plane;
    let font_height = max_height as f32;
    let scale = (1.0 / f64::from(font_height)) as f32;
    let (mut x, mut position) = (0.0_f32, start);
    let mut letters = Vec::new();
    for &character in text {
        let Some(index) = glyph_index(character) else {
            let width = (wide_space(glyphs) * f64::from(scale)) as f32;
            x += width;
            position = add(position, scaled(direction, width));
            continue;
        };
        let Some(glyph) = glyphs.get(index) else { continue };
        let width = glyph.width as f32 * scale;
        if x + width >= left && x <= right {
            // The part of the character that can be seen.
            let part = |edge: f32| (f64::from(edge - x) * (1.0 / f64::from(width))) as f32;
            let from = if left > x { part(left) } else { 0.0 };
            let to = if right < x + width { part(right) } else { 1.0 };
            let (glyph_x, glyph_y) = (glyph.x as f32, glyph.y as f32);
            let (glyph_width, glyph_height) = (glyph.width as f32, glyph.height as f32);
            // C++ takes the second one if they are equal.
            let smaller = |a, b| min(b, a);
            let low = -smaller(glyph_height * scale, bottom);
            let wide = glyph_width * scale;
            let (from_x, to_x) = (scaled(direction, from * wide), scaled(direction, to * wide));
            letters.push(SpaceLetter {
                index: index as i32,
                position,
                corners: [
                    sub(from_x, scaled(up, top)),
                    sub(to_x, scaled(up, top)),
                    add(from_x, scaled(up, low)),
                    add(to_x, scaled(up, low)),
                ],
                texture: [
                    glyph_x + from * glyph_width,
                    glyph_y + top * font_height,
                    glyph_x + to * glyph_width,
                    glyph_y + smaller(bottom * font_height, glyph_height),
                ],
            });
        }
        x += width;
        position = add(position, scaled(direction, width));
    }
    letters
}

/// `Engine::GetText3DWidth`, in heights of the font.
///
/// DIVERGENCE: as for `layout_in_space`.
pub fn width_in_space(glyphs: &[Glyph], max_height: i32, text: &[u8]) -> f32 {
    let width = text.iter().fold(0.0_f32, |sum, &character| match glyph_index(character) {
        None => (f64::from(sum) + wide_space(glyphs)) as f32,
        Some(index) => sum + glyphs.get(index).map_or(0, |glyph| glyph.width) as f32,
    });
    width * (1.0 / f64::from(max_height)) as f32
}

/// What `Engine::DrawTextFreeType3D` asks the camera.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TextView {
    /// Of the screen.
    pub width: i32,
    pub height: i32,
    pub left: f32,
    pub top: f32,
    /// From the world to the camera, and back.
    pub inverse: Transform,
    pub transform: Transform,
}

/// How many pixels of the screen one pixel of the font gets, for a text whose lines have the height
/// `up`.
pub fn space_scale(view: &TextView, distance: f32, up: f32, max_height: i32) -> f32 {
    let distance = if distance < 0.01 { 0.01 } else { distance };
    let pixels_per_meter =
        if view.top > 1e-6 { view.height as f32 / (2.0 * distance * view.top) } else { 1.0 };
    up * pixels_per_meter / max_height as f32
}

/// Moves the start of a text to a whole pixel of the screen, or the lines of a list would be blurred
/// differently.
pub fn snap_to_pixel(view: &TextView, position: Vector) -> Vector {
    let rotate = |[aside, up, direction, _]: &Transform, v: Vector| {
        add(add(scaled(*aside, v[0]), scaled(*up, v[1])), scaled(*direction, v[2]))
    };
    let &TextView { left, top, .. } = view;
    let [x, y, z] = add(rotate(&view.inverse, position), view.inverse[3]);
    if !(z > 1e-3 && top > 1e-6 && left > 1e-6) {
        return position;
    }
    let (width, height) = (view.width as f32, view.height as f32);
    let screen_x = (x / (left * z) + 1.0) * 0.5 * width;
    let screen_y = (1.0 - y / (top * z)) * 0.5 * height;
    let (right, down) = ((screen_x + 0.5).floor() - screen_x, (screen_y + 0.5).floor() - screen_y);
    let (pixel_width, pixel_height) = (2.0 * left * z / width, 2.0 * top * z / height);
    add(position, rotate(&view.transform, [right * pixel_width, -down * pixel_height, 0.0]))
}

/// A character of FreeType: `ui::GlyphQuad`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TextQuad {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Left, top, right and bottom.
    pub texture: [f32; 4],
    pub page: i32,
}

/// `Engine::DrawTextFreeType3D`: cuts off what is outside the window. `position` stays 0. `scale`
/// makes heights of the font out of pixels.
pub fn clip_quads(quads: &[TextQuad], scale: f32, plane: &TextPlane) -> Vec<SpaceLetter> {
    let TextPlane { up, direction, window } = *plane;
    let clip = |(index, quad): (usize, &TextQuad)| {
        let [u0, v0, u1, v1] = quad.texture;
        let (x, width) = (quad.x * scale, quad.width * scale);
        let (y, height) = (quad.y * scale, quad.height * scale);
        let (x0, x1, u0, u1) = clip_side(x, width, u0, u1, window[0], window[2])?;
        let (y0, y1, v0, v1) = clip_side(y, height, v0, v1, window[1], window[3])?;
        let corner = |x, y| sub(scaled(direction, x), scaled(up, y));
        Some(SpaceLetter {
            index: index as i32,
            position: [0.0; 3],
            corners: [corner(x0, y0), corner(x1, y0), corner(x0, y1), corner(x1, y1)],
            texture: [u0, v0, u1, v1],
        })
    };
    quads.iter().enumerate().filter_map(clip).collect()
}

/// Both ends of a side and of its texture. `None` if nothing is left.
fn clip_side(
    start: f32,
    size: f32,
    from: f32,
    to: f32,
    low: f32,
    high: f32,
) -> Option<(f32, f32, f32, f32)> {
    let end = start + size;
    if end <= low || start >= high {
        return None;
    }
    let mut side = (start, end, from, to);
    if start < low {
        (side.0, side.2) = (low, from + (low - start) / size * (to - from));
    }
    if end > high {
        (side.1, side.3) = (high, to - (end - high) / size * (to - from));
    }
    Some(side)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLANE: TextPlane = TextPlane {
        up: [0.0, 2.0, 0.0],
        direction: [1.0, 0.0, 0.0],
        window: [0.0, 0.0, 100.0, 1.0],
    };
    const VIEW: TextView = TextView {
        width: 100,
        height: 100,
        left: 1.0,
        top: 1.0,
        inverse: IDENTITY,
        transform: IDENTITY,
    };
    const IDENTITY: Transform =
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 0.0]];

    #[test]
    fn letters() {
        let glyph = Glyph {
            width: 5,
            height: 10,
            texture: 0,
            x: 1,
            y: 2,
            texture_width: 8,
            texture_height: 16,
        };
        let glyphs = [glyph; 100];
        let start = [0.0, 0.0, 7.0];
        let letters = layout_in_space(&glyphs, 10, b"a a\xff", start, &PLANE);
        assert_eq!(letters.len(), 2);
        assert_eq!((letters[0].position, letters[0].index), (start, 65));
        assert_eq!(letters[0].texture, [1.0, 2.0, 6.0, 12.0]);
        assert_eq!(
            letters[0].corners,
            [[0.0, 0.0, 0.0], [0.5, 0.0, 0.0], [0.0, -2.0, 0.0], [0.5, -2.0, 0.0]]
        );
        assert!((letters[1].position[0] - 0.9).abs() < 1e-6);
        let width = width_in_space(&glyphs, 10, b"a a\xff");
        assert!((width - 1.4).abs() < 1e-6);

        let window = [0.1, 0.25, 0.4, 0.75];
        let letters = layout_in_space(&glyphs, 10, b"aa", start, &TextPlane { window, ..PLANE });
        assert_eq!(letters.len(), 1);
        let texture = [2.0, 4.5, 5.0, 9.5];
        assert!(letters[0].texture.iter().zip(texture).all(|(a, b)| (a - b).abs() < 1e-5));
        // Nothing to read.
        assert!(layout_in_space(&[], 0, b"a o", start, &PLANE).is_empty());
    }

    #[test]
    fn scale() {
        assert_eq!(space_scale(&VIEW, 5.0, 2.0, 10), 2.0);
        assert_eq!(space_scale(&VIEW, 0.0, 2.0, 10), space_scale(&VIEW, 0.01, 2.0, 10));
        assert_eq!(space_scale(&TextView { top: 0.0, ..VIEW }, 5.0, 2.0, 10), 0.2);
    }

    #[test]
    fn snap() {
        // At 55.5 and 45 pixels.
        let [x, y, z] = snap_to_pixel(&VIEW, [0.11, 0.1, 1.0]);
        assert!((x - 0.12).abs() < 1e-5 && (y - 0.1).abs() < 1e-5 && z == 1.0);
        assert_eq!(snap_to_pixel(&VIEW, [0.11, 0.1, -1.0]), [0.11, 0.1, -1.0]);
    }

    #[test]
    fn quads() {
        let quad = TextQuad {
            x: 0.0,
            y: 0.0,
            width: 8.0,
            height: 4.0,
            texture: [0.0, 0.5, 1.0, 1.0],
            page: 0,
        };
        let hidden = TextQuad { x: -8.0, ..quad };
        let window = [0.5, 0.25, 1.5, 0.75];
        let clipped = clip_quads(&[hidden, quad], 0.25, &TextPlane { window, ..PLANE });
        assert_eq!(clipped.len(), 1);
        assert_eq!((clipped[0].index, clipped[0].texture), (1, [0.25, 0.625, 0.75, 0.875]));
        assert_eq!(clipped[0].corners[3], [1.5, -1.5, 0.0]);
    }
}
