//! `Shadow.cpp`: shadows made of the faces of a shape, which are laid onto the landscape.

use poseidon_core::math::{Matrix4, Vector3};

use super::faces::{Faces, FacesMut, NewFaces};
use super::special::*;
use crate::mesh::at;

const WITHOUT_SHADOW: u32 = NO_SHADOW | HIDDEN;

/// `MakeShadow`: turns copies of the faces of a shape into those of its shadow. Only faces that one
/// can see through keep their texture.
pub fn darken_faces(faces: &mut FacesMut) {
    const SHADOW: u32 = ON_SURFACE | IS_SHADOW | NO_Z_WRITE | IS_ALPHA_FOG;
    const KEPT: u32 = NO_CLAMP | CLAMP_U | CLAMP_V | IS_ANIMATED | SEE_THROUGH;
    faces.for_each(|mut face| {
        let special = face.special();
        if special & WITHOUT_SHADOW != 0 {
            return;
        }
        if special & SEE_THROUGH == 0 {
            face.set_texture(0);
            face.set_special(SHADOW | CLAMP_U | CLAMP_V);
        } else {
            face.set_special(SHADOW | special & KEPT);
        }
    });
}

/// `RecalcShadow`: disables the faces of a shadow whose originals throw none or have their back to
/// the light, which shines along `light` in the space of the shape. The others are also appended to
/// `lit`, if it is there.
pub fn choose_faces(
    originals: Faces,
    points: &[Vector3],
    shadow: &mut FacesMut,
    light: Vector3,
    mut lit: Option<&mut NewFaces>,
) {
    let mut originals = originals.iter();
    shadow.for_each(|mut face| {
        // The faces of both have the same size.
        let Some(original) = originals.next() else {
            return;
        };
        let &[a, b, c, ..] = face.corners() else {
            return;
        };
        let [a, b, c] = [a, b, c].map(|corner| at(points, i32::from(corner)));
        if original.special & WITHOUT_SHADOW != 0 || light.dot((b - a).cross(c - a)) > 0.0 {
            face.set_special(face.special() | SHADOW_DISABLED);
            return;
        }
        let special = face.special() & !SHADOW_DISABLED;
        let texture = if special & SEE_THROUGH != 0 { original.texture } else { 0 };
        face.set_special(special);
        face.set_texture(texture);
        if let Some(lit) = &mut lit {
            lit.push(texture, special, face.corners().iter().copied());
        }
    });
}

/// `RecalcShadow`: puts the shadow of every point `height` above the ground. `cast` finds it in the
/// world.
pub fn cast_points(
    points: &[Vector3],
    shadow: &mut [Vector3],
    to_world: &Matrix4,
    from_world: &Matrix4,
    height: f32,
    mut cast: impl FnMut(Vector3) -> Vector3,
) {
    for (&point, shadow) in points.iter().zip(shadow) {
        let mut place = cast(to_world.transform(point));
        place.y += height;
        *shadow = from_world.transform(place);
    }
}

/// `DrawShadow`: the bias of the first face, and how much less that of every other is. So the faces
/// of a shadow do not cover each other.
pub fn bias(faces: Faces) -> (f32, f32) {
    const MOST: f32 = 256.0;
    const LARGEST_STEP: f32 = 4.0;
    let is_drawn = |special: u32| special & (WITHOUT_SHADOW | SHADOW_DISABLED) == 0;
    let drawn = faces.iter().filter(|face| face.corners.len() >= 3 && is_drawn(face.special));
    let drawn = drawn.count() as f32;
    let step = MOST / drawn;
    if step > LARGEST_STEP {
        (LARGEST_STEP * drawn, LARGEST_STEP)
    } else {
        (MOST, step)
    }
}

#[cfg(test)]
mod tests {
    use super::super::faces::tests::stream;
    use super::*;

    #[test]
    fn darkens() {
        let alpha = 0x100;
        let mut faces = stream([
            (1, 0x800, &[0, 1, 2]),
            (2, alpha | NO_CLAMP | 0x800, &[0, 1, 2]),
            (3, NO_SHADOW, &[0, 1, 2]),
        ]);
        darken_faces(&mut faces.as_faces_mut());
        let shadow = 0x8_0052;
        let expected = stream([
            (0, shadow | 0xc000, &[0, 1, 2]),
            (2, shadow | alpha | NO_CLAMP, &[0, 1, 2]),
            (3, NO_SHADOW, &[0, 1, 2]),
        ]);
        assert_eq!(faces, expected);
    }

    #[test]
    fn chooses() {
        let points = [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0)].map(|(x, z)| Vector3::new(x, 0.0, z));
        let up: &[i16] = &[0, 1, 2];
        let originals =
            stream([(1, 0, up), (2, 0x200, up), (3, 0, &[0, 2, 1]), (4, HIDDEN, up), (5, 0, &[0])]);
        let mut shadow = originals.clone();
        shadow.as_faces_mut().for_each(|mut face| {
            face.set_texture(9);
            face.set_special(face.special() | SHADOW_DISABLED);
        });
        let mut lit = NewFaces::with_capacity(0, originals.as_faces().layout());
        let light = Vector3::new(0.0, -1.0, 0.0);
        let mut faces = shadow.as_faces_mut();
        choose_faces(originals.as_faces(), &points, &mut faces, light, Some(&mut lit));
        assert_eq!(lit, stream([(0, 0, up), (2, 0x200, up)]));
        let disabled = |special| special & SHADOW_DISABLED != 0;
        let found: Vec<_> = shadow.as_faces().iter().map(|face| disabled(face.special)).collect();
        assert_eq!(found, [false, false, true, true, true]);
    }

    #[test]
    fn casts() {
        let to_world = Matrix4 { position: Vector3::new(10.0, 5.0, 0.0), ..Matrix4::IDENTITY };
        let mut shadow = [Vector3::ZERO; 1];
        let cast = |point: Vector3| Vector3::new(point.x + point.y, 0.0, point.z);
        let from_world = to_world.inverse_scaled();
        cast_points(&[Vector3::ZERO], &mut shadow, &to_world, &from_world, 0.5, cast);
        assert_eq!(shadow, [Vector3::new(5.0, -4.5, 0.0)]);
    }

    #[test]
    fn biases() {
        let count = |count: usize| {
            let mut faces = stream([(0, SHADOW_DISABLED, &[0, 1, 2]), (0, 0, &[0, 1])]);
            (0..count).for_each(|_| faces.push(0, 0, [0, 1, 2].into_iter()));
            bias(faces.as_faces())
        };
        assert_eq!(
            [0, 1, 64, 128].map(count),
            [(0.0, 4.0), (4.0, 4.0), (256.0, 4.0), (256.0, 2.0)]
        );
    }
}
