//! `ClipShape.cpp`: cuts the faces of a shape where the view ends, and where the landscape that
//! they lie on has an edge.

use std::ops::Range;

use poseidon_core::math::{Matrix3, Matrix4, Plane, Vector3};

use super::faces::{Face, Faces, NewFaces};
use super::ground::{one_part, Cuttable, Grid, Space};
use super::special;
use crate::mesh::{
    at, common_side, flags, is_back_face, Corner, Cutter, Frustum, NewVertex, Table,
};

/// The landscape as the camera sees it.
#[derive(Clone, Copy, Debug)]
pub struct Ground {
    pub grid: Grid,
    pub to_world: Matrix4,
    pub to_view: Matrix4,
    /// Turns normals of the world into those of the view.
    pub normals: Matrix3,
    /// How high above the ground things are drawn.
    pub y: f32,
}

/// Collects cut faces of a table. Its points may change if they are moved to the ground, and so do
/// the flags of vertices that turn out to be in view.
pub struct Clipper<'a> {
    cutter: Cutter<'a, &'a mut [Vector3]>,
    flags: &'a mut [u32],
    frustum: Frustum,
    clipped: NewFaces,
}

impl<'a> Clipper<'a> {
    /// The faces to come should not need more than `words`, but may.
    pub fn new(
        table: Table<'a, &'a mut [Vector3]>,
        flags: &'a mut [u32],
        frustum: Frustum,
        clipped: NewFaces,
    ) -> Self {
        Self { cutter: Cutter::new(table), flags, frustum, clipped }
    }

    /// The faces so far.
    pub fn faces(&self) -> &NewFaces {
        &self.clipped
    }

    /// The faces and the new vertices, to be appended to the table in this order.
    pub fn finish(self) -> (NewFaces, Vec<NewVertex>) {
        (self.clipped, self.cutter.into_new())
    }

    fn corners(&self, face: &Face) -> Vec<Corner> {
        let corner = |&index: &i16| {
            let index = i32::from(index);
            Corner { index, flags: at(self.flags, index) }
        };
        face.corners.iter().map(corner).collect()
    }

    /// `BackfaceCull`.
    fn is_back(&self, face: &Face) -> bool {
        let &[a, b, c, ..] = face.corners else {
            return false;
        };
        let point = |index: i16| self.cutter.point(Corner { index: index.into(), flags: 0 });
        is_back_face([a, b, c].map(point))
    }

    /// `Poly::Clip`. `None` if the face stays as it is.
    fn cut(&mut self, face: &Face, planes: u32) -> Option<Vec<Corner>> {
        let flags = face.corners.iter().map(|&corner| at(self.flags, i32::from(corner)));
        let (any, all) = flags.fold((0, planes), |(any, all), flags| (any | flags, all & flags));
        let polygon = if any & planes == 0 {
            // This is so for most faces, even if others reach out of view.
            if any & flags::VIEW != 0 {
                let corners = face.corners.iter().map(|&corner| corner.into());
                self.cutter.mark_inside(corners, self.flags);
            }
            return (face.corners.len() < 3).then(Vec::new);
        } else if all != 0 {
            // `Cutter::clip` would find out, too, but needs a copy of the corners.
            Vec::new()
        } else {
            let corners = self.corners(face);
            self.cutter.clip_own(corners, &self.frustum, planes)
        };
        self.cutter.mark_inside(polygon.iter().map(|corner| corner.index), self.flags);
        Some(polygon)
    }

    fn push(&mut self, face: &Face, polygon: &[Corner]) {
        if polygon.len() >= 3 {
            // Numbers of vertices are short in C++, too.
            let corners = polygon.iter().map(|corner| corner.index as i16);
            self.clipped.push(face.texture, face.special, corners);
        }
    }

    /// `Clip` for the faces of one section: cuts them at `planes`, by the flags of the vertices.
    /// Without planes, nothing has to be cut.
    pub fn clip(&mut self, faces: Faces, section: Range<usize>, planes: u32, cull: bool) {
        // Most faces stay as they are, so neighbours are copied together.
        let (mut same, mut count) = (section.start..section.start, 0);
        for face in faces.range(section) {
            let polygon = if cull && self.is_back(&face) {
                Some(Vec::new())
            } else if planes == 0 {
                None
            } else {
                self.cut(&face, planes)
            };
            let Some(polygon) = polygon else {
                same.end = face.at.end;
                count += 1;
                continue;
            };
            if count > 0 {
                self.clipped.append(faces.words(same), count);
            }
            (same, count) = (face.at.end..face.at.end, 0);
            self.push(&face, &polygon);
        }
        self.clipped.append(faces.words(same), count);
    }

    /// `SurfaceSplit` for the faces of one section. Those on the surface are cut into pieces that
    /// lie on one triangle of the landscape each, and moved there. All are cut at the six planes
    /// of the view, by the positions of the vertices.
    pub fn clip_to_ground(
        &mut self,
        faces: Faces,
        section: Range<usize>,
        ground: &Ground,
        surface: impl FnMut(f32, f32) -> f32,
    ) {
        let space = Space::new(ground.normals, |point| ground.to_view.transform(point));
        let mut pieces = Pieces { clipper: self, ground, surface, face: None };
        for face in faces.range(section) {
            let corners = pieces.clipper.corners(&face);
            if face.special & special::ON_SURFACE == 0 {
                pieces.clipper.check_clip(&face, corners);
                continue;
            }
            let point = |&corner: &Corner| pieces.clipper.cutter.point(corner);
            let points = corners.iter().map(|corner| ground.to_world.transform(point(corner)));
            if let Some(squares) = ground.grid.squares(points) {
                pieces.face = Some(face);
                space.split_at_triangles(&mut pieces, corners, squares, ground.grid);
            }
        }
    }

    /// `CheckClip`, by the positions of the vertices.
    fn check_clip(&mut self, face: &Face, polygon: Vec<Corner>) {
        let polygon = self.cutter.check_clip_own(polygon, &self.frustum, flags::VIEW);
        self.cutter.mark_inside(polygon.iter().map(|corner| corner.index), self.flags);
        self.push(face, &polygon);
    }
}

/// A face on the surface while it is cut.
struct Pieces<'c, 'a, 'f, Surface> {
    clipper: &'c mut Clipper<'a>,
    ground: &'c Ground,
    surface: Surface,
    face: Option<Face<'f>>,
}

impl<Surface: FnMut(f32, f32) -> f32> Cuttable for Pieces<'_, '_, '_, Surface> {
    type Polygon = Vec<Corner>;

    fn is_empty(polygon: &Vec<Corner>) -> bool {
        polygon.is_empty()
    }

    fn split(&mut self, polygon: Vec<Corner>, plane: &Plane) -> [Vec<Corner>; 2] {
        let cutter = &mut self.clipper.cutter;
        match common_side(&polygon, |corner| plane.distance(cutter.point(corner)) < 0.0) {
            Some(outside) => one_part(polygon, outside),
            None => cutter.split(&polygon, plane),
        }
    }

    fn finish(&mut self, piece: Vec<Corner>) {
        let Ground { to_world, to_view, y, .. } = self.ground;
        // Other pieces with the same corners get them where they are now.
        let cutter = &mut self.clipper.cutter;
        cutter.fit_to_landscape(&piece, to_world, to_view, *y, &mut self.surface);
        if let Some(face) = &self.face {
            self.clipper.check_clip(face, piece);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::faces::tests::stream;
    use super::super::special::ON_SURFACE;
    use super::*;
    use crate::mesh::ScreenVertex;

    const FRUSTUM: Frustum = Frustum {
        near: 1.0,
        far: 100.0,
        user: Plane { normal: Vector3::ZERO, d: 0.0 },
        has_user: false,
    };

    struct Screen {
        points: Vec<Vector3>,
        flags: Vec<u32>,
    }

    impl Screen {
        fn new(points: &[(f32, f32, f32)]) -> Self {
            let points: Vec<_> = points.iter().map(|&(x, y, z)| Vector3::new(x, y, z)).collect();
            let flags = points.iter().map(|&point| FRUSTUM.outside(point)).collect();
            Self { points, flags }
        }

        fn cut(&mut self, work: impl FnOnce(&mut Clipper)) -> (NewFaces, Vec<NewVertex>) {
            let vertices = vec![ScreenVertex::default(); self.points.len()];
            let table = Table { points: &mut self.points[..], vertices: &vertices };
            let clipped = stream([]);
            let mut clipper = Clipper::new(table, &mut self.flags, FRUSTUM, clipped);
            work(&mut clipper);
            clipper.finish()
        }
    }

    #[test]
    fn clips() {
        let points = [(0.0, 0.0, 10.0), (0.0, 5.0, 10.0), (5.0, 0.0, 10.0), (30.0, 0.0, 10.0)];
        let mut screen = Screen::new(&points);
        let inside: &[i16] = &[0, 1, 2];
        let faces =
            stream([(1, 0, inside), (2, 0, &[0, 2, 1]), (3, 0, &[0, 1, 3]), (4, 0, &[3, 3, 3])]);
        let all = 0..faces.words().len();
        let (kept, new) =
            screen.cut(|clipper| clipper.clip(faces.as_faces(), all.clone(), flags::VIEW, false));
        assert_eq!(new.len(), 2);
        assert_eq!(kept.count(), 3);
        let at: Vec<_> = faces.as_faces().iter().map(|face| face.at).collect();
        let same = at[0].start..at[1].end;
        assert_eq!(kept.words()[same.clone()], faces.words()[same]);
        let cut = kept.as_faces().iter().last().map(|face| (face.texture, face.corners.to_vec()));
        assert_eq!(cut, Some((3, vec![4, 0, 1, 5])));

        let culled = |screen: &mut Screen, face: usize| {
            screen
                .cut(|clipper| clipper.clip(faces.as_faces(), at[face].clone(), 0, true))
                .0
                .count()
        };
        assert_eq!(culled(&mut screen, 0) + culled(&mut screen, 1), 1);
    }

    #[test]
    fn clips_to_ground() {
        let mut screen = Screen::new(&[(1.0, 0.0, 5.0), (1.0, 0.0, 6.0), (2.0, 0.0, 5.0)]);
        screen.flags.fill(flags::LAND_ON);
        let corners: &[i16] = &[0, 1, 2];
        let faces = stream([(1, ON_SURFACE, corners), (2, 0, corners)]);
        let ground = Ground {
            grid: Grid { size: 10.0, inv_size: 0.1 },
            to_world: Matrix4::IDENTITY,
            to_view: Matrix4::IDENTITY,
            normals: Matrix3::IDENTITY,
            y: 0.5,
        };
        let all = 0..faces.words().len();
        let (kept, new) = screen
            .cut(|clipper| clipper.clip_to_ground(faces.as_faces(), all, &ground, |_, _| 1.0));
        assert_eq!((kept, new.len()), (faces, 0));
        assert!(screen.points.iter().all(|point| point.y == 1.5));
    }
}
