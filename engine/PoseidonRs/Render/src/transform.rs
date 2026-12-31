//! Moves the vertices of a `TLVertexTable`: from the model to the camera and from there onto the
//! screen. The first and the last part of `TransLight.cpp`.
//!
//! The versions for `V3Quads` are left out: no build defines `_KNI`, so nothing makes quads.

use poseidon_core::math::{saturate, Matrix3, Matrix4, Vector3};

use crate::mesh::{at, flags, Frustum, ScreenVertex};

/// `DoTransformPoints` without decals.
pub fn transform_points(points: &mut [Vector3], source: &[Vector3], to_view: &Matrix4) {
    for (point, source) in points.iter_mut().zip(source) {
        *point = to_view.transform(*source);
    }
}

/// How vertices are moved that face the camera.
struct Decals {
    facing: Matrix4,
    upright: Matrix4,
}

impl Decals {
    /// They keep the position and scale of the model. `camera_scale` is `ScaleMatrix`.
    fn new(to_view: &Matrix4, camera_scale: &Matrix4) -> Self {
        let position = to_view.position;
        let scale = to_view.orientation.scale();
        let place = |matrix: Matrix4| Matrix4 { position, ..matrix }.with_scale(scale);
        let upright = Matrix3::from_up_and_aside(to_view.orientation.up, Vector3::ASIDE);
        let upright = Matrix4 { orientation: upright, position: Vector3::ZERO };
        Self { facing: place(*camera_scale), upright: place(upright * *camera_scale) }
    }
}

/// The other `DoTransformPoints`. `any` and `all` are the hints that at least one vertex and all
/// of them have; they decide if they are the same.
pub fn transform_decals(
    points: &mut [Vector3],
    source: &[Vector3],
    vertex_flags: &[u32],
    [any, all]: [u32; 2],
    to_view: &Matrix4,
    camera_scale: &Matrix4,
) {
    let decals = Decals::new(to_view, camera_scale);
    let matrix = |flags: u32| match flags & flags::DECAL_MASK {
        flags::DECAL => &decals.facing,
        flags::DECAL_VERTICAL => &decals.upright,
        _ => to_view,
    };
    let common = any & flags::DECAL_MASK;
    if common == all & flags::DECAL_MASK && matches!(common, flags::DECAL | flags::DECAL_VERTICAL) {
        transform_points(points, source, matrix(common));
    } else {
        for (i, (point, source)) in points.iter_mut().zip(source).enumerate() {
            *point = matrix(at(vertex_flags, i as i32)).transform(*source);
        }
    }
}

/// `CheckClipping`: keeps those of the planes in `mask` in the flags of the vertices that a point
/// is really outside of. Returns the planes that at least one point is outside of, and those that
/// all of them are.
pub fn check_clipping(
    points: &[Vector3],
    vertex_flags: &mut [u32],
    frustum: &Frustum,
    mask: u32,
) -> (u32, u32) {
    let (mut any, mut all) = (0, mask);
    for (i, flags) in vertex_flags.iter_mut().enumerate() {
        let mut planes = 0;
        if mask != 0 {
            planes = *flags & frustum.outside(at(points, i as i32)) & mask;
            any |= planes;
            all &= planes;
        }
        *flags = planes | *flags & flags::HINTS;
    }
    (any, all)
}

/// Where on the screen something can be.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenLimits {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
}

/// A projection that moves everything a little toward the camera, for graphics cards that cannot.
pub fn bias_projection(projection: &Matrix4, add: f32, factor: f32) -> Matrix4 {
    let mut biased = *projection;
    biased.orientation.direction.z = biased.orientation.direction.z * factor + add;
    biased.position.z *= factor;
    biased
}

/// `DoPerspective`. With `vertex_flags`, vertices that are not in view are left as they are.
pub fn project_points(
    vertices: &mut [ScreenVertex],
    points: &[Vector3],
    vertex_flags: Option<&[u32]>,
    projection: &Matrix4,
    limits: &ScreenLimits,
) {
    for (i, vertex) in vertices.iter_mut().enumerate() {
        if vertex_flags.is_some_and(|flags| at(flags, i as i32) & flags::VIEW != 0) {
            continue;
        }
        let (position, rhw) = projection.project(at(points, i as i32));
        vertex.position = Vector3 {
            x: saturate(position.x, limits.min_x, limits.max_x),
            y: saturate(position.y, limits.min_y, limits.max_y),
            z: position.z,
        };
        vertex.rhw = rhw;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TURNED: Matrix4 = Matrix4 {
        orientation: Matrix3 {
            aside: Vector3::new(0.0, 0.0, 2.0),
            up: Vector3::new(0.0, 2.0, 0.0),
            direction: Vector3::new(-2.0, 0.0, 0.0),
        },
        position: Vector3::new(1.0, 2.0, 3.0),
    };

    fn moved(vertex_flags: &[u32], hints: [u32; 2]) -> Vec<Vector3> {
        let source = vec![Vector3::ASIDE; vertex_flags.len()];
        let mut points = source.clone();
        let camera = &Matrix4::IDENTITY;
        transform_decals(&mut points, &source, vertex_flags, hints, &TURNED, camera);
        points
    }

    #[test]
    fn decals() {
        const ALL: [u32; 3] = [0, flags::DECAL, flags::DECAL_VERTICAL];
        let (turned, facing) = (Vector3::new(1.0, 2.0, 5.0), Vector3::new(3.0, 2.0, 3.0));
        for (point, expected) in moved(&ALL, [0x3000, 0]).iter().zip([turned, facing, facing]) {
            assert!(point.distance(expected) < 1e-4, "{point:?}");
        }
        // The hints are more important than the flags.
        assert!(moved(&ALL, [flags::DECAL; 2]).iter().all(|&p| p.distance(facing) < 1e-4));
    }

    #[test]
    fn clipping() {
        let frustum = Frustum { near: 1.0, far: 10.0, ..Frustum::default() };
        let points = [Vector3::FORWARD * 20.0, Vector3::new(5.0, 0.0, 20.0)];
        let all = flags::HINTS | flags::VIEW;
        let mut planes = [all, flags::LEFT];
        assert_eq!(check_clipping(&points, &mut planes, &frustum, flags::VIEW), (flags::BACK, 0));
        assert_eq!(planes, [flags::HINTS | flags::BACK, 0]);
        assert_eq!(check_clipping(&points, &mut planes, &frustum, 0), (0, 0));
        assert_eq!(planes, [flags::HINTS, 0]);
    }

    #[test]
    fn projection() {
        let limits = ScreenLimits { min_x: 0.0, max_x: 1.0, min_y: -5.0, max_y: 5.0 };
        let points = [Vector3::new(4.0, 6.0, 2.0); 2];
        let mut vertices = [ScreenVertex::default(); 2];
        let flags = [0, flags::BACK];
        project_points(&mut vertices, &points, Some(&flags), &Matrix4::IDENTITY, &limits);
        assert_eq!((vertices[0].position.x, vertices[0].position.y), (1.0, 3.0));
        assert_eq!((vertices[0].rhw, vertices[1]), (0.5, ScreenVertex::default()));
        project_points(&mut vertices, &points, None, &Matrix4::IDENTITY, &limits);
        assert_eq!(vertices[1], vertices[0]);
        let biased = bias_projection(&TURNED, 1.0, 2.0);
        assert_eq!((biased.orientation.direction.z, biased.position.z), (1.0, 6.0));
    }
}
