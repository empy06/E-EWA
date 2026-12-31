//! What the faces of a shape look like: colours, clamping of textures, flags and planes.

use poseidon_core::math::{at_least, at_most, Plane, Vector3};

use super::faces::{Face, Faces, FacesMut, Texture};
use super::special as flags;
use crate::color::{Color, PackedColor};
use crate::mesh::{at, double_uv_area, Polygon, Uv};

/// The face does not leave it to [`clamp_textures`] how its texture goes on past the edges.
const CLAMPING: u32 = flags::NO_CLAMP | flags::CLAMP_U | flags::CLAMP_V;

/// `CalculateColor`: the average of the colours of all faces by their area, and by their area as
/// seen from above.
pub fn average_colors(
    faces: Faces,
    points: &[Vector3],
    mut color_of: impl FnMut(Texture) -> Color,
) -> [PackedColor; 2] {
    #[derive(Default)]
    struct Sum {
        area: f32,
        alpha: f32,
        color: Color,
    }

    impl Sum {
        fn add(&mut self, color: Color, area: f32) {
            self.area += area;
            self.alpha += color.a * area;
            self.color += color * (color.a * area);
        }

        fn average(self) -> PackedColor {
            let mut color = self.color;
            if self.alpha > 0.0 {
                color = color * (1.0 / self.alpha);
            }
            if self.area > 0.0 {
                color.a = self.alpha / self.area;
            }
            PackedColor::from(color)
        }
    }

    let black = || Sum { color: Color::BLACK, ..Sum::default() };
    let (mut all, mut top) = (black(), black());
    for face in faces.iter() {
        let polygon = Polygon { corners: face.corners, points };
        let color = if face.texture == 0 { Color::WHITE } else { color_of(face.texture) };
        all.add(color, polygon.area());
        top.add(color, polygon.area_from_top());
    }
    [all.average(), top.average()]
}

/// Texture coordinates over the whole picture, where `logical` undoes what putting it into a
/// larger one did to them.
fn uvs<'a>(
    face: &'a Face,
    uvs: &'a [Uv],
    mut logical: impl FnMut(Texture, Uv) -> Uv + 'a,
) -> impl Iterator<Item = Uv> + 'a {
    face.corners.iter().map(move |&corner| logical(face.texture, at(uvs, i32::from(corner))))
}

/// `AutoClamp`: textures that no face repeats are clamped, on every face that does not say. True if
/// a face has a texture that is not in `textures`; such faces are left as they are.
pub fn clamp_textures(
    faces: &mut FacesMut,
    textures: &[Texture],
    coordinates: &[Uv],
    mut logical: impl FnMut(Texture, Uv) -> Uv,
) -> bool {
    /// What is less than this over the edge does not count.
    const MARGIN: f32 = 1.0 / 128.0;

    let find = |texture| textures.iter().position(|&other| other == texture);
    let mut unknown = false;
    let mut repeated = vec![[false; 2]; textures.len()];
    for face in faces.as_faces().iter() {
        if face.special & CLAMPING != 0 || face.texture == 0 {
            continue;
        }
        let Some(texture) = find(face.texture) else {
            unknown = true;
            continue;
        };
        let start = [Uv { u: 1e10, v: 1e10 }, Uv { u: -1e10, v: -1e10 }];
        let [min, max] = uvs(&face, coordinates, &mut logical).fold(start, |[min, max], uv| {
            [
                Uv { u: at_most(min.u, uv.u), v: at_most(min.v, uv.v) },
                Uv { u: at_least(max.u, uv.u), v: at_least(max.v, uv.v) },
            ]
        });
        let [u, v] = &mut repeated[texture];
        *u |= min.u < -MARGIN || max.u > 1.0 + MARGIN;
        *v |= min.v < -MARGIN || max.v > 1.0 + MARGIN;
    }
    faces.for_each(|mut face| {
        if face.special() & CLAMPING != 0 {
            return;
        }
        let special = match (face.texture(), find(face.texture())) {
            (0, _) => flags::CLAMP_U | flags::CLAMP_V,
            (_, None) => return,
            (_, Some(texture)) => match repeated[texture] {
                [false, false] => flags::CLAMP_U | flags::CLAMP_V,
                [false, true] => flags::CLAMP_U,
                [true, false] => flags::CLAMP_V,
                [true, true] => flags::NO_CLAMP,
            },
        };
        face.set_special(face.special() | special);
    });
    unknown
}

/// `RecalculateAreas`: for every texture the largest area of a face per area on the texture. True
/// if there are faces with fewer than 3 corners, which do not count.
pub fn areas_per_texture(
    faces: Faces,
    points: &[Vector3],
    coordinates: &[Uv],
    textures: &[Texture],
    areas: &mut [f32],
    mut logical: impl FnMut(Texture, Uv) -> Uv,
) -> bool {
    const MAX: f32 = 1e14;

    areas.fill(0.0);
    let mut degenerate = false;
    let mut corners = Vec::new();
    for face in faces.iter() {
        if face.corners.len() < 3 {
            degenerate = true;
            continue;
        }
        // Without a texture there can still be an entry for it.
        let index = textures.iter().position(|&texture| texture == face.texture);
        let Some(max) = index.and_then(|index| areas.get_mut(index)) else {
            continue;
        };
        let area = Polygon { corners: face.corners, points }.double_area();
        corners.clear();
        if face.texture != 0 {
            corners.extend(uvs(&face, coordinates, &mut logical));
        }
        let on_texture = double_uv_area(&corners);
        *max = at_least(*max, if area < MAX * on_texture { area / on_texture } else { MAX });
    }
    degenerate
}

/// `SetSpecial`, `OrSpecial` and `AndSpecial`: keeps the flags in `keep` and adds others.
pub fn change_flags(faces: &mut FacesMut, keep: u32, add: u32) {
    faces.for_each(|mut face| face.set_special(face.special() & keep | add));
}

/// `RecalculateNormals`: the planes of all faces. Unless `full`, they have only been moved.
pub fn update_planes(faces: Faces, points: &[Vector3], planes: &mut [Plane], full: bool) {
    for (face, plane) in faces.iter().zip(planes) {
        let polygon = Polygon { corners: face.corners, points };
        if full {
            *plane = polygon.plane();
        } else {
            plane.d = polygon.plane_distance(plane.normal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::faces::tests::stream;
    use super::*;

    const POINTS: [Vector3; 4] = [
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(0.0, 0.0, 2.0),
        Vector3::new(2.0, 0.0, 2.0),
        Vector3::new(0.0, 2.0, 0.0),
    ];

    #[test]
    fn colors() {
        // The first face is seen from above, the second one is upright.
        let faces = stream([(0, 0, &[0, 1, 2]), (5, 0, &[0, 1, 3])]);
        let half = Color { a: 0.5, ..Color::BLACK };
        let colors = average_colors(faces.as_faces(), &POINTS, |texture| {
            assert_eq!(texture, 5);
            half
        });
        let average = Color { r: 2.0 / 3.0, g: 2.0 / 3.0, b: 2.0 / 3.0, a: 0.75 };
        assert_eq!(colors, [PackedColor::from(average), PackedColor::from(Color::WHITE)]);
        let none = average_colors(stream([]).as_faces(), &[], |_| half);
        assert_eq!(none, [PackedColor::from(Color::BLACK); 2]);
    }

    #[test]
    fn clamping() {
        let coordinates = [[0.0, 0.0], [1.0, 1.005], [2.0, 0.5]].map(|[u, v]| Uv { u, v });
        let mut faces = stream([
            (1, 0, &[0, 1]),
            (2, 0x10, &[0, 1, 2]),
            (2, 0, &[0]),
            (0, 0, &[2]),
            (9, 0, &[0]),
            (1, flags::NO_CLAMP, &[2]),
        ]);
        let unknown = clamp_textures(&mut faces.as_faces_mut(), &[1, 2], &coordinates, |_, uv| uv);
        assert!(unknown);
        let special: Vec<_> = faces.as_faces().iter().map(|face| face.special).collect();
        let (u, v) = (flags::CLAMP_U, flags::CLAMP_V);
        assert_eq!(special, [u | v, v | 0x10, v, u | v, 0, flags::NO_CLAMP]);
    }

    #[test]
    fn areas() {
        let coordinates = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.0, 0.0]];
        let coordinates = coordinates.map(|[u, v]| Uv { u, v });
        let faces = stream([(1, 0, &[0, 1, 2]), (0, 0, &[0, 1, 2]), (1, 0, &[0, 1])]);
        let mut areas = [7.0; 3];
        let areas_of = |areas: &mut [f32]| {
            let faces = faces.as_faces();
            areas_per_texture(faces, &POINTS, &coordinates, &[3, 1, 0], areas, |_, uv| uv)
        };
        assert!(areas_of(&mut areas));
        assert_eq!(areas, [0.0, 4.0, 1e14]);
        assert!(areas_of(&mut []));
    }

    #[test]
    fn planes() {
        let faces = stream([(0, 0, &[0, 1, 2]), (0, 0, &[0, 1, 3])]);
        let mut planes = [Plane::default(); 3];
        update_planes(faces.as_faces(), &POINTS, &mut planes, true);
        assert_eq!(planes[0].normal, Vector3::new(0.0, -1.0, 0.0));
        let moved = POINTS.map(|point| point + Vector3::UP);
        update_planes(faces.as_faces(), &moved, &mut planes, false);
        assert_eq!((planes[0].d, planes[2]), (1.0, Plane::default()));
    }

    #[test]
    fn flags_of_faces() {
        let mut faces = stream([(0, 7, &[]), (0, 8, &[1])]);
        change_flags(&mut faces.as_faces_mut(), 3, 0x100);
        assert_eq!(faces, stream([(0, 0x103, &[]), (0, 0x100, &[1])]));
    }
}
