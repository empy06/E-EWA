//! Convex polygons as triangles that all share the first vertex.

pub const fn fan_triangle_count(vertices: i32) -> i32 {
    if vertices < 3 {
        0
    } else {
        vertices - 2
    }
}

pub const fn fan_index_count(vertices: i32) -> i32 {
    // DIVERGENCE: undefined in C++ if it does not fit. This wraps.
    fan_triangle_count(vertices).wrapping_mul(3)
}

/// Appends the triangles of a polygon whose vertices start at `base`. Returns the number of indices.
pub fn append_fan_indices(out: &mut Vec<u16>, vertices: i32, base: u16) -> i32 {
    let index = |vertex: i32| base.wrapping_add(vertex as u16);
    out.extend((2..vertices).flat_map(|k| [base, index(k - 1), index(k)]));
    fan_index_count(vertices)
}
