//! `EngineGL33_2D.cpp`, and the decals and points of `EngineGL33_DrawShared.cpp`: makes polygons of
//! vertices on the screen and queues them.

use poseidon_core::math::{inv_sqrt, larger, round, round_down, smaller, Vector3};

use super::queue::{add_with, queue_fan, queue_polygon, select, set_mode, Mode};
use super::{begin_screen_pass, Host, Picture};
use crate::clip_2d::{clip_2d, Edge, Rect2d, Vertex2d};
use crate::color::PackedColor;
use crate::mesh::{ScreenVertex, Uv};

/// `Draw2DPars`: a picture that may be turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flat {
    pub picture: Picture,
    /// Top left, top right, bottom right and bottom left.
    pub colors: [PackedColor; 4],
    /// Of the texture, at these corners. The fourth follows from them.
    pub top_left: Uv,
    pub top_right: Uv,
    pub bottom_left: Uv,
}

/// One end of a line on the screen.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineEnd {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// 1 / distance.
    pub rhw: f32,
    pub color: PackedColor,
}

/// Black, and no fog.
const PLAIN: PackedColor = PackedColor::BLACK;

/// More corners than this cannot be drawn.
const MAX_CORNERS: usize = 32;

/// The part of a line from `begin` to `end` that is between `low` and `high`, and where this part
/// begins and ends, from 0 to 1. `size` is how long the whole line is.
fn cut(begin: f32, end: f32, low: f32, high: f32, size: f32) -> ([f32; 2], [f32; 2]) {
    let mut line = [begin, end];
    let mut part = [0.0, 1.0];
    if begin < low {
        part[0] = (low - begin) / size;
        line[0] = low;
    }
    if end > high {
        part[1] = 1.0 - (end - high) / size;
        line[1] = high;
    }
    (line, part)
}

/// `Draw2D`. `size` is that of the window.
pub fn draw_2d(host: &mut impl Host, flat: &Flat, rect: &Rect2d, clip: &Rect2d, size: [i32; 2]) {
    let [width, height] = size.map(|size| size as f32);
    let (left, right) = (larger(clip.x, 0.0), smaller(clip.x + clip.w, width));
    let (top, bottom) = (larger(clip.y, 0.0), smaller(clip.y + clip.h, height));
    let ([x0, x1], [u0, u1]) = cut(rect.x, rect.x + rect.w, left, right, rect.w);
    let ([y0, y1], [v0, v1]) = cut(rect.y, rect.y + rect.h, top, bottom, rect.h);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let Flat { picture, colors, top_left, top_right, bottom_left } = flat;
    let mix = |start: f32, right: f32, down: f32, x: f32, y: f32| {
        start + x * (right - start) + y * (down - start)
    };
    let uv = |x, y| Uv {
        u: mix(top_left.u, top_right.u, bottom_left.u, x, y),
        v: mix(top_left.v, top_right.v, bottom_left.v, x, y),
    };
    let corner = |x, y, uv, color| ScreenVertex {
        position: Vector3 { x, y, z: 0.5 },
        rhw: 1.0,
        color,
        specular: PLAIN,
        t0: uv,
        t1: Uv::default(),
    };
    set_mode(host, Mode::Flat);
    begin_screen_pass(host);
    add_with(host, 4, |to| {
        to.copy_from_slice(&[
            corner(x0, y0, uv(u0, v0), colors[0]),
            corner(x1, y0, uv(u1, v0), colors[1]),
            corner(x1, y1, uv(u1, v1), colors[2]),
            corner(x0, y1, uv(u0, v1), colors[3]),
        ]);
    });
    select(host, picture);
    queue_polygon(host, 4);
}

/// `DrawLine`: 3 pixels wide. `is_dotted` repeats the texture every pixel.
pub fn draw_line(
    host: &mut impl Host,
    picture: &Picture,
    [begin, end]: &[LineEnd; 2],
    is_dotted: bool,
    clip: &Rect2d,
) {
    let (dx, dy) = (end.x - begin.x, end.y - begin.y);
    let square = dx * dx + dy * dy;
    let inverse = if square > 0.0 { inv_sqrt(square) } else { 1.0 };
    // As wide as one pixel, at a right angle to the line.
    let (across_x, across_y) = (dy * inverse, -dx * inverse);
    let side = |from: f32, across: f32| (f64::from(from) - f64::from(across) * 1.5) as f32;
    let far_u = if is_dotted { square * inverse } else { 0.1 };
    let corners = |at: &LineEnd, u| {
        let (x, y) = (side(at.x, across_x), side(at.y, across_y));
        let LineEnd { z, rhw: w, color, .. } = *at;
        let near = Vertex2d { x, y, z, w, u, v: 0.25, color };
        (near, Vertex2d { x: x + across_x * 3.0, y: y + across_y * 3.0, v: 1.0, ..near })
    };
    let (a, b) = corners(begin, 0.0);
    let (d, c) = corners(end, far_u);
    draw_poly(host, picture, &[a, b, c, d], clip, None);
}

/// `DrawPoly`: a convex polygon. `clip` does not know about `offset`.
pub fn draw_poly(
    host: &mut impl Host,
    picture: &Picture,
    vertices: &[Vertex2d],
    clip: &Rect2d,
    offset: Option<[f32; 2]>,
) {
    // In the order in which they are cut.
    let edges = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];
    let (mut any, mut all) = ([false; 4], [true; 4]);
    for &Vertex2d { x, y, .. } in vertices {
        let above = y < clip.y;
        let before = x < clip.x;
        let outside =
            [above, !above && y > clip.y + clip.h, before, !before && x > clip.x + clip.w];
        for ((any, all), outside) in any.iter_mut().zip(&mut all).zip(outside) {
            *any |= outside;
            *all &= outside;
        }
    }
    if all.contains(&true) {
        return;
    }
    if !any.contains(&true) {
        return queue_poly(host, picture, vertices, offset);
    }
    let [mut from, mut to] = std::mem::take(&mut host.backend().draw.clipped);
    from.clear();
    from.extend_from_slice(vertices);
    for (edge, _) in edges.into_iter().zip(any).filter(|(_, any)| *any) {
        clip_2d(clip, edge, &from, &mut to);
        std::mem::swap(&mut from, &mut to);
    }
    if from.len() >= 3 {
        queue_poly(host, picture, &from, offset);
    }
    host.backend().draw.clipped = [from, to];
}

fn queue_poly(
    host: &mut impl Host,
    picture: &Picture,
    vertices: &[Vertex2d],
    offset: Option<[f32; 2]>,
) {
    // DIVERGENCE: C++ has already written past the end of its arrays if there are more.
    let vertices = &vertices[..vertices.len().min(MAX_CORNERS)];
    set_mode(host, Mode::Flat);
    begin_screen_pass(host);
    add_with(host, vertices.len(), |to| {
        for (to, from) in to.iter_mut().zip(vertices) {
            let &Vertex2d { mut x, mut y, z, w, u, v, color } = from;
            // Adding 0 would not be the same: it changes -0.
            if let Some([left, top]) = offset {
                (x, y) = (x + left, y + top);
            }
            *to = ScreenVertex {
                position: Vector3 { x, y, z },
                rhw: w,
                color,
                specular: PLAIN,
                t0: Uv { u, v },
                t1: Uv::default(),
            };
        }
    });
    select(host, picture);
    queue_polygon(host, vertices.len());
}

/// `DrawDecal`: a picture that faces the viewer, `extent` to each side of `center`. With
/// `has_alpha_fog`, `color` has the fog already; else its alpha is how much light gets through.
/// `size` is that of the window.
pub fn draw_decal(
    host: &mut impl Host,
    picture: &Picture,
    (center, rhw): (Vector3, f32),
    extent: [f32; 2],
    color: PackedColor,
    has_alpha_fog: bool,
    size: [i32; 2],
) {
    let cut = |center: f32, extent: f32, size: i32| {
        cut(center - extent, center + extent, 0.0, size as f32, 2.0 * extent)
    };
    let ([x0, x1], [u0, u1]) = cut(center.x, extent[0], size[0]);
    let ([y0, y1], [v0, v1]) = cut(center.y, extent[1], size[1]);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let alpha = color.0 & 0xff00_0000;
    let (color, specular) = if has_alpha_fog {
        (color, PLAIN)
    } else {
        (PackedColor(color.0 | 0xff00_0000), PackedColor(0xff00_0000 - alpha))
    };
    let corner = |x, y, u, v| ScreenVertex {
        position: Vector3 { x, y, z: center.z },
        rhw,
        color,
        specular,
        t0: Uv { u, v },
        t1: Uv::default(),
    };
    set_mode(host, Mode::Mesh);
    begin_screen_pass(host);
    add_with(host, 4, |to| {
        to.copy_from_slice(&[
            corner(x0, y0, u0, v0),
            corner(x1, y0, u1, v0),
            corner(x1, y1, u1, v1),
            corner(x0, y1, u0, v1),
        ]);
    });
    select(host, picture);
    queue_fan(host, &[0, 1, 2, 3]);
}

/// A point of `DrawPoints`, such as a star, with the current picture: a square of 2 pixels whose
/// corners share the light by how near they are. Points without fog.
pub fn draw_point(host: &mut impl Host, point: &ScreenVertex) {
    let color = point.color;
    let alpha = color.0 >> 24;
    if alpha < 8 {
        return; // cannot be seen
    }
    let alpha = alpha as f32;
    let (x, y) = (point.position.x, point.position.y);
    let (left, top) = (round_down(x) as f32, round_down(y) as f32);
    let (right_part, lower_part) = (x - left, y - top);
    let (left_part, upper_part) = (1.0 - right_part, 1.0 - lower_part);
    let corner = |add_x: f32, add_y: f32, x_part: f32, y_part: f32| ScreenVertex {
        position: Vector3 { x: left + add_x, y: top + add_y, z: point.position.z },
        color: color.with_alpha(round(x_part * y_part * alpha).clamp(0, 255)),
        specular: PLAIN,
        ..*point
    };
    add_with(host, 4, |to| {
        to.copy_from_slice(&[
            corner(0.5, 0.5, left_part, upper_part),
            corner(2.5, 0.5, right_part, upper_part),
            corner(2.5, 2.5, right_part, lower_part),
            corner(0.5, 2.5, left_part, lower_part),
        ]);
    });
    queue_fan(host, &[0, 1, 2, 3]);
}
