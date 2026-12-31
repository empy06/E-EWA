//! For `Audio/Shared/PcmCache.hpp`. The cache may be used from several threads.

use std::ffi::c_void;
use std::sync::Arc;

use poseidon_audio::pcm_cache::PcmCache;

use crate::{bytes, WriteFn};

#[repr(C)]
pub struct PcmCacheStats {
    entries: usize,
    bytes: usize,
    hits: u64,
    misses: u64,
    inserts: u64,
    evictions: u64,
}

#[no_mangle]
pub extern "C" fn prs_pcm_cache_new() -> *const PcmCache {
    Arc::into_raw(Arc::default())
}

/// # Safety
/// `cache` must come from `prs_pcm_cache_new` and not be used by C++ afterwards.
#[no_mangle]
pub unsafe extern "C" fn prs_pcm_cache_free(cache: *const PcmCache) {
    // SAFETY: promised by the caller.
    drop(unsafe { Arc::from_raw(cache) });
}

/// Passes the samples to `write`, unless there are none.
///
/// # Safety
/// `name` must be readable for `size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_pcm_cache_find(
    cache: &PcmCache,
    name: *const u8,
    size: usize,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let Some(pcm) = cache.find(unsafe { bytes(name, size) }) else { return false };
    // SAFETY: promised by the caller.
    unsafe { write(context, pcm.as_ptr(), pcm.len()) };
    true
}

/// # Safety
/// `name` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_pcm_cache_contains(
    cache: &PcmCache,
    name: *const u8,
    size: usize,
) -> bool {
    // SAFETY: promised by the caller.
    cache.contains(unsafe { bytes(name, size) })
}

/// # Safety
/// `name` must be readable for `size` bytes, and `pcm` for `pcm_size`.
#[no_mangle]
pub unsafe extern "C" fn prs_pcm_cache_insert(
    cache: &PcmCache,
    name: *const u8,
    size: usize,
    pcm: *const u8,
    pcm_size: usize,
) -> bool {
    // SAFETY: promised by the caller.
    unsafe { cache.insert(bytes(name, size), bytes(pcm, pcm_size)) }
}

#[no_mangle]
pub extern "C" fn prs_pcm_cache_clear(cache: &PcmCache) {
    cache.clear();
}

#[no_mangle]
pub extern "C" fn prs_pcm_cache_evict(cache: &PcmCache, size: usize) -> usize {
    cache.evict(size)
}

#[no_mangle]
pub extern "C" fn prs_pcm_cache_stats(cache: &PcmCache) -> PcmCacheStats {
    let stats = cache.stats();
    PcmCacheStats {
        entries: stats.entries,
        bytes: stats.bytes,
        hits: stats.hits,
        misses: stats.misses,
        inserts: stats.inserts,
        evictions: stats.evictions,
    }
}
