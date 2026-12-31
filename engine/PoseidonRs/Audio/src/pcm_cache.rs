//! Decoded sounds, so that playing one again needs neither the file nor the decoder.
//! Replaces `Audio/Shared/PcmCache`. Used from several threads.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Longer sounds do not get in.
pub const MAX_ENTRY_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;

/// `PcmCache::Stats`. Only `entries` and `bytes` ever go down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub entries: usize,
    pub bytes: usize,
    pub hits: u64,
    pub misses: u64,
    pub inserts: u64,
    pub evictions: u64,
}

#[derive(Debug, Default)]
pub struct PcmCache(Mutex<Inner>);

#[derive(Debug, Default)]
struct Inner {
    /// With the time of the last use.
    entries: HashMap<Vec<u8>, (u64, Arc<[u8]>)>,
    /// Names by the time of their last use.
    by_use: BTreeMap<u64, Vec<u8>>,
    clock: u64,
    stats: Stats,
}

impl Inner {
    fn touch(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// Drops what has not been used for longest. Returns its size, or `None` if there is nothing.
    fn evict_one(&mut self) -> Option<usize> {
        let (_, name) = self.by_use.pop_first()?;
        let size = self.entries.remove(&name).map_or(0, |(_, pcm)| pcm.len());
        self.stats.bytes -= size;
        self.stats.evictions += 1;
        Some(size)
    }
}

impl PcmCache {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn find(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        let name = key(name);
        let mut inner = self.lock();
        let now = inner.touch();
        let inner = &mut *inner;
        let Some((used, pcm)) = inner.entries.get_mut(&name) else {
            inner.stats.misses += 1;
            return None;
        };
        inner.by_use.remove(&std::mem::replace(used, now));
        inner.by_use.insert(now, name);
        inner.stats.hits += 1;
        Some(pcm.clone())
    }

    /// Whether `find` would succeed; does not count as a use.
    pub fn contains(&self, name: &[u8]) -> bool {
        self.lock().entries.contains_key(&key(name))
    }

    /// Returns whether it got in: not if it is empty, too long, or there already.
    pub fn insert(&self, name: &[u8], pcm: &[u8]) -> bool {
        if pcm.is_empty() || pcm.len() > MAX_ENTRY_BYTES {
            return false;
        }
        let name = key(name);
        let mut inner = self.lock();
        if inner.entries.contains_key(&name) {
            return false;
        }
        while inner.stats.bytes + pcm.len() > MAX_TOTAL_BYTES && inner.evict_one().is_some() {}
        let now = inner.touch();
        inner.stats.bytes += pcm.len();
        inner.stats.inserts += 1;
        inner.by_use.insert(now, name.clone());
        inner.entries.insert(name, (now, pcm.into()));
        true
    }

    pub fn clear(&self) {
        let mut inner = self.lock();
        inner.entries.clear();
        inner.by_use.clear();
        inner.stats.bytes = 0;
    }

    /// Frees at least `bytes`, or everything. Returns how much it was.
    pub fn evict(&self, bytes: usize) -> usize {
        let mut inner = self.lock();
        let mut freed = 0;
        while freed < bytes {
            let Some(size) = inner.evict_one() else { break };
            freed += size;
        }
        freed
    }

    pub fn stats(&self) -> Stats {
        let inner = self.lock();
        Stats { entries: inner.entries.len(), ..inner.stats }
    }
}

/// Names arrive with either slash and in any case.
fn key(name: &[u8]) -> Vec<u8> {
    let normal = |&byte: &u8| if byte == b'/' { b'\\' } else { byte.to_ascii_lowercase() };
    name.iter().map(normal).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_any_spelling() {
        let cache = PcmCache::default();
        assert!(cache.insert(b"Voice\\Rob\\MoveTo.wss", &[1; 1000]));
        assert!(!cache.insert(b"voice/rob/moveto.wss", &[2; 10]));
        assert_eq!(cache.find(b"voice/rob/moveto.wss").as_deref(), Some(&[1; 1000][..]));
        assert!(cache.contains(b"VOICE\\ROB\\MOVETO.WSS"));
        assert!(cache.find(b"absent.wss").is_none());
        let expected =
            Stats { entries: 1, bytes: 1000, hits: 1, misses: 1, inserts: 1, evictions: 0 };
        assert_eq!(cache.stats(), expected);
        cache.clear();
        assert_eq!(cache.stats(), Stats { entries: 0, bytes: 0, ..expected });
    }

    #[test]
    fn sizes_that_do_not_get_in() {
        let cache = PcmCache::default();
        assert!(!cache.insert(b"music.wss", &vec![0; MAX_ENTRY_BYTES + 1]));
        assert!(!cache.insert(b"empty.wss", &[]));
        assert_eq!(cache.stats(), Stats::default());
    }

    #[test]
    fn the_least_recently_used_goes_first() {
        let cache = PcmCache::default();
        let pcm = vec![0; MAX_ENTRY_BYTES];
        (0..16).for_each(|i| assert!(cache.insert(&[i], &pcm)));
        assert!(cache.find(&[0]).is_some());
        assert!(cache.insert(b"one more", &pcm));
        assert!(cache.contains(&[0]) && !cache.contains(&[1]) && cache.contains(b"one more"));
        assert_eq!((cache.stats().entries, cache.stats().evictions), (16, 1));
        assert_eq!(cache.evict(MAX_ENTRY_BYTES + 1), 2 * MAX_ENTRY_BYTES);
        assert!(!cache.contains(&[2]) && !cache.contains(&[3]) && cache.contains(&[4]));
        assert_eq!(cache.evict(usize::MAX), MAX_TOTAL_BYTES - 2 * MAX_ENTRY_BYTES);
        assert_eq!(cache.stats().bytes, 0);
    }
}
