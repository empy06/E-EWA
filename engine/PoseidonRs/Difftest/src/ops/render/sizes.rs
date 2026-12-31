use std::path::Path;

use poseidon_formats::paa::Format;
use poseidon_render::frame::*;
use poseidon_render::mipmap::compute_layout;
use poseidon_render::window::*;

use super::{ints, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const SIZES: Op = Op { name: "render_sizes", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(24, 60, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(5) {
        0 => texture(script, out),
        1 => mip_level(script, out),
        2 => window(script, out),
        3 => conventions(script, out),
        _ => fan(script, out),
    }
}

/// Sizes in bytes that do not fit in an int are undefined in C++, so textures stay below this.
const LIMIT: i32 = 0x4000;

/// Usually a power of two, as textures have it.
fn side(script: &mut Script) -> i32 {
    if script.flag() {
        1 << script.choice(13)
    } else {
        script.int(-2, 70)
    }
}

fn texture(script: &mut Script, out: &mut Dump) {
    let desc = TextureDesc {
        width: side(script),
        height: side(script),
        mip_count: script.int(0, 9),
        format: PixelFormat::VALUES[script.choice(8)],
        source_has_alpha: script.flag(),
    };
    let format = desc.format;
    out.int("block", format.block_width());
    out.int("bytes", format.bytes_per_element());
    out.int("alpha", format.has_alpha());
    out.int("compressed", format.is_compressed());
    out.int("stride", format.row_stride(desc.width % LIMIT));
    out.int("mips", max_mip_count(desc.width, desc.height));
    out.int("mip", mip_dim(desc.width, script.int(-1, 33)));
    let error = desc.validate().err();
    out.text("error", error.map_or_else(String::new, |error| error.to_string()).as_bytes());
}

fn mip_level(script: &mut Script, out: &mut Dump) {
    const FORMATS: [Format; 10] = [
        Format::P8,
        Format::Ai88,
        Format::Argb1555,
        Format::Argb4444,
        Format::Argb8888,
        Format::Dxt1,
        Format::Dxt2,
        Format::Dxt3,
        Format::Dxt4,
        Format::Dxt5,
    ];
    let format = FORMATS[script.choice(10)];
    let layout = compute_layout(format, side(script) % LIMIT, side(script) % LIMIT);
    ints(out, "layout", [layout.tight_pitch, layout.row_count, layout.data_size]);
}

fn display(script: &mut Script) -> DisplayMode {
    DisplayMode {
        width: script.int(-1, 3000),
        height: script.int(-1, 2000),
        refresh: script.int(-1, 144),
    }
}

fn window(script: &mut Script, out: &mut Dump) {
    const MODES: [&[u8]; 7] =
        [b"windowed", b"exclusive", b"borderless", b"", b"Windowed", b"windowed ", b"exclusive\0"];
    let mode = MODES[script.choice(7)];
    let (wanted, desktop) = (display(script), display(script));
    let placement = resolve_window_placement(mode, wanted, desktop);
    out.int("mode", placement.mode as i32);
    let DisplayMode { width, height, refresh } = placement.display;
    ints(out, "display", [width, height, refresh]);
    // The middle of the screen is the smallest int in C++.
    let (x, y) = placement.position.unwrap_or((i32::MIN, i32::MIN));
    ints(out, "position", [x, y]);

    let metrics = WindowMetrics {
        logical_width: script.int(-1, 2),
        logical_height: script.int(-1, 2),
        drawable_width: script.int(-1, 2),
        drawable_height: script.int(-1, 2),
    };
    let (width, height) = metrics.windowed_mode_size();
    ints(out, "size", [width, height]);
    let (width, height) = (script.int(-1, 2), script.int(-1, 2));
    out.int("applied", metrics.is_applied(width, height));
}

fn conventions(script: &mut Script, out: &mut Dump) {
    let points = std::array::from_fn(|_| script.floats(-2.0, 2.0));
    out.int("winding", winding_2d(points) as u8);
    out.int("front", FRONT_FACE_WINDING as u8);
    out.float("forward", Handedness::VALUES[script.choice(2)].view_forward_z_sign());
    out.float("forward", VIEW_SPACE_HANDEDNESS.view_forward_z_sign());
    out.float("centre", PixelCentre::VALUES[script.choice(2)].offset());
    out.float("centre", PIXEL_CENTRE.offset());

    let flags = MapFlags::from_bits(script.bits());
    out.int("flags", flags.valid_for(BufferUsage::Static));
    out.int("flags", flags.valid_for(BufferUsage::Dynamic));
    let offset = Draw::index_byte_offset(script.int(0, 1000), [2, 4][script.choice(2)]);
    out.int("offset", offset as i64);
}

fn fan(script: &mut Script, out: &mut Dump) {
    let vertices = script.choice(40) as i32 - 2;
    let mut indices = vec![7; script.choice(3)];
    let count = append_fan_indices(&mut indices, vertices, script.bits() as u16);
    out.int("count", count);
    ints(out, "index", indices);
    // A quarter, for the same reason.
    let vertices = script.int(-4, 40) / 4;
    ints(out, "fan", [fan_triangle_count(vertices), fan_index_count(vertices)]);
}
