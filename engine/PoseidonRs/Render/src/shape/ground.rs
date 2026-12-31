//! `SurfaceSplit`: cuts faces where the triangles of the landscape meet, so that they can lie on
//! it. Every square of the landscape consists of two triangles.

use std::f32::consts::FRAC_1_SQRT_2;

use poseidon_core::math::{larger, round_down, smaller, Matrix3, Matrix4, Plane, Vector3};

use super::faces::{Faces, NewFaces, Texture};
use super::merge::PRECISION;
use crate::mesh::{
    at, common_side, cut, flags, place_corners, split_placed, Cut, Placed, Uv, Vertex, Vertices,
};

/// The squares of the landscape.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grid {
    pub size: f32,
    pub inv_size: f32,
}

/// The first and the last square in each direction that a polygon may touch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Squares {
    x: (i32, i32),
    z: (i32, i32),
}

impl Grid {
    /// The squares of a polygon with these corners. `None` without corners.
    pub(super) fn squares(&self, mut corners: impl Iterator<Item = Vector3>) -> Option<Squares> {
        let first = corners.next()?;
        let [min, max] = corners.fold([first; 2], |[min, max], point| {
            [
                Vector3::new(smaller(min.x, point.x), 0.0, smaller(min.z, point.z)),
                Vector3::new(larger(max.x, point.x), 0.0, larger(max.z, point.z)),
            ]
        });
        let square = |coordinate: f32| round_down(coordinate * self.inv_size);
        Some(Squares { x: (square(min.x), square(max.x)), z: (square(min.z), square(max.z)) })
    }
}

/// Something with polygons that can be cut.
pub(super) trait Cuttable {
    type Polygon;

    fn is_empty(polygon: &Self::Polygon) -> bool;

    /// The part in front of a plane and that behind it.
    fn split(&mut self, polygon: Self::Polygon, plane: &Plane) -> [Self::Polygon; 2];

    /// Takes a piece that lies on one triangle.
    fn finish(&mut self, piece: Self::Polygon);
}

/// The parts of a polygon that a plane does not cut.
pub(super) fn one_part<T>(polygon: Vec<T>, outside: bool) -> [Vec<T>; 2] {
    if outside {
        [Vec::new(), polygon]
    } else {
        [polygon, Vec::new()]
    }
}

/// The world in the space of the polygons.
pub(super) struct Space<Place> {
    /// The axes, as normals.
    normals: Matrix3,
    /// Where a point of the world is.
    place: Place,
}

impl<Place: Fn(Vector3) -> Vector3> Space<Place> {
    pub fn new(normals: Matrix3, place: Place) -> Self {
        Self { normals, place }
    }

    /// Cuts a polygon that touches only `squares`.
    pub fn split_at_triangles<C: Cuttable>(
        &self,
        cut: &mut C,
        polygon: C::Polygon,
        squares: Squares,
        grid: Grid,
    ) {
        let edge = |square: i32| square.wrapping_add(1) as f32 * grid.size;
        let plane =
            |normal: Vector3, x, z| Plane::through(-normal, (self.place)(Vector3::new(x, 0.0, z)));
        let Matrix3 { aside, direction, .. } = self.normals;
        let across = self.normals * Vector3::new(FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2);

        cut_in_strips(
            cut,
            polygon,
            squares.z,
            |row| plane(direction, 0.0, edge(row)),
            |cut, strip, row| {
                let z = row as f32 * grid.size;
                let border = |column| plane(aside, edge(column), z);
                cut_in_strips(cut, strip, squares.x, border, |cut, square, column| {
                    for piece in cut.split(square, &plane(across, edge(column), z)) {
                        if !C::is_empty(&piece) {
                            cut.finish(piece);
                        }
                    }
                });
            },
        );
    }
}

/// Cuts a polygon at the end of each strip but the last, which gets the rest. Strips without a part
/// of the polygon are left out.
fn cut_in_strips<C: Cuttable>(
    cut: &mut C,
    polygon: C::Polygon,
    (first, last): (i32, i32),
    end: impl Fn(i32) -> Plane,
    mut take: impl FnMut(&mut C, C::Polygon, i32),
) {
    let mut rest = polygon;
    for strip in first..last {
        let [inside, behind] = cut.split(rest, &end(strip));
        if !C::is_empty(&inside) {
            take(cut, inside, strip);
        }
        rest = behind;
        if C::is_empty(&rest) {
            return;
        }
    }
    if first <= last {
        take(cut, rest, last);
    }
}

/// The vertices of a `Shape`.
pub struct VerticesMut<'a> {
    pub positions: &'a mut [Vector3],
    pub normals: &'a [Vector3],
    pub flags: &'a mut [u32],
    pub uvs: &'a [Uv],
}

/// Where a shape is on the landscape.
#[derive(Clone, Copy, Debug)]
pub struct Ground {
    pub grid: Grid,
    pub to_world: Matrix4,
    /// How high above the ground the shape is.
    pub y: f32,
    /// 1 if vertices are higher by their own height, or 0.
    pub keep_height: f32,
}

/// `SurfaceSplit` in `ShapeLand.cpp`: cuts all faces and moves all vertices to the ground, whose
/// height `surface` has at x and z. Returns the faces that replace the old ones and the vertices to
/// be appended.
pub fn lay_on_ground(
    faces: Faces,
    vertices: VerticesMut,
    ground: &Ground,
    mut surface: impl FnMut(f32, f32) -> f32,
) -> (NewFaces, Vec<Vertex>) {
    // Most faces get a few new vertices.
    let count = vertices.positions.len() + 16 + faces.len() / 2;
    let mut pieces = Pieces {
        vertices: Growing {
            positions: with_room(vertices.positions, count),
            normals: with_room(vertices.normals, count),
            flags: with_room(vertices.flags, count),
            uvs: with_room(vertices.uvs, count),
        },
        to_world: ground.to_world,
        look: (0, 0),
        faces: NewFaces::with_capacity(faces.len() * 3 + 256, faces.layout()),
        placed: Vec::new(),
    };
    let space = Space::new(Matrix3::IDENTITY, |point| point);
    for face in faces.iter() {
        pieces.look = (face.texture, face.special);
        let position = |&corner: &i16| at(vertices.positions, i32::from(corner));
        let corners = face.corners.iter().map(|corner| ground.to_world.transform(position(corner)));
        if let Some(squares) = ground.grid.squares(corners) {
            space.split_at_triangles(&mut pieces, face.corners.to_vec(), squares, ground.grid);
        }
    }

    let Pieces { vertices: Growing { mut positions, normals, flags, uvs }, faces, .. } = pieces;
    let from_world = ground.to_world.inverse_general();
    for position in &mut positions {
        let mut world = ground.to_world.transform(*position);
        let height = ground.y + position.y * ground.keep_height;
        world.y = surface(world.x, world.z) + height;
        *position = from_world.transform(world);
    }
    let old = vertices.positions.len();
    vertices.positions.copy_from_slice(&positions[..old]);
    vertices.flags.iter_mut().for_each(|flags| *flags &= !flags::LAND_MASK);
    let new = positions.iter().zip(&normals).zip(flags.iter().zip(&uvs)).skip(old);
    let new = new.map(|((&position, &normal), (&flags, &uv))| Vertex {
        position,
        normal,
        flags: flags & !flags::LAND_MASK,
        uv,
    });
    (faces, new.collect())
}

fn with_room<T: Copy>(values: &[T], count: usize) -> Vec<T> {
    let mut all = Vec::with_capacity(count);
    all.extend_from_slice(values);
    all
}

struct Growing {
    positions: Vec<Vector3>,
    normals: Vec<Vector3>,
    flags: Vec<u32>,
    uvs: Vec<Uv>,
}

impl Growing {
    fn view(&self) -> Vertices<'_> {
        let Self { positions, normals, flags, uvs } = self;
        Vertices { positions, normals, flags, uvs }
    }

    /// `AddVertex`: the number of a vertex that is almost the same, or of a new one.
    fn add(&mut self, vertex: &Vertex) -> usize {
        self.view().find(vertex, None, 0, PRECISION.0, PRECISION.1).unwrap_or_else(|| {
            self.positions.push(vertex.position);
            self.normals.push(vertex.normal);
            self.flags.push(vertex.flags);
            self.uvs.push(vertex.uv);
            self.positions.len() - 1
        })
    }
}

/// The faces of a shape while they are cut.
struct Pieces {
    vertices: Growing,
    to_world: Matrix4,
    /// Texture and flags of the face.
    look: (Texture, u32),
    faces: NewFaces,
    /// The corners of the polygon that is cut; kept to use the memory again.
    placed: Vec<Placed<Vector3>>,
}

impl Cuttable for Pieces {
    type Polygon = Vec<i16>;

    fn is_empty(polygon: &Vec<i16>) -> bool {
        polygon.is_empty()
    }

    fn split(&mut self, polygon: Vec<i16>, plane: &Plane) -> [Vec<i16>; 2] {
        self.placed.clear();
        let positions = &self.vertices.positions;
        self.placed.extend(place_corners(&polygon, positions, &self.to_world, plane));
        if let Some(outside) = common_side(&self.placed, |corner| corner.outside) {
            // Numbers that got too large are negative; `placed` is without them.
            if polygon.iter().all(|&corner| corner >= 0) {
                return one_part(polygon, outside);
            }
        }
        split_placed(&self.placed, plane, |from, to, t| {
            let Cut { position, normal, flags, uv, .. } = cut(self.vertices.view(), from, to, t);
            self.vertices.add(&Vertex { position, normal, flags, uv }) as i16
        })
    }

    fn finish(&mut self, piece: Vec<i16>) {
        self.faces.push(self.look.0, self.look.1, piece.into_iter());
    }
}

#[cfg(test)]
mod tests {
    use super::super::faces::tests::stream;
    use super::*;

    const GRID: Grid = Grid { size: 10.0, inv_size: 0.1 };

    fn lay(points: &[(f32, f32)], corners: &[i16]) -> (NewFaces, Vec<Vector3>) {
        let mut positions: Vec<_> = points.iter().map(|&(x, z)| Vector3::new(x, 7.0, z)).collect();
        let count = positions.len();
        let vertices = VerticesMut {
            positions: &mut positions,
            normals: &vec![Vector3::ZERO; count],
            flags: &mut vec![flags::LAND_ON; count],
            uvs: &vec![Uv::default(); count],
        };
        let ground = Ground { grid: GRID, to_world: Matrix4::IDENTITY, y: 0.5, keep_height: 0.0 };
        let faces = stream([(1, 2, corners)]);
        let (faces, new) = lay_on_ground(faces.as_faces(), vertices, &ground, |x, z| x + 100.0 * z);
        assert!(new.iter().all(|vertex| vertex.flags & flags::LAND_MASK == 0));
        positions.extend(new.iter().map(|vertex| vertex.position));
        (faces, positions)
    }

    #[test]
    fn cuts_at_every_edge() {
        // Two squares, of which each has two triangles.
        let (faces, positions) =
            lay(&[(1.0, 1.0), (1.0, 9.0), (19.0, 9.0), (19.0, 1.0)], &[0, 1, 2, 3]);
        assert_eq!(faces.count(), 4);
        let faces = faces.as_faces();
        for face in faces.iter() {
            assert_eq!((face.texture, face.special), (1, 2));
            let points = face.corners.iter().map(|&corner| positions[corner as usize]);
            let [min, max] = points.fold([f32::MAX, f32::MIN], |[min, max], point| {
                [min.min(point.x), max.max(point.x)]
            });
            assert!(max <= 10.0 || min >= 10.0);
        }
        for point in positions {
            assert_eq!(point.y, point.x + 100.0 * point.z + 0.5);
        }
    }

    #[test]
    fn inside_of_a_triangle() {
        let corners: &[i16] = &[0, 1, 2];
        let (faces, positions) = lay(&[(1.0, 1.0), (1.0, 2.0), (2.0, 1.0)], corners);
        assert_eq!(faces, stream([(1, 2, corners)]));
        assert_eq!(positions.len(), 3);
    }

    #[test]
    fn squares() {
        let point = |x, z| Vector3::new(x, 0.0, z);
        let squares = |points: &[Vector3]| GRID.squares(points.iter().copied());
        assert_eq!(squares(&[]), None);
        let expected = Squares { x: (-2, 1), z: (0, 3) };
        assert_eq!(squares(&[point(15.0, 5.0), point(-15.0, 35.0)]), Some(expected));
    }
}
