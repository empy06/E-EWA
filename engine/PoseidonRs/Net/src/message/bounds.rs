//! `WireBounds.hpp`: whether numbers from others make sense. The C++ keeps its inline functions,
//! because its callers are not ported yet.

/// `ValidCount` and `ValidLength`.
pub fn valid_count(count: i32, cap: i32) -> bool {
    (0..=cap).contains(&count)
}

/// `count * size` fits into an `int`.
pub fn mul_fits_int(count: i32, size: i32) -> bool {
    count >= 0 && size > 0 && count.checked_mul(size).is_some()
}

/// `span` bytes at `offset` are inside of `size` bytes.
pub fn range_in_bounds(offset: i32, span: i32, size: i32) -> bool {
    offset >= 0 && span >= 0 && offset.checked_add(span).is_some_and(|end| end <= size)
}

/// How many elements follow a header in a packet.
pub fn trailing_element_count(payload: i32, header: i32, element: i32) -> i32 {
    if payload < header || element <= 0 {
        0
    } else {
        // DIVERGENCE: undefined in C++ if the difference overflows, which takes a header of
        // negative size. It wraps here.
        payload.wrapping_sub(header) / element
    }
}

/// `serial` is at most `span` away from the window `low..=high`. Serial numbers start again after
/// the largest one.
pub fn serial_within_span(serial: u32, low: u32, high: u32, span: i64) -> bool {
    let distance = |from: u32, to: u32| i64::from(to.wrapping_sub(from) as i32);
    distance(high, serial) <= span && distance(serial, low) <= span
}

/// `DecodeCountFits`: every element of an array takes at least one byte.
pub fn decode_count_fits(count: i32, remaining: usize) -> bool {
    usize::try_from(count).is_ok_and(|count| count <= remaining)
}

/// A piece of a file fits to the size of the file and the number of pieces.
pub fn segment_in_bounds(size: i32, segments: i32, segment: i32, offset: i32, data: i32) -> bool {
    size >= 0 && (0..segments).contains(&segment) && range_in_bounds(offset, data, size)
}

/// A letter or `_`, and then up to `max_len` in all of these and digits. `name` ends at a NUL.
pub fn valid_identifier(name: &[u8], max_len: i32) -> bool {
    let name = poseidon_core::text::until_nul(name);
    name.first().is_some_and(|&c| c.is_ascii_alphabetic() || c == b'_')
        && usize::try_from(max_len).is_ok_and(|max| name.len() <= max)
        && name.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'_')
}
