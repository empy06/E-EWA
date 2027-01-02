//! C interface to `poseidon_core::random`.

use poseidon_core::random::{self, TABLE_SIZE};

/// # Safety
/// `out` must be writable for `len` `i16` elements (unless `len == 0`).
#[no_mangle]
pub unsafe extern "C" fn prs_random_table_fill(seed: i32, out: *mut i16, len: usize) {
    if len == 0 || out.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let dst = unsafe { std::slice::from_raw_parts_mut(out, len) };
    random::fill_table(seed, dst);
}

/// # Safety
/// `table` must point to `TABLE_SIZE` readable `i16` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_random_table_seed2(table: *const i16, x: i32, z: i32) -> i32 {
    // SAFETY: promised by the caller.
    let table = unsafe { &*table.cast::<[i16; TABLE_SIZE]>() };
    random::table_seed2(table, x, z)
}

/// # Safety
/// `table` must point to `TABLE_SIZE` readable `i16` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_random_table_seed2_ref(table: *const i16, x: i32, z: i32) -> i32 {
    // SAFETY: promised by the caller.
    let table = unsafe { &*table.cast::<[i16; TABLE_SIZE]>() };
    random::table_seed2_ref(table, x, z)
}

/// # Safety
/// `table` must point to `TABLE_SIZE` readable `i16` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_random_table_seed3(table: *const i16, x: i32, z: i32, y: i32) -> i32 {
    // SAFETY: promised by the caller.
    let table = unsafe { &*table.cast::<[i16; TABLE_SIZE]>() };
    random::table_seed3(table, x, z, y)
}

/// # Safety
/// `seed_table` and `value_table` must each point to `TABLE_SIZE` readable `i16` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_random_value_seeded(
    seed_table: *const i16,
    value_table: *const i16,
    seed: i32,
) -> f32 {
    // SAFETY: promised by the caller.
    let seed_table = unsafe { &*seed_table.cast::<[i16; TABLE_SIZE]>() };
    // SAFETY: promised by the caller.
    let value_table = unsafe { &*value_table.cast::<[i16; TABLE_SIZE]>() };
    random::value_seeded(seed_table, value_table, seed)
}

/// # Safety
/// `value_table` must point to `TABLE_SIZE` readable `i16` elements; `seed` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_random_value_next(value_table: *const i16, seed: *mut i32) -> f32 {
    // SAFETY: promised by the caller.
    let value_table = unsafe { &*value_table.cast::<[i16; TABLE_SIZE]>() };
    // SAFETY: promised by the caller.
    let seed = unsafe { &mut *seed };
    random::value_next(value_table, seed)
}

/// # Safety
/// `value_table` must point to `TABLE_SIZE` readable `i16` elements; `seed` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_random_gauss(
    value_table: *const i16,
    seed: *mut i32,
    min: f32,
    mid: f32,
    max: f32,
) -> f32 {
    // SAFETY: promised by the caller.
    let value_table = unsafe { &*value_table.cast::<[i16; TABLE_SIZE]>() };
    // SAFETY: promised by the caller.
    let seed = unsafe { &mut *seed };
    random::gauss(value_table, seed, min, mid, max)
}

/// # Safety
/// `value_table` must point to `TABLE_SIZE` readable `i16` elements; `seed` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_random_plus_minus(
    value_table: *const i16,
    seed: *mut i32,
    a: f32,
    b: f32,
) -> f32 {
    // SAFETY: promised by the caller.
    let value_table = unsafe { &*value_table.cast::<[i16; TABLE_SIZE]>() };
    // SAFETY: promised by the caller.
    let seed = unsafe { &mut *seed };
    random::plus_minus(value_table, seed, a, b)
}
