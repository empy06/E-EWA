//! C interface to `poseidon_core::{lock_cache, file_cache, addon}`.

use std::ffi::c_void;
use std::sync::Mutex;

use poseidon_core::addon::AddonRegistry;
use poseidon_core::file_cache;
use poseidon_core::lock_cache;

use crate::bytes;

/// Process-global addon registry backing `Poseidon::AddonSystem` when `POSEIDON_USE_RUST` is on.
static ADDON_REGISTRY: Mutex<Option<AddonRegistry>> = Mutex::new(None);

fn with_registry<R>(f: impl FnOnce(&mut AddonRegistry) -> R) -> R {
    let mut guard = ADDON_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let reg = guard.get_or_insert_with(AddonRegistry::new);
    f(reg)
}

/// Callback invoked by [`prs_addon_registry_find`] with the stored `name` and `prefix` bytes.
pub type AddonFoundFn = unsafe extern "C" fn(
    context: *mut c_void,
    name: *const u8,
    name_len: usize,
    prefix: *const u8,
    prefix_len: usize,
);

/// `LockField::IsLocked` on a single cell byte.
#[no_mangle]
pub extern "C" fn prs_lock_field_is_locked(cell: u8, soldier: bool) -> bool {
    lock_cache::is_cell_locked(cell, soldier)
}

/// `LockField::Lock` on a single cell byte.
#[no_mangle]
pub extern "C" fn prs_lock_field_lock(cell: u8, soldier: bool, lock: bool) -> u8 {
    lock_cache::lock_cell(cell, soldier, lock)
}

/// `FileCache::Priority()`.
#[no_mangle]
pub extern "C" fn prs_file_cache_priority() -> f32 {
    file_cache::priority()
}

/// Loop condition of `FileCache::Maintain()`.
#[no_mangle]
pub extern "C" fn prs_file_cache_should_evict(
    size: i32,
    max_size: i32,
    count: usize,
    max_files: usize,
) -> bool {
    file_cache::should_evict(size, max_size, count, max_files)
}

/// `AddonSystem::RegisterAddon(name, prefix)`.
///
/// # Safety
/// `name` must be readable for `name_len` bytes (or `name_len == 0`);
/// `prefix` must be readable for `prefix_len` bytes (or `prefix_len == 0`).
#[no_mangle]
pub unsafe extern "C" fn prs_addon_registry_register(
    name: *const u8,
    name_len: usize,
    prefix: *const u8,
    prefix_len: usize,
) {
    // SAFETY: promised by the caller.
    let name = unsafe { bytes(name, name_len) };
    // SAFETY: promised by the caller.
    let prefix = unsafe { bytes(prefix, prefix_len) };
    with_registry(|reg| reg.register(name, prefix));
}

/// `AddonSystem::FindAddonInfo(name)`.
///
/// Returns `true` and invokes `on_found` if present; returns `false` otherwise.
///
/// # Safety
/// `name` must be readable for `name_len` bytes (or `name_len == 0`);
/// if `on_found` is `Some`, it must be callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_addon_registry_find(
    name: *const u8,
    name_len: usize,
    on_found: Option<AddonFoundFn>,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let name = unsafe { bytes(name, name_len) };
    // Clone out before invoking the callback so a re-entrant caller cannot deadlock on the mutex.
    let found =
        with_registry(|reg| reg.find(name).map(|i| (i.name().to_vec(), i.prefix().to_vec())));
    match found {
        Some((n, p)) => {
            if let Some(cb) = on_found {
                // SAFETY: promised by the caller; slices stay valid for the duration of this call.
                unsafe { cb(context, n.as_ptr(), n.len(), p.as_ptr(), p.len()) };
            }
            true
        }
        None => false,
    }
}

/// `AddonSystem::ClearRegistry()`.
#[no_mangle]
pub extern "C" fn prs_addon_registry_clear() {
    with_registry(AddonRegistry::clear);
}
