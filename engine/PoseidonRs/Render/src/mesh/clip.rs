//! `ClipDraw.cpp`: cuts polygons of a [`Table`], whose points are as the camera sees them.

use poseidon_core::math::{larger, smaller, Matrix4, Plane, Vector3};

use super::{add, at, at_least_3, cut_polygon, flags, ScreenVertex, Side, Uv, MAX_CORNERS};
use crate::color::{Color, PackedColor};

/// What a camera sees, scaled so that the planes at the sides have an angle of 45 degrees.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frustum {
    pub near: f32,
    pub far: f32,
    /// One more plane.
    pub user: Plane,
    pub has_user: bool,
}

impl Frustum {
    /// `NeedsClipping`: outside of which planes a point is.
    pub fn outside(&self, point: Vector3) -> u32 {
        let Vector3 { x, y, z } = point;
        let planes = [
            (z < self.near, flags::FRONT),
            (z > self.far, flags::BACK),
            (z < -x, flags::LEFT),
            (z < x, flags::RIGHT),
            (z < -y, flags::TOP),
            (z < y, flags::BOTTOM),
            (self.has_user && self.user.distance(point) < 0.0, flags::USER_PLANE),
        ];
        planes.iter().filter(|(outside, _)| *outside).fold(0, |all, (_, flag)| all | flag)
    }

    /// The planes in the order in which polygons are cut.
    fn planes(&self) -> [(u32, Plane); 7] {
        let side = |x, y| Plane { normal: Vector3::new(x, y, 1.0), d: 0.0 };
        let depth = |z, d| Plane { normal: Vector3::new(0.0, 0.0, z), d };
        [
            (flags::FRONT, depth(1.0, -self.near)),
            (flags::BACK, depth(-1.0, self.far)),
            (flags::LEFT, side(1.0, 0.0)),
            (flags::RIGHT, side(-1.0, 0.0)),
            (flags::TOP, side(0.0, 1.0)),
            (flags::BOTTOM, side(0.0, -1.0)),
            (flags::USER_PLANE, self.user),
        ]
    }
}

/// The arrays of a `TLVertexTable`, of the same length. The points can be a slice that may change.
#[derive(Clone, Copy, Default)]
pub struct Table<'a, Points = &'a [Vector3]> {
    pub points: Points,
    pub vertices: &'a [ScreenVertex],
}

/// A corner of a polygon and the flags of its vertex.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Corner {
    pub index: i32,
    pub flags: u32,
}

/// A vertex to append to the table. It has no place on the screen yet.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NewVertex {
    pub point: Vector3,
    pub flags: u32,
    pub color: PackedColor,
    pub specular: PackedColor,
    pub t0: Uv,
    pub t1: Uv,
}

/// Cuts polygons of a table and keeps the new vertices. The first of them has the number after the
/// last one of the table.
pub struct Cutter<'a, Points = &'a [Vector3]> {
    table: Table<'a, Points>,
    new: Vec<NewVertex>,
    /// The corners that are cut and whether they are outside; kept to use the memory again.
    sides: Vec<(Corner, bool)>,
}

impl<'a, Points: AsRef<[Vector3]>> Cutter<'a, Points> {
    pub fn new(table: Table<'a, Points>) -> Self {
        Self { table, new: Vec::new(), sides: Vec::new() }
    }

    /// The new vertices, to be appended in this order.
    pub fn into_new(self) -> Vec<NewVertex> {
        self.new
    }

    /// `Clip` to all planes in `planes`, using the flags of the vertices. `None` if there is
    /// nothing to do.
    pub fn clip(
        &mut self,
        corners: &[Corner],
        frustum: &Frustum,
        planes: u32,
    ) -> Option<Vec<Corner>> {
        let any = corners.iter().fold(0, |any, corner| any | corner.flags);
        (any != 0).then(|| self.clip_own(corners.to_vec(), frustum, planes))
    }

    /// `clip` for corners that nobody needs afterwards.
    pub(crate) fn clip_own(
        &mut self,
        mut polygon: Vec<Corner>,
        frustum: &Frustum,
        planes: u32,
    ) -> Vec<Corner> {
        let any = polygon.iter().fold(0, |any, corner| any | corner.flags);
        if any != 0 && polygon.iter().fold(planes, |all, corner| all & corner.flags) != 0 {
            return Vec::new();
        }
        for (flag, plane) in frustum.planes() {
            if planes & any & flag != 0 {
                polygon =
                    self.cut(polygon, &plane, Some(frustum), |_, corner| corner.flags & flag != 0);
            }
        }
        polygon
    }

    /// `CheckClip`: the same by the positions of the vertices, which may not match their flags.
    /// The plane of the user does not count.
    pub fn check_clip(
        &mut self,
        corners: &[Corner],
        frustum: &Frustum,
        planes: u32,
    ) -> Vec<Corner> {
        self.check_clip_own(corners.to_vec(), frustum, planes)
    }

    /// `check_clip` for corners that nobody needs afterwards.
    pub(crate) fn check_clip_own(
        &mut self,
        mut polygon: Vec<Corner>,
        frustum: &Frustum,
        planes: u32,
    ) -> Vec<Corner> {
        for (flag, plane) in frustum.planes() {
            if planes & flags::VIEW & flag != 0 {
                polygon = self.cut(polygon, &plane, None, |cutter, corner| {
                    plane.distance(cutter.point(corner)) < 0.0
                });
            }
        }
        polygon
    }

    /// `Clip` at one plane.
    fn cut(
        &mut self,
        corners: Vec<Corner>,
        plane: &Plane,
        frustum: Option<&Frustum>,
        is_outside: impl Fn(&Self, Corner) -> bool,
    ) -> Vec<Corner> {
        // This runs for every plane and polygon of a frame, and most are inside.
        if corners.len() <= MAX_CORNERS && !corners.iter().any(|&corner| is_outside(self, corner)) {
            return at_least_3(corners);
        }
        let mut sides = std::mem::take(&mut self.sides);
        sides.clear();
        sides.extend(corners.iter().map(|&corner| (corner, is_outside(self, corner))));
        let mut inside = corners;
        inside.clear();
        inside.reserve(sides.len() + 1);
        cut_polygon(
            &sides,
            |(_, outside)| outside,
            |(a, _), (b, _)| {
                // The edge that two polygons share is cut in the same direction, and so rounded in
                // the same way.
                let (a, b) = if is_before(self.point(a), self.point(b)) { (b, a) } else { (a, b) };
                (self.between(a, b, plane, frustum), false)
            },
            |side, (corner, _)| {
                if !matches!(side, Side::Outside) {
                    add(&mut inside, corner);
                }
            },
        );
        self.sides = sides;
        at_least_3(inside)
    }

    /// `Split`: the part of a polygon in front of a plane and that behind it.
    pub fn split(&mut self, corners: &[Corner], plane: &Plane) -> [Vec<Corner>; 2] {
        let part = || Vec::with_capacity(corners.len() + 2);
        let (mut inside, mut outside) = (part(), part());
        let mut sides = std::mem::take(&mut self.sides);
        sides.clear();
        let is_outside = |corner| plane.distance(self.point(corner)) < 0.0;
        sides.extend(corners.iter().map(|&corner| (corner, is_outside(corner))));
        cut_polygon(
            &sides,
            |(_, outside)| outside,
            |(a, _), (b, _)| (self.between(a, b, plane, None), false),
            |side, (corner, _)| {
                if !matches!(side, Side::Inside) {
                    add(&mut outside, corner);
                }
                if !matches!(side, Side::Outside) {
                    add(&mut inside, corner);
                }
            },
        );
        self.sides = sides;
        [at_least_3(inside), at_least_3(outside)]
    }

    fn new_vertex(&self, corner: Corner) -> Option<&NewVertex> {
        let index = usize::try_from(corner.index).ok()?;
        self.new.get(index.checked_sub(self.table.points.as_ref().len())?)
    }

    pub(crate) fn point(&self, corner: Corner) -> Vector3 {
        self.new_vertex(corner)
            .map_or_else(|| at(self.table.points.as_ref(), corner.index), |vertex| vertex.point)
    }

    fn vertex(&self, corner: Corner) -> NewVertex {
        self.new_vertex(corner).copied().unwrap_or_else(|| {
            let ScreenVertex { color, specular, t0, t1, .. } =
                at(self.table.vertices, corner.index);
            NewVertex { color, specular, t0, t1, ..Default::default() }
        })
    }

    /// `Interpolate`: a new vertex where an edge meets the plane.
    fn between(
        &mut self,
        a: Corner,
        b: Corner,
        plane: &Plane,
        frustum: Option<&Frustum>,
    ) -> Corner {
        let (from, to) = (self.point(a), self.point(b));
        let t = intersect(from, to, plane);
        let point = mix(from, to, t);
        let flags = a.flags & b.flags & flags::HINTS;
        let flags = flags | frustum.map_or(0, |frustum| frustum.outside(point));
        let (from, to) = (self.vertex(a), self.vertex(b));
        let mix_color = |from: PackedColor, to: PackedColor| {
            PackedColor::from(Color::from(from) * (1.0 - t) + Color::from(to) * t)
        };
        let index = self.table.points.as_ref().len() + self.new.len();
        if self.new.capacity() == 0 {
            self.new.reserve(32);
        }
        self.new.push(NewVertex {
            point,
            flags,
            color: mix_color(from.color, to.color),
            specular: mix_color(from.specular, to.specular),
            t0: from.t0.mix(to.t0, t),
            t1: from.t1.mix(to.t1, t),
        });
        // C++ keeps the number in 16 bits, so it is lost for a table with more than 32767 vertices.
        // DIVERGENCE: C++ also uses the wrong number when it cuts at the next plane.
        Corner { index: i32::try_from(index).unwrap_or(i32::MAX), flags }
    }
}

impl Cutter<'_, &mut [Vector3]> {
    /// `fit_to_landscape` for corners that may be new vertices.
    pub(crate) fn fit_to_landscape(
        &mut self,
        corners: &[Corner],
        to_world: &Matrix4,
        to_view: &Matrix4,
        y: f32,
        mut surface: impl FnMut(f32, f32) -> f32,
    ) {
        for &corner in corners {
            let fitted =
                fit_point(self.point(corner), corner.flags, to_world, to_view, y, &mut surface);
            let count = self.table.points.len();
            let Ok(index) = usize::try_from(corner.index) else {
                continue;
            };
            if let Some(point) = self.table.points.get_mut(index) {
                *point = fitted;
            } else if let Some(vertex) = self.new.get_mut(index - count) {
                vertex.point = fitted;
            }
        }
    }
}

impl<Points: AsRef<[Vector3]>> Cutter<'_, Points> {
    /// Marks the corners of a finished polygon as inside of all planes: because of rounding, some
    /// seem to be outside. `flags` are those of the table.
    pub(crate) fn mark_inside(&mut self, corners: impl Iterator<Item = i32>, flags: &mut [u32]) {
        let count = self.table.points.as_ref().len();
        for index in corners.filter_map(|corner| usize::try_from(corner).ok()) {
            if let Some(vertex) = index.checked_sub(count).and_then(|new| self.new.get_mut(new)) {
                vertex.flags &= !flags::VIEW;
            } else if let Some(flags) = flags.get_mut(index) {
                *flags &= !flags::VIEW;
            }
        }
    }
}

/// `Intersect`: where between two points a plane is; 0 at the first.
pub(super) fn intersect(from: Vector3, to: Vector3, plane: &Plane) -> f32 {
    plane.distance(from) / (from - to).dot(plane.normal)
}

pub(super) fn mix(from: Vector3, to: Vector3, t: f32) -> Vector3 {
    from * (1.0 - t) + to * t
}

/// `Dominance`: some order of points.
fn is_before(a: Vector3, b: Vector3) -> bool {
    let difference = [a.z - b.z, a.y - b.y, a.x - b.x];
    difference.iter().find(|d| **d != 0.0 && !d.is_nan()).is_some_and(|&d| d < 0.0)
}

/// `FitToLandscape`: moves corners that belong on, below or above the ground there. The matrices
/// are from the view to the world and back, and `surface` has the height at x and z.
pub fn fit_to_landscape(
    corners: &[Corner],
    points: &mut [Vector3],
    to_world: &Matrix4,
    to_view: &Matrix4,
    y: f32,
    mut surface: impl FnMut(f32, f32) -> f32,
) {
    for corner in corners {
        // DIVERGENCE: C++ writes outside of the table for a corner that does not exist.
        let point = usize::try_from(corner.index).ok().and_then(|index| points.get_mut(index));
        let Some(point) = point else {
            continue;
        };
        *point = fit_point(*point, corner.flags, to_world, to_view, y, &mut surface);
    }
}

fn fit_point(
    point: Vector3,
    flags: u32,
    to_world: &Matrix4,
    to_view: &Matrix4,
    y: f32,
    mut surface: impl FnMut(f32, f32) -> f32,
) -> Vector3 {
    let mut world = to_world.transform(point);
    let ground = surface(world.x, world.z);
    world.y = match flags & flags::LAND_MASK {
        flags::LAND_ON => ground + y,
        flags::LAND_UNDER => smaller(ground, world.y),
        flags::LAND_ABOVE => larger(ground + y, world.y),
        _ => world.y,
    };
    to_view.transform(world)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRUSTUM: Frustum = Frustum {
        near: 1.0,
        far: 100.0,
        user: Plane { normal: Vector3::UP, d: 0.0 },
        has_user: true,
    };

    /// A square of 4 by 4 that is half outside at the right.
    const POINTS: [Vector3; 4] = [
        Vector3::new(8.0, 1.0, 10.0),
        Vector3::new(8.0, 5.0, 10.0),
        Vector3::new(12.0, 5.0, 10.0),
        Vector3::new(12.0, 1.0, 10.0),
    ];

    fn vertices() -> Vec<ScreenVertex> {
        POINTS
            .iter()
            .map(|point| ScreenVertex {
                color: PackedColor(if point.x > 10.0 { !0 } else { 0 }),
                t0: Uv { u: point.x, v: point.y },
                ..Default::default()
            })
            .collect()
    }

    fn corners(more: u32) -> Vec<Corner> {
        (0..)
            .zip(POINTS)
            .map(|(i, p)| Corner { index: i, flags: FRUSTUM.outside(p) | more })
            .collect()
    }

    fn indices(corners: &[Corner]) -> Vec<i32> {
        corners.iter().map(|corner| corner.index).collect()
    }

    #[test]
    fn planes() {
        let outside = |x, y, z| FRUSTUM.outside(Vector3::new(x, y, z));
        assert_eq!(outside(0.0, 0.0, 2.0), 0);
        assert_eq!(outside(-3.0, 3.0, 2.0), flags::LEFT | flags::BOTTOM);
        assert_eq!(outside(3.0, -3.0, 2.0), flags::RIGHT | flags::TOP | flags::USER_PLANE);
        assert_eq!(outside(0.0, 0.0, 200.0), flags::BACK);
        assert_eq!(outside(0.0, 0.0, 0.5), flags::FRONT);
        let without = Frustum { has_user: false, ..FRUSTUM };
        assert_eq!(without.outside(Vector3::new(0.0, -1.0, 2.0)), 0);
    }

    #[test]
    fn clipping() {
        let vertices = vertices();
        let mut cutter = Cutter::new(Table { points: &POINTS, vertices: &vertices });
        let clipped = cutter.clip(&corners(0x100), &FRUSTUM, flags::VIEW).unwrap();
        assert_eq!(indices(&clipped), [4, 0, 1, 5]);
        let new = cutter.into_new();
        assert_eq!(new[1].point, Vector3::new(10.0, 5.0, 10.0));
        assert_eq!(
            (new[0].t0.u, new[0].color, new[0].flags),
            (10.0, PackedColor(0x8080_8080), 0x100)
        );

        let mut cutter = Cutter::new(Table { points: &POINTS, vertices: &vertices });
        assert_eq!(cutter.clip(&corners(0)[..2], &FRUSTUM, flags::VIEW), None);
        assert_eq!(cutter.clip(&corners(0)[2..], &FRUSTUM, flags::VIEW), Some(Vec::new()));
        // Not a plane that is asked for.
        assert_eq!(cutter.clip(&corners(0), &FRUSTUM, flags::LEFT), Some(corners(0)));
        assert!(cutter.into_new().is_empty());
    }

    #[test]
    fn clipping_by_position() {
        let vertices = vertices();
        let mut cutter = Cutter::new(Table { points: &POINTS, vertices: &vertices });
        let without_flags: Vec<_> = (0..4).map(|index| Corner { index, flags: 0 }).collect();
        let clipped = cutter.check_clip(&without_flags, &FRUSTUM, flags::VIEW);
        assert_eq!(indices(&clipped), [4, 0, 1, 5]);
        assert_eq!(cutter.check_clip(&without_flags[..2], &FRUSTUM, flags::VIEW), []);
        assert_eq!(cutter.check_clip(&without_flags[..2], &FRUSTUM, 0).len(), 2);
    }

    #[test]
    fn splitting() {
        let vertices = vertices();
        let mut cutter = Cutter::new(Table { points: &POINTS, vertices: &vertices });
        let plane = Plane { normal: Vector3::ASIDE, d: -9.0 };
        let [inside, outside] = cutter.split(&corners(0), &plane);
        assert_eq!((indices(&inside), indices(&outside)), (vec![4, 5, 2, 3], vec![4, 0, 1, 5]));
        let [inside, outside] = cutter.split(&corners(0), &Plane { d: 0.0, ..plane });
        assert_eq!((inside.len(), outside.len()), (4, 0));
        assert_eq!(cutter.split(&corners(0)[..2], &plane), [vec![], vec![]]);
        // Many corners that alternate do not fit.
        let zigzag: Vec<_> = (0..300).map(|i| corners(0)[i % 2 * 2]).collect();
        assert_eq!(cutter.split(&zigzag, &plane).map(|part| part.len()), [192, 192]);
    }

    #[test]
    fn corners_that_do_not_exist() {
        let mut cutter = Cutter::new(Table { points: &POINTS, vertices: &[] });
        let broken = [-1, 0, 99, 2].map(|index| Corner { index, flags: 0 });
        cutter.check_clip(&broken, &FRUSTUM, flags::VIEW);
        let mut points = POINTS;
        let identity = Matrix4::IDENTITY;
        fit_to_landscape(&broken, &mut points, &identity, &identity, 0.0, |_, _| 7.0);
        assert_eq!(points, POINTS);
    }

    #[test]
    fn landscape() {
        let mut points = POINTS;
        let kinds = [flags::LAND_ON, flags::LAND_UNDER, flags::LAND_ABOVE, 0];
        let corners: Vec<_> =
            (0..).zip(kinds).map(|(index, flags)| Corner { index, flags }).collect();
        let up = Matrix4::translation(Vector3::UP);
        let down = Matrix4::translation(-Vector3::UP);
        fit_to_landscape(&corners, &mut points, &up, &down, 0.5, |x, z| x - z);
        assert_eq!(points.map(|point| point.y), [-2.5, -3.0, 5.0, 1.0]);
    }
}
