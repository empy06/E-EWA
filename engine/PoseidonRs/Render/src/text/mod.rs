//! Where the characters of a text are drawn, from the game's own fonts, which are pictures of
//! characters: `FontDraw.cpp`, `FontDrawFreeType.cpp` and the names of fonts in `Font.cpp` in
//! `engine/Poseidon/Graphics/Rendering/Draw`.
//!
//! In C++ stay
//! - what draws, loads textures and keeps fonts, and the table of fonts that a tool for developers
//!   changes;
//! - FreeType, with the layout and measuring of its text, which is in `UI/Text`;
//! - lengths and normals of vectors.
//!
//! Text for picture fonts has one byte per character. FreeType gets UTF-8.

mod flat;
mod names;
mod space;

pub use flat::*;
pub use names::*;
pub use space::*;

/// Characters up to this one, the space, are not in a font.
const SPACE: u8 = b' ';

/// A character of a font: its size, and where it is in its texture. Laid out like `CharInfo`, so
/// that the table of a font can be used as it is.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glyph {
    pub height: i32,
    pub width: i32,
    /// The texture, which is only known in C++.
    pub texture: usize,
    pub x: i32,
    pub y: i32,
    /// The part of the texture that belongs to the character: powers of 2.
    pub texture_width: i32,
    pub texture_height: i32,
}

/// The number of a character in the font. `None` for spaces.
fn glyph_index(character: u8) -> Option<usize> {
    (character > SPACE).then(|| usize::from(character - SPACE))
}

/// The width that spaces are made from: that of an o.
fn space_width(glyphs: &[Glyph]) -> i32 {
    glyphs.get(usize::from(b'o' - SPACE)).map_or(0, |glyph| glyph.width)
}
