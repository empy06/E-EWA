//! Polygons and the tables of vertices they refer to:
//! `engine/Poseidon/Graphics/Rendering/Primitives` and `Rendering/Draw/ClipDraw.cpp`.
//!
//! The classes `VertexTable`, `TLVertexTable`, `Poly` and `Shape` stay in C++, where many files use
//! them; these functions borrow their arrays. Left out are the functions that nothing calls:
//! `Reflect`, `Inside`, `InsideFromX`, `SquareDistance`, `GetViewNormal`, `FitToLandscape` for a
//! `VertexTable` and `NeedsClipping` with a matrix.

mod clip;
mod edges;
pub mod flags;
mod polygon;
mod split;
mod vertices;

use poseidon_core::math::Vector3;

use crate::color::PackedColor;

pub use clip::*;
pub use edges::*;
pub use polygon::*;
pub use split::*;
pub use vertices::*;

/// `MaxPoly`: more corners do not fit into a polygon.
pub const MAX_CORNERS: usize = 192;

/// Texture coordinates: `UVPair`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Uv {
    pub u: f32,
    pub v: f32,
}

impl Uv {
    /// `t` is 0 at `self` and 1 at `other`.
    fn mix(self, other: Self, t: f32) -> Self {
        let rest = 1.0 - t;
        Self { u: self.u * rest + other.u * t, v: self.v * rest + other.v * t }
    }
}

/// A vertex with its place on the screen and its light: `TLVertex`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenVertex {
    pub position: Vector3,
    /// 1 / distance.
    pub rhw: f32,
    pub color: PackedColor,
    /// Alpha is 0 in full fog and 255 without fog.
    pub specular: PackedColor,
    pub t0: Uv,
    pub t1: Uv,
}

/// The element that a corner refers to.
pub(crate) fn at<T: Copy + Default>(elements: &[T], corner: i32) -> T {
    // DIVERGENCE: C++ reads memory outside of the array for a corner that does not exist.
    usize::try_from(corner).ok().and_then(|i| elements.get(i).copied()).unwrap_or_default()
}

/// Adds a corner to a polygon.
fn add<T>(polygon: &mut Vec<T>, corner: T) {
    // DIVERGENCE: C++ writes past the end of the polygon.
    if polygon.len() < MAX_CORNERS {
        polygon.push(corner);
    }
}

/// Where a corner is after cutting a polygon at a plane.
enum Side {
    Inside,
    Outside,
    /// On the plane.
    Both,
}

/// Goes around a polygon that a plane cuts. `cut` makes the corner between a corner and the one
/// before it if only one of them is outside. A polygon with fewer than 3 corners vanishes.
fn cut_polygon<T: Copy>(
    corners: &[T],
    is_outside: impl Fn(T) -> bool,
    mut cut: impl FnMut(T, T) -> T,
    mut emit: impl FnMut(Side, T),
) {
    let Some(mut before) = corners.last().copied().filter(|_| corners.len() >= 3) else {
        return;
    };
    let mut before_outside = is_outside(before);
    for &corner in corners {
        let outside = is_outside(corner);
        if outside != before_outside {
            emit(Side::Both, cut(corner, before));
        }
        emit(if outside { Side::Outside } else { Side::Inside }, corner);
        (before, before_outside) = (corner, outside);
    }
}

/// Whether a polygon that no plane cuts is outside. `None` if it is cut or needs a closer look.
pub(crate) fn common_side<T: Copy>(corners: &[T], is_outside: impl Fn(T) -> bool) -> Option<bool> {
    let (&first, others) = corners.split_first()?;
    let outside = is_outside(first);
    ((3..=MAX_CORNERS).contains(&corners.len())
        && others.iter().all(|&corner| is_outside(corner) == outside))
    .then_some(outside)
}

/// What has fewer than 3 corners is no polygon.
fn at_least_3<T>(mut corners: Vec<T>) -> Vec<T> {
    if corners.len() < 3 {
        corners.clear();
    }
    corners
}
