//! `FileCache` priority and LRU policy matching `engine/Poseidon/IO/FileServer.cpp`.

use crate::text::until_nul;

/// Average expected file size used by `FileCache::Priority` (`64 * 1024`).
pub const FILE_CACHE_ITEM_MEM_SIZE: i32 = 64 * 1024;

/// `FileCache::Priority()` — estimated CPU time per byte.
///
/// Matches C++: `const float itemTime = 300000 * 0.1; return itemTime / FileCacheItemMemSize;`.
#[inline]
pub fn priority() -> f32 {
    const ITEM_TIME: f32 = (300_000_f64 * 0.1_f64) as f32;
    ITEM_TIME / (FILE_CACHE_ITEM_MEM_SIZE as f32)
}

/// Loop condition of `FileCache::Maintain()`:
/// `(_size > _maxSize || _cache.Size() > _maxFiles) && _cache.Size() > 1`.
#[inline]
pub const fn should_evict(size: i32, max_size: i32, count: usize, max_files: usize) -> bool {
    (size > max_size || count > max_files) && count > 1
}

/// `FileCache::Find(const char* name)` — exact case-sensitive `strcmp` match.
pub fn find(names: &[&[u8]], name: &[u8]) -> Option<usize> {
    let needle = until_nul(name);
    names.iter().position(|entry| until_nul(entry) == needle)
}

/// `FileCache::MoveToFront(int index)` — removes `index` and inserts it at `0`.
///
/// Panics if `index >= items.len()`.
#[inline]
pub fn move_to_front<T>(items: &mut [T], index: usize) {
    items[..=index].rotate_right(1);
}

/// Standalone LRU cache policy tracking entry names and byte sizes in MRU-first order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileCachePolicy {
    max_size: i32,
    max_files: i32,
    size: i32,
    entries: Vec<(Vec<u8>, i32)>,
}

impl FileCachePolicy {
    pub fn new(max_size: i32, max_files: i32) -> Self {
        Self { max_size, max_files, size: 0, entries: Vec::new() }
    }

    #[inline]
    pub fn priority() -> f32 {
        priority()
    }

    #[inline]
    pub fn max_size(&self) -> i32 {
        self.max_size
    }

    #[inline]
    pub fn max_files(&self) -> i32 {
        self.max_files
    }

    #[inline]
    pub fn size(&self) -> i32 {
        self.size
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[inline]
    pub fn entries(&self) -> &[(Vec<u8>, i32)] {
        &self.entries
    }

    #[inline]
    pub fn should_evict(&self) -> bool {
        let max_files = if self.max_files < 0 { 0 } else { self.max_files as usize };
        should_evict(self.size, self.max_size, self.entries.len(), max_files)
    }

    /// `FileCache::Find(const char* name)`.
    pub fn find(&self, name: &[u8]) -> Option<usize> {
        let needle = until_nul(name);
        self.entries.iter().position(|(entry, _)| until_nul(entry) == needle)
    }

    /// `FileCache::MoveToFront(int index)`.
    pub fn move_to_front(&mut self, index: usize) {
        move_to_front(&mut self.entries, index);
    }

    /// `FileCache::DeleteLast()`. Returns the removed entry, if any.
    pub fn delete_last(&mut self) -> Option<(Vec<u8>, i32)> {
        let removed = self.entries.pop()?;
        self.size -= removed.1;
        Some(removed)
    }

    /// `FileCache::Maintain()`. Returns the number of evicted entries.
    pub fn maintain(&mut self) -> usize {
        let mut evicted = 0usize;
        while self.should_evict() {
            self.delete_last();
            evicted += 1;
        }
        evicted
    }

    /// Shared LRU update path for `FileCache::Load` / `FileCache::Store`.
    ///
    /// Returns `true` if `name` was already present (moved to front), or `false` if inserted at
    /// index `0` and `maintain()` was executed.
    pub fn touch_or_insert(&mut self, name: &[u8], byte_size: i32) -> bool {
        if let Some(index) = self.find(name) {
            if index != 0 {
                self.move_to_front(index);
            }
            return true;
        }
        self.entries.insert(0, (until_nul(name).to_vec(), byte_size));
        self.size += byte_size;
        self.maintain();
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_matches_cpp_formula() {
        let p = priority();
        let expected = 30_000.0_f32 / 65_536.0_f32;
        assert_eq!(p.to_bits(), expected.to_bits());
    }

    #[test]
    fn should_evict_respects_size_files_and_min_one() {
        assert!(!should_evict(100, 100, 2, 2));
        assert!(!should_evict(200, 100, 1, 2)); // never evict the last remaining entry
        assert!(!should_evict(50, 100, 1, 0)); // never evict the last remaining entry
        assert!(should_evict(101, 100, 2, 5));
        assert!(should_evict(50, 100, 3, 2));
    }

    #[test]
    fn lru_ordering_and_eviction() {
        let mut cache = FileCachePolicy::new(100, 3);
        assert!(!cache.touch_or_insert(b"a.pbo", 40));
        assert!(!cache.touch_or_insert(b"b.pbo", 40));
        assert!(!cache.touch_or_insert(b"c.pbo", 20));
        assert_eq!(cache.size(), 100);
        assert_eq!(cache.find(b"c.pbo"), Some(0));
        assert_eq!(cache.find(b"b.pbo"), Some(1));
        assert_eq!(cache.find(b"a.pbo"), Some(2));

        // Case-sensitive lookup like strcmp.
        assert_eq!(cache.find(b"A.PBO"), None);

        // Touching "a.pbo" promotes it to the front.
        assert!(cache.touch_or_insert(b"a.pbo", 40));
        assert_eq!(cache.find(b"a.pbo"), Some(0));
        assert_eq!(cache.find(b"c.pbo"), Some(1));
        assert_eq!(cache.find(b"b.pbo"), Some(2));

        // Inserting "d.pbo" (30 bytes) exceeds both max_size (130 > 100) and max_files (4 > 3),
        // evicting LRU "b.pbo" (40 bytes) -> remaining size 90, count 3.
        assert!(!cache.touch_or_insert(b"d.pbo", 30));
        assert_eq!(cache.size(), 90);
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.find(b"d.pbo"), Some(0));
        assert_eq!(cache.find(b"a.pbo"), Some(1));
        assert_eq!(cache.find(b"c.pbo"), Some(2));
        assert_eq!(cache.find(b"b.pbo"), None);

        // Oversized single entry still stays in cache (Maintain requires count > 1).
        assert!(!cache.touch_or_insert(b"huge.pbo", 500));
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.size(), 500);
        assert_eq!(cache.find(b"huge.pbo"), Some(0));
    }

    #[test]
    fn move_to_front_preserves_relative_order() {
        let mut items = vec![b"x".as_slice(), b"y".as_slice(), b"z".as_slice(), b"w".as_slice()];
        move_to_front(&mut items, 2);
        assert_eq!(items, vec![b"z".as_slice(), b"x".as_slice(), b"y".as_slice(), b"w".as_slice()]);
        assert_eq!(find(&items, b"x\0ignored"), Some(1));
        move_to_front(&mut items, 0);
        assert_eq!(items, vec![b"z".as_slice(), b"x".as_slice(), b"y".as_slice(), b"w".as_slice()]);
    }
}
