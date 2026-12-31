use super::*;
use crate::number::round;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TextScreen {
    pub width: i32,
    pub height: i32,
    /// Of the part of the screen for text.
    pub text_height: i32,
    pub top_fov: f32,
    pub left_fov: f32,
}

/// How many pixels one pixel of a font gets.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextScale {
    pub width: f32,
    pub height: f32,
}

/// `font_height` is a part of the height of the screen, as `size` is.
pub fn text_scale(screen: &TextScreen, font_height: f32, size: f32) -> TextScale {
    let height = f64::from(screen.text_height as f32 * size) * (1.0 / 600.0);
    let height = (height / f64::from(font_height)) as f32;
    let width =
        height * screen.width as f32 * screen.top_fov / (screen.height as f32 * screen.left_fov);
    TextScale { width, height }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlatLetter {
    /// -1 if nothing is to be drawn.
    pub glyph: i32,
    /// How far it is to the next character. C++ does not go there if it has no texture.
    pub advance: f32,
    pub width: f32,
    pub height: f32,
    /// Left, top, right and bottom in pixels of the texture.
    pub texture: [f32; 4],
}

/// `Engine::DrawText`: the characters of a text that is flat on the screen.
pub fn layout_flat(glyphs: &[Glyph], text: &[u8], scale: TextScale) -> Vec<FlatLetter> {
    let letter = |&character: &u8| {
        let found = glyph_index(character).and_then(|i| Some((i, glyphs.get(i)?)));
        let Some((index, glyph)) = found else {
            let advance = round(space_width(glyphs) as f32 * scale.width) as f32;
            return FlatLetter { glyph: -1, advance, ..FlatLetter::default() };
        };
        let (x, y) = (glyph.x as f32, glyph.y as f32);
        let (width, height) = (glyph.texture_width as f32, glyph.texture_height as f32);
        // The part of its place in the texture that the character fills.
        let (x_part, y_part) = (glyph.width as f32 / width, glyph.height as f32 / height);
        FlatLetter {
            glyph: index as i32,
            advance: round(glyph.width as f32 * scale.width) as f32,
            width: width * scale.width * x_part,
            height: height * scale.height * y_part,
            texture: [x, y, x + width * x_part, y + height * y_part],
        }
    };
    text.iter().map(letter).collect()
}

/// `Engine::GetTextWidth`, in pixels.
pub fn flat_width(glyphs: &[Glyph], text: &[u8], scale: f32) -> f32 {
    text.iter().fold(0.0, |sum, &character| {
        let glyph = glyph_index(character).and_then(|index| glyphs.get(index));
        let width = glyph.map_or_else(|| space_width(glyphs), |glyph| glyph.width);
        sum + round(width as f32 * scale) as f32
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale() {
        let screen =
            TextScreen { width: 800, height: 600, text_height: 300, top_fov: 0.75, left_fov: 1.0 };
        let scale = text_scale(&screen, 0.05, 0.1);
        assert!((scale.height - 1.0).abs() < 1e-6 && (scale.width - 1.0).abs() < 1e-6);
    }

    #[test]
    fn layout() {
        let glyph = |width| Glyph {
            width,
            height: 6,
            texture: 0,
            x: 3,
            y: 4,
            texture_width: 8,
            texture_height: 16,
        };
        let mut glyphs = vec![glyph(5); 100];
        glyphs[usize::from(b'o' - b' ')].width = 3;
        let scale = TextScale { width: 1.5, height: 2.0 };
        let letters = layout_flat(&glyphs, b"a \xffo", scale);
        let space = FlatLetter { glyph: -1, advance: 4.0, ..FlatLetter::default() };
        assert_eq!(letters[0].glyph, 65);
        assert_eq!((letters[0].width, letters[0].height, letters[0].advance), (7.5, 12.0, 8.0));
        assert_eq!(letters[0].texture, [3.0, 4.0, 8.0, 10.0]);
        assert_eq!((letters[1], letters[2]), (space, space));
        assert_eq!(flat_width(&glyphs, b"a \xffo", 1.5), 8.0 + 4.0 + 4.0 + 4.0);
        // A font without an o.
        assert_eq!(flat_width(&glyphs[..10], b" \"o", 1.0), 5.0);
        assert_eq!(layout_flat(&[], b"o", scale)[0].advance, 0.0);
    }
}
