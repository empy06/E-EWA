use poseidon_render::matrix::*;

/// `matrix` holds the axes x, y and z and the position.
#[no_mangle]
pub extern "C" fn prs_matrix_projection(
    matrix: &Transform,
    z_bias: f32,
    w_buffer: bool,
    result: &mut GfxMatrix,
) {
    *result = convert_projection_matrix(matrix, z_bias, w_buffer);
}
