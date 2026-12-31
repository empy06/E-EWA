//! Matrices as the graphics card gets them: `engine/Poseidon/Graphics/Core/MatrixConversion.cpp`.

/// The rows of a `GfxMatrix`.
pub type GfxMatrix = [[f32; 4]; 4];

/// A `Matrix4` of the engine: where the axes x, y and z point to, and the position.
pub type Transform = [[f32; 3]; 4];

/// `ConvertMatrix`: the axes become rows. The game keeps the C++ of this and the next one, which
/// are a few copies.
pub fn convert_matrix([aside, up, direction, position]: &Transform) -> GfxMatrix {
    let row = |&[x, y, z]: &[f32; 3], w| [x, y, z, w];
    [row(aside, 0.0), row(up, 0.0), row(direction, 0.0), row(position, 1.0)]
}

/// `ConvertMatrixTransposed`: the axes become columns.
pub fn convert_matrix_transposed(matrix: &Transform) -> GfxMatrix {
    let row = |i: usize| matrix.map(|axis| axis[i]);
    [row(0), row(1), row(2), [0.0, 0.0, 0.0, 1.0]]
}

/// `ConvertProjectionMatrix`. A bias above 0 moves everything a little towards the camera.
/// `w_buffer` tells if the graphics card sorts by distance instead of depth.
pub fn convert_projection_matrix(matrix: &Transform, z_bias: f32, w_buffer: bool) -> GfxMatrix {
    let [aside, up, direction, position] = matrix;
    let (mut c, mut d) = (direction[2], position[2]);
    if z_bias > 0.0 && w_buffer {
        let scale = 1.0 + z_bias * 1e-5;
        let far = d / (1.0 - c) * scale;
        // C++ adds 0, which makes a 0 of -0.
        let near = -d / c * scale + 0.0;
        c = far / (far - near);
        d = -c * near;
    } else if z_bias > 0.0 {
        let scale = 1.0 - z_bias * 1e-7;
        c = c * scale + -z_bias * 1e-6;
        d *= scale;
    }
    [[aside[0], 0.0, 0.0, 0.0], [0.0, up[1], 0.0, 0.0], [0.0, 0.0, c, 1.0], [0.0, 0.0, d, 0.0]]
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATRIX: Transform =
        [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0], [10.0, 11.0, 12.0]];

    #[test]
    fn rows_and_columns() {
        let rows = convert_matrix(&MATRIX);
        assert_eq!((rows[0], rows[3]), ([1.0, 2.0, 3.0, 0.0], [10.0, 11.0, 12.0, 1.0]));
        let columns = convert_matrix_transposed(&MATRIX);
        assert_eq!((columns[0], columns[3]), ([1.0, 4.0, 7.0, 10.0], [0.0, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn projection() {
        // From 1 to 101.
        let mut matrix = MATRIX;
        (matrix[2][2], matrix[3][2]) = (1.01, -1.01);
        let depth = |z_bias, w_buffer| {
            let result = convert_projection_matrix(&matrix, z_bias, w_buffer);
            assert_eq!(
                [result[0][0], result[1][1], result[2][3], result[3][3]],
                [1.0, 5.0, 1.0, 0.0]
            );
            (result[2][2], result[3][2])
        };
        assert_eq!((depth(0.0, true), depth(-1.0, false)), ((1.01, -1.01), (1.01, -1.01)));
        let (c, d) = depth(1000.0, false);
        assert!(c < 1.01 && (c + 0.001 - 1.01 * 0.9999).abs() < 1e-6 && d > -1.01);
        let (c, d) = depth(1000.0, true);
        assert!((-d / c - 1.01).abs() < 1e-5);
    }
}
