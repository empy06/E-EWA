//! Cuts polygons on the screen at the edges of a rectangle:
//! `engine/Poseidon/Graphics/Rendering/Primitives/Clip2D.hpp`.
//!
//! Only compared so far: the game keeps the inline C++, and the OpenGL backend will use this (G5).

use crate::color::{Color, PackedColor};

/// `Rect2DPixel` and `Rect2DAbs`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect2d {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// `Vertex2DPixel` and `Vertex2DAbs`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex2d {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
    /// Texture coordinates.
    pub u: f32,
    pub v: f32,
    pub color: PackedColor,
}

impl Default for Vertex2d {
    fn default() -> Self {
        let color = PackedColor::default();
        Self { x: 0.0, y: 0.0, z: 0.5, w: 1.0, u: 0.0, v: 0.0, color }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    /// How far a vertex is from this edge; negative outside.
    pub fn inside(self, vertex: &Vertex2d, rect: &Rect2d) -> f32 {
        match self {
            Self::Left => vertex.x - rect.x,
            Self::Right => rect.x + rect.w - vertex.x,
            Self::Top => vertex.y - rect.y,
            Self::Bottom => rect.y + rect.h - vertex.y,
        }
    }
}

/// Replaces the content of `clipped` by the part of the polygon that is inside of one edge.
pub fn clip_2d(rect: &Rect2d, edge: Edge, vertices: &[Vertex2d], clipped: &mut Vec<Vertex2d>) {
    clipped.clear();
    // DIVERGENCE: without vertices, C++ reads the one before the first.
    let Some(mut before) = vertices.last() else {
        return;
    };
    let mut before_inside = edge.inside(before, rect);
    for vertex in vertices {
        let inside = edge.inside(vertex, rect);
        if (inside < 0.0) != (before_inside < 0.0) {
            let part = inside.abs() / (inside.abs() + before_inside.abs());
            clipped.push(between(vertex, before, part));
        }
        if inside >= 0.0 {
            clipped.push(*vertex);
        }
        (before, before_inside) = (vertex, inside);
    }
}

/// `part` is 0 at `a` and 1 at `b`.
fn between(a: &Vertex2d, b: &Vertex2d, part: f32) -> Vertex2d {
    let rest = 1.0 - part;
    let mix = |a: f32, b: f32| a * rest + b * part;
    Vertex2d {
        x: mix(a.x, b.x),
        y: mix(a.y, b.y),
        z: mix(a.z, b.z),
        w: mix(a.w, b.w),
        u: mix(a.u, b.u),
        v: mix(a.v, b.v),
        color: (Color::from(a.color) * rest + Color::from(b.color) * part).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: Rect2d = Rect2d { x: 10.0, y: 20.0, w: 100.0, h: 50.0 };

    fn square(x: f32, y: f32) -> Vec<Vertex2d> {
        let corner = |dx, dy, color| Vertex2d {
            x: x + dx,
            y: y + dy,
            u: dx,
            color: PackedColor(color),
            ..Default::default()
        };
        vec![
            corner(0.0, 0.0, 0xff00_0000),
            corner(40.0, 0.0, 0xffff_ffff),
            corner(40.0, 40.0, 0xffff_ffff),
            corner(0.0, 40.0, 0xff00_0000),
        ]
    }

    fn corners(edge: Edge, vertices: &[Vertex2d]) -> Vec<[f32; 2]> {
        let mut clipped = square(0.0, 0.0);
        clip_2d(&RECT, edge, vertices, &mut clipped);
        clipped.iter().map(|vertex| [vertex.x, vertex.y]).collect()
    }

    #[test]
    fn one_edge() {
        let vertices = square(90.0, 0.0);
        let right = [[90.0, 0.0], [110.0, 0.0], [110.0, 40.0], [90.0, 40.0]];
        assert_eq!(corners(Edge::Right, &vertices), right);
        let top = [[90.0, 20.0], [130.0, 20.0], [130.0, 40.0], [90.0, 40.0]];
        assert_eq!(corners(Edge::Top, &vertices), top);
        assert_eq!(corners(Edge::Left, &vertices).len(), 4);
        assert_eq!(corners(Edge::Bottom, &square(0.0, 100.0)), [[0.0; 2]; 0]);
        assert_eq!(corners(Edge::Bottom, &[]), [[0.0; 2]; 0]);
    }

    #[test]
    fn other_numbers_follow() {
        let mut clipped = Vec::new();
        clip_2d(&RECT, Edge::Right, &square(90.0, 30.0), &mut clipped);
        let cut = clipped[1];
        assert_eq!((cut.u, cut.z, cut.w, cut.color), (20.0, 0.5, 1.0, PackedColor(0xff80_8080)));
    }
}
