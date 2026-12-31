use poseidon_render::{matrix::Transform, text::*};

use super::{computed, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const TEXT: Op = Op {
    name: "render_letters",
    extension: "bin",
    seeds: || Ok(record(60, 12, text)),
    prepare: no_setup,
    run: |_, data, out| play(data, out, text),
};

pub const FONT_NAMES: Op = Op {
    name: "render_font_names",
    extension: "bin",
    seeds: || Ok(record(20, 30, font_names)),
    prepare: no_setup,
    run: |_, data, out| play(data, out, font_names),
};

fn text(script: &mut Script, out: &mut Dump) {
    match script.choice(3) {
        0 => flat(script, out),
        1 => space(script, out),
        _ => free_type(script, out),
    }
}

/// The height of the font, and its characters.
fn characters(script: &mut Script, count: usize) -> (i32, Vec<Glyph>) {
    let height = script.int(1, 60);
    let glyph = |_| Glyph {
        width: script.choice(40) as i32,
        height: script.choice(40) as i32,
        texture: 0,
        x: script.choice(256) as i32,
        y: script.choice(256) as i32,
        texture_width: 1 << script.choice(6),
        texture_height: 1 << script.choice(6),
    };
    (height, (0..count).map(glyph).collect())
}

/// Characters around those that the font has.
fn characters_of(script: &mut Script, glyphs: u32) -> Vec<u8> {
    let count = script.choice(12);
    let character = |_| match script.choice(4) {
        0 => b" \x01\no\xffo"[script.choice(6)],
        _ => 32 + script.choice(glyphs + 1) as u8,
    };
    (0..count).map(character).collect()
}

/// The width and height of a texture of the oracle.
fn texture_size(id: i32) -> [f32; 2] {
    [(16 << id) as f32, (24 + 100 * id) as f32]
}

fn flat(script: &mut Script, out: &mut Dump) {
    let count = [0, 1, 40, 80, 100, 150][script.choice(6)];
    let (max_height, glyphs) = characters(script, count);
    let text = characters_of(script, count as u32);
    let (width, height) = (script.int(1, 2000), script.int(1, 2000));
    let text_height = script.int(1, 2000);
    let [top_fov, left_fov] = script.floats(0.0, 2.0);
    let [mut x, y] = script.floats(-100.0, 2000.0);
    let size = script.float(0.0, 0.2);
    let screen = TextScreen { width, height, text_height, top_fov, left_fov };
    let font_height = (f64::from(max_height) * (1.0 / 600.0)) as f32;
    let scale = text_scale(&screen, font_height, size);
    if !text.is_empty() && font_height > 0.0 && count > 0 {
        for letter in layout_flat(&glyphs, &text, scale) {
            if letter.glyph >= 0 {
                let texture = letter.glyph % 4;
                if texture == 2 {
                    continue;
                }
                out.int("texture", texture);
                let [u, v] = texture_size(texture).map(|size| 1.0 / size);
                let [left, top, right, bottom] = letter.texture;
                let place = [x, y, letter.width, letter.height];
                computed(
                    out,
                    "letter",
                    &[&place[..], &[left * u, top * v, right * u, bottom * v]].concat(),
                );
            }
            x += letter.advance;
        }
    }
    // The conditions of ComputeScreenTextBaseScale, which stays in C++.
    let valid = font_height > 0.0
        && text_height > 0
        && width > 0
        && height > 0
        && !(top_fov <= 0.0 || left_fov <= 0.0);
    let base_height = text_height as f32 * size * (1.0_f32 / 600.0) / font_height;
    let base = base_height * width as f32 * top_fov / (height as f32 * left_fov);
    computed(out, "width", &[if valid { flat_width(&glyphs, &text, base) } else { 0.0 }]);
}

struct Placed {
    start: [f32; 3],
    plane: TextPlane,
}

fn placed(script: &mut Script) -> Placed {
    let start = script.floats(-10.0, 10.0);
    let up = script.floats(-2.0, 2.0);
    let direction = script.floats(-2.0, 2.0);
    let [left, top] = script.floats(-0.5, 1.5);
    let [right, bottom] = script.floats(0.0, 5.0);
    Placed { start, plane: TextPlane { up, direction, window: [left, top, right, bottom] } }
}

/// `Vector3::Size` with `InvSqrt` of `Foundation/Math/MathOpt.cpp`. Both stay in C++, which passes
/// lengths to Rust.
fn length([x, y, z]: [f32; 3]) -> f32 {
    let square = x * x + y * y + z * z;
    if square == 0.0 {
        return 0.0;
    }
    let bits = square.to_bits();
    let i = bits >> 11 & 0x1fff;
    let seed = if i == 4096 {
        0xffff
    } else {
        let root = 1.0 / f32::from_bits(126 << 23 | i << 11).sqrt();
        (root.to_bits() + (1 << 5)) >> 7 & 0xffff
    };
    let r = f32::from_bits((380 - (bits >> 23 & 0xff)) >> 1 << 23 | seed << 7);
    square * ((3.0 - f64::from(r * r * square)) * f64::from(r) * 0.5) as f32
}

/// The area of a character with the height and width of the font.
fn area(plane: &TextPlane) -> f32 {
    let ([ax, ay, az], [bx, by, bz]) = (plane.direction, plane.up);
    length([ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx])
}

fn draw(out: &mut Dump, texture: i32, position: [f32; 3], letter: &SpaceLetter, uv: [f32; 4]) {
    out.int("texture", texture);
    computed(out, "position", &position);
    let [left, top, right, bottom] = uv;
    let texture = [[left, top], [right, top], [left, bottom], [right, bottom]];
    for (corner, texture) in letter.corners.iter().zip(texture) {
        computed(out, "corner", &[&corner[..], &texture].concat());
    }
}

fn space(script: &mut Script, out: &mut Dump) {
    let (max_height, glyphs) = characters(script, 224);
    let text = characters_of(script, 223);
    let Placed { start, plane } = placed(script);
    for letter in layout_in_space(&glyphs, max_height, &text, start, &plane) {
        let texture = letter.index % 4;
        let factor = if texture == 1 { 0.75 } else { 1.0 };
        let [u, v] = texture_size(texture).map(|size| 1.0 / size);
        let [left, top, right, bottom] = letter.texture;
        let uv = [left * u, top * v, right * u, bottom * v].map(|value| value * factor);
        computed(out, "area", &[area(&plane) / ((uv[2] - uv[0]) * (uv[3] - uv[1]))]);
        draw(out, texture, letter.position, &letter, uv);
    }
    let width = width_in_space(&glyphs, max_height, &text);
    computed(out, "width", &plane.direction.map(|value| width * value));
}

fn free_type(script: &mut Script, out: &mut Dump) {
    let max_height = script.int(1, 60);
    let count = script.choice(5);
    let quad = |_| {
        let [x, y] = script.floats(-20.0, 100.0);
        let [width, height] = script.floats(0.0, 40.0);
        let texture = script.floats(0.0, 1.0);
        TextQuad { x, y, width, height, texture, page: script.choice(5) as i32 }
    };
    let quads: Vec<_> = (0..count).map(quad).collect();
    let (width, height) = (script.int(1, 2000), script.int(1, 2000));
    let [left, top] = script.floats(0.0, 1.5);
    let transform = matrix(script);
    let inverse = matrix(script);
    let view = TextView { width, height, left, top, inverse, transform };
    let Placed { start, plane } = placed(script);

    let eye = transform[3];
    let distance = length([start[0] - eye[0], start[1] - eye[1], start[2] - eye[2]]);
    computed(out, "size", &[space_scale(&view, distance, length(plane.up), max_height)]);
    out.int("pixel size", 24);
    computed(out, "ascent", &[0.0]);
    let position = snap_to_pixel(&view, start);
    for letter in clip_quads(&quads, 1.0 / max_height as f32, &plane) {
        // The oracle has three pages.
        let page = quads[letter.index as usize].page;
        if page < 3 {
            let [left, top, right, bottom] = letter.texture;
            let uv_area = (right - left) * (bottom - top);
            let area = area(&plane);
            computed(out, "area", &[if uv_area > 0.0 { area / uv_area } else { area }]);
            draw(out, page, position, &letter, letter.texture);
        }
    }
}

fn matrix(script: &mut Script) -> Transform {
    [
        script.floats(-1.5, 1.5),
        script.floats(-1.5, 1.5),
        script.floats(-1.5, 1.5),
        script.floats(-10.0, 10.0),
    ]
}

fn font_names(script: &mut Script, out: &mut Dump) {
    const PIECES: [&str; 14] = [
        "cz_",
        "ru_",
        "pl_",
        "cwrbody",
        "cwrtitle",
        "cwr",
        "ru_audreyshand",
        "audreyshand",
        "tahomab",
        "24",
        "impact",
        "garamond",
        "a",
        "steelfishb",
    ];
    // The table in Font.cpp.
    const FONTS: [&str; 13] = [
        "cwrtitle",
        "cwrbody",
        "cwrmono",
        "cwrserif",
        "cwrhand",
        "ru_audreyshand",
        "steelfishb",
        "impact",
        "tahomab",
        "fontmaincz",
        "couriernewb",
        "garamond",
        "audreyshand",
    ];
    let name: String = (0..script.choice(4)).map(|_| PIECES[script.choice(14)]).collect();
    let font = find_font(name.as_bytes(), &FONTS.map(str::as_bytes));
    out.text("font", font.map_or(b"", |index| FONTS[index].as_bytes()));

    let there = script.choice(8);
    let files = ["dir/a.ttf", "Fonts/a.ttf", "a.ttf"];
    let path = ["dir\\a.ttf", "dir/a.ttf", "a.ttf", "Fonts\\a.ttf", ""][script.choice(5)];
    let exists = |path: &Vec<u8>| {
        let path = String::from_utf8_lossy(path).replace('\\', "/");
        files.iter().position(|file| **file == path).is_some_and(|i| there >> i & 1 != 0)
    };
    out.text("file", &font_paths(path.as_bytes()).into_iter().find(exists).unwrap_or_default());
}
