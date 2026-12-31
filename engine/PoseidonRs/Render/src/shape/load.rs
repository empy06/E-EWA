//! The part of `LoadTagged` in `ShapeSetup.cpp` that turns the flags of a face in a file into those
//! of the engine. C++ reads the file and loads the textures.

use poseidon_formats::p3d::flags::face;

use crate::mesh::flags;
use crate::pass::{Backend, Routing};

/// `MSShining` and the materials after it.
const SHINING: u32 = 200;
const IN_SHADOW: u32 = 201;
const FULL_LIGHTED: u32 = 203;

/// The flags of a face and the material of its vertices. `None` if there are flags that no program
/// sets; C++ then takes none.
pub fn face_flags(face_flags: u32) -> Option<(u32, u32)> {
    const KNOWN: u32 = face::LIGHT_MASK
        | face::SHADOW_MASK
        | face::DISABLE_TEX_MERGE
        | face::USER_MASK
        | face::ZBIAS_MASK;
    if face_flags & !KNOWN != 0 {
        return None;
    }
    let has = |flag: u32| face_flags & flag != 0;
    let user = (face_flags & face::USER_MASK) >> face::USER_SHIFT;
    let material = match () {
        () if user != 0 => user,
        () if has(face::NO_LIGHT) => SHINING,
        () if has(face::AMBIENT) => IN_SHADOW,
        () if has(face::FULL_LIGHT) => FULL_LIGHTED,
        () => 0,
    };
    let bias = (face_flags & face::ZBIAS_MASK) / face::ZBIAS_STEP;
    let mut special = Backend::Z_BIAS_STEP.bits() * bias;
    for (from, to) in [
        (face::IS_SHADOW, Backend::IS_SHADOW.bits()),
        (face::NO_SHADOW, Routing::NO_SHADOW.bits()),
        (face::DISABLE_TEX_MERGE, Routing::NO_TEX_MERGER.bits()),
    ] {
        if has(from) {
            special |= to;
        }
    }
    Some((special, material * flags::USER_STEP))
}

/// The flags of a vertex, from those of its point and the material of the face, if it has one.
pub fn vertex_flags(point: u32, material: u32) -> u32 {
    let mut vertex = point;
    if material != 0 {
        // Shining or dark points of a face with a material have others that many places further.
        let offset = match (point & flags::USER_MASK) / flags::USER_STEP {
            SHINING => 20,
            IN_SHADOW => 40,
            _ => 0,
        };
        let material = material.wrapping_add(offset * flags::USER_STEP);
        vertex = vertex & !flags::USER_MASK | material;
    }
    // What has no fog is seen from any distance.
    if matches!(vertex & flags::FOG_MASK, flags::FOG_SKY | flags::FOG_DISABLE) {
        vertex &= !flags::BACK;
    }
    vertex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces() {
        assert_eq!(face_flags(0), Some((0, 0)));
        assert_eq!(face_flags(0x1000), None);
        assert_eq!(face_flags(0x0100_0318), Some((0x2c00_0060, 0)));
        assert_eq!(face_flags(0x7), Some((0, 200 << 20)));
        assert_eq!(face_flags(0x6), Some((0, 201 << 20)));
        assert_eq!(face_flags(0x4), Some((0, 203 << 20)));
        // The own material counts more.
        assert_eq!(face_flags(0xfe00_0001), Some((0, 127 << 20)));
    }

    #[test]
    fn vertices() {
        assert_eq!(vertex_flags(0x13f, 0), 0x13f);
        assert_eq!(vertex_flags(0x13f, 5 << 20), 0x13f | 5 << 20);
        assert_eq!(vertex_flags(0x13f | 200 << 20, 5 << 20), 0x13f | 25 << 20);
        assert_eq!(vertex_flags(0x13f | 201 << 20, 5 << 20), 0x13f | 45 << 20);
        assert_eq!(vertex_flags(0x13f | 7 << 20, 5 << 20), 0x13f | 5 << 20);
        assert_eq!(vertex_flags(0x403f, 0), 0x403d);
        assert_eq!(vertex_flags(0x803f, 0), 0x803d);
        assert_eq!(vertex_flags(0xc03f, 0), 0xc03f);
    }
}
