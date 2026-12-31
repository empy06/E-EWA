//! `DrawTestPattern`: simple pictures that are drawn without queues, to check OpenGL.

use poseidon_core::math::Vector3;

use super::state::{apply_blend, apply_depth};
use super::Host;
use crate::color::PackedColor;
use crate::gl::shader::{PixelShader, VertexShader};
use crate::gl::{names, Backend};
use crate::mesh::{ScreenVertex, Uv};
use crate::pass::{BlendMode, DepthMode};

/// Does nothing if there is no pattern with this name.
pub fn draw_test_pattern(host: &mut impl Host, name: &[u8]) {
    let size = host.settings().size;
    let [w, h] = size.map(|size| size as f32);
    let backend = &*host.backend();
    match name {
        b"gradient3d" => {
            start(host, BlendMode::Opaque, DepthMode::Normal);
            let colors = [0xffff_0000, 0xff00_ff00, 0xffff_ffff, 0xff00_00ff];
            draw_quad(host, [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]], 0.5, colors);
        }
        b"colorbar" => {
            start(host, BlendMode::Opaque, DepthMode::Disabled);
            let width = w / 5.0;
            let colors = [0xffff_0000, 0xff00_ff00, 0xff00_00ff, 0xffff_ff00, 0xffff_00ff];
            for (i, color) in colors.into_iter().enumerate() {
                let [left, right] = [i, i + 1].map(|i| width * i as f32);
                draw_box(host, [left, 0.0, right, h], 0.5, color);
            }
        }
        b"clear_blue" => clear(backend, 0xff00_40ff),
        b"clear_magenta" => clear(backend, 0xffff_00ff),
        b"quad2d" => {
            clear(backend, 0xff00_0000);
            start(host, BlendMode::Opaque, DepthMode::Disabled);
            draw_box(host, [0.0, 0.0, w, h], 0.5, 0xff00_0080);
            for (margin, color) in [(0.25, 0xffcc_0000), (0.4, 0xffff_ffff)] {
                let far = 1.0 - margin;
                draw_box(host, [w * margin, h * margin, w * far, h * far], 0.5, color);
            }
        }
        b"lines2d" => {
            clear(backend, 0xff20_2020);
            start(host, BlendMode::Opaque, DepthMode::Disabled);
            let (red, green, white) = (0xffff_0000, 0xff00_ff00, 0xffff_ffff);
            for (from, to, color) in [
                ([2.0, 2.0], [w - 2.0, 2.0], red),
                ([w - 2.0, 2.0], [w - 2.0, h - 2.0], red),
                ([w - 2.0, h - 2.0], [2.0, h - 2.0], red),
                ([2.0, h - 2.0], [2.0, 2.0], red),
                ([0.0, 0.0], [w, h], green),
                ([w, 0.0], [0.0, h], green),
                ([w / 2.0, 0.0], [w / 2.0, h], white),
                ([0.0, h / 2.0], [w, h / 2.0], white),
            ] {
                draw_line(host, from, to, color);
            }
        }
        b"alpha_blend" => {
            clear(backend, 0xffff_ffff);
            start(host, BlendMode::AlphaBlend, DepthMode::Disabled);
            let extent = w * 0.25;
            for (x, y, color) in
                [(0.35, 0.35, 0x80ff_0000), (0.65, 0.35, 0x8000_ff00), (0.5, 0.65, 0x8000_00ff)]
            {
                let (x, y) = (w * x, h * y);
                draw_box(host, [x - extent, y - extent, x + extent, y + extent], 0.5, color);
            }
        }
        b"depth_test" => {
            clear(backend, 0xff00_0000);
            start(host, BlendMode::Opaque, DepthMode::Normal);
            for (near, far, z, color) in
                [(0.1, 0.9, 0.8, 0xff00_00ff), (0.3, 0.7, 0.2, 0xffff_0000)]
            {
                draw_box(host, [w * near, h * near, w * far, h * far], z, color);
            }
        }
        _ => {}
    }
}

fn clear(backend: &Backend, color: u32) {
    backend.device.clear(Some(PackedColor(color)), true);
}

/// The state for polygons that only have colours.
fn start(host: &mut impl Host, blend: BlendMode, depth: DepthMode) {
    let settings = host.settings();
    let backend = host.backend();
    backend.select_vertex_shader(VertexShader::Screen, &settings);
    let Backend { device, draw, shaders, .. } = backend;
    let gl = &*device.gl;
    shaders.constants.set_screen_size(gl, settings.size);
    shaders.select_pixel_shader(device, PixelShader::Flat, settings.sun);
    let gl = &*device.gl;
    gl.disable(names::CULL_FACE);
    draw.state.forget();
    apply_blend(gl, blend);
    apply_depth(gl, depth);
}

/// `sides` are left, top, right and bottom.
fn draw_box(host: &mut impl Host, sides: [f32; 4], z: f32, color: u32) {
    let [left, top, right, bottom] = sides;
    let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
    draw_quad(host, corners, z, [color; 4]);
}

/// 3 pixels wide.
fn draw_line(host: &mut impl Host, [x0, y0]: [f32; 2], [x1, y1]: [f32; 2], color: u32) {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let length = (dx * dx + dy * dy).sqrt();
    if length < 0.001 {
        return;
    }
    let (nx, ny) = (-dy / length * 3.0 * 0.5, dx / length * 3.0 * 0.5);
    let corners = [[x0 + nx, y0 + ny], [x1 + nx, y1 + ny], [x1 - nx, y1 - ny], [x0 - nx, y0 - ny]];
    draw_quad(host, corners, 0.5, [color; 4]);
}

/// Uses the vertex buffer of the queues, whose vertices this may replace.
fn draw_quad(host: &mut impl Host, corners: [[f32; 2]; 4], z: f32, colors: [u32; 4]) {
    let vertex = |i: usize| ScreenVertex {
        position: Vector3 { x: corners[i][0], y: corners[i][1], z },
        rhw: 1.0,
        color: PackedColor(colors[i]),
        specular: PackedColor::BLACK,
        t0: Uv::default(),
        t1: Uv::default(),
    };
    let Backend { device, draw, .. } = host.backend();
    device.bind_array(draw.buffers.screen_array);
    let gl = &*device.gl;
    gl.bind_buffer(names::ARRAY_BUFFER, draw.buffers.vertices);
    gl.buffer_sub_vertices(names::ARRAY_BUFFER, 0, &[0, 1, 2, 0, 2, 3].map(vertex));
    gl.draw_arrays(names::TRIANGLES, 0, 6);
}
