//! Vectors and matrices in the engine's other binary formats (`SerializeBinExt.cpp`): plain
//! floats, one column after the other.

use poseidon_core::{BinLoader, OutStream};

use super::value::{Matrix4, Vector3};

/// DIVERGENCE: if the data ends early, C++ gives whatever was on the stack. This gives zeros.
pub fn load_vector(f: &mut BinLoader<'_>) -> Vector3 {
    f.value().unwrap_or_default()
}

/// Aside, up and direction. The identity if the data ends early.
pub fn load_matrix3(f: &mut BinLoader<'_>) -> [Vector3; 3] {
    let Matrix4 { aside, up, dir, .. } = Matrix4::IDENTITY;
    f.value().unwrap_or([aside, up, dir])
}

/// The identity if the data ends early.
pub fn load_matrix4(f: &mut BinLoader<'_>) -> Matrix4 {
    f.value().map_or(Matrix4::IDENTITY, |[aside, up, dir, position]: [Vector3; 4]| Matrix4 {
        aside,
        up,
        dir,
        position,
    })
}

/// The counterpart of all three: a matrix is three or four vectors, in the order of the fields
/// of [`Matrix4`].
pub fn save_vectors(out: &mut OutStream, vectors: &[Vector3]) {
    for value in vectors.iter().flatten() {
        out.write(&value.to_le_bytes());
    }
}
