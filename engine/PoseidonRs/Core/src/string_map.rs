//! `MapStringToClass` (`engine/Poseidon/Foundation/Containers/HashMap.hpp`).
//!
//! A chained hash map whose iteration order is visible to engine code, so the hash, the
//! growth policy and the chain order all match C++. Keys are compared exactly; callers
//! lowercase them first where the engine does.

use crate::text::until_nul;

const DEFAULT_TABLE_SIZE: usize = 15;
const ITEMS_PER_CHAIN: usize = 32;

pub trait Keyed {
    fn key(&self) -> &[u8];
}

pub fn hash(key: &[u8]) -> u32 {
    until_nul(key).iter().fold(0u32, |h, &b| h.wrapping_mul(33).wrapping_add(u32::from(b)))
}

#[derive(Clone, Debug)]
pub struct StringMap<T> {
    /// Empty until the first insert, like the lazily allocated C++ table.
    chains: Vec<Vec<T>>,
    table_size: usize,
    count: usize,
}

impl<T> Default for StringMap<T> {
    fn default() -> Self {
        Self { chains: Vec::new(), table_size: DEFAULT_TABLE_SIZE, count: 0 }
    }
}

impl<T: Keyed> StringMap<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn len(&self) -> usize {
        self.count
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn slot(&self, key: &[u8]) -> usize {
        hash(key) as usize % self.table_size
    }

    pub fn get(&self, key: &[u8]) -> Option<&T> {
        let key = until_nul(key);
        self.chains.get(self.slot(key))?.iter().find(|item| until_nul(item.key()) == key)
    }

    pub fn get_mut(&mut self, key: &[u8]) -> Option<&mut T> {
        let key = until_nul(key);
        let slot = self.slot(key);
        self.chains.get_mut(slot)?.iter_mut().find(|item| until_nul(item.key()) == key)
    }

    /// Insert, or overwrite in place when the key exists.
    pub fn insert(&mut self, value: T) {
        if let Some(old) = self.get_mut(value.key()) {
            *old = value;
            return;
        }
        let mut max = ITEMS_PER_CHAIN * self.table_size;
        if self.count + 1 > max {
            let mut size = self.table_size + 1;
            while self.count + 1 > max {
                size *= 2;
                max = ITEMS_PER_CHAIN * (size - 1);
            }
            self.rebuild(size - 1);
        }
        if self.chains.is_empty() {
            self.chains.resize_with(self.table_size, Vec::new);
        }
        let slot = self.slot(value.key());
        self.chains[slot].push(value);
        self.count += 1;
    }

    pub fn remove(&mut self, key: &[u8]) -> Option<T> {
        let key = until_nul(key);
        let slot = self.slot(key);
        let chain = self.chains.get_mut(slot)?;
        let index = chain.iter().position(|item| until_nul(item.key()) == key)?;
        let item = chain.remove(index);
        self.count -= 1;
        if self.count == 0 {
            self.clear();
        }
        Some(item)
    }

    /// Drop all items. The table keeps its grown size, as in C++.
    pub fn clear(&mut self) {
        self.chains.clear();
        self.count = 0;
    }

    fn rebuild(&mut self, table_size: usize) {
        self.table_size = table_size;
        if self.chains.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.chains);
        self.chains.resize_with(table_size, Vec::new);
        for item in old.into_iter().flatten() {
            let slot = self.slot(item.key());
            self.chains[slot].push(item);
        }
    }

    /// Items in the order C++ `ForEach` visits them.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.chains.iter().flatten()
    }

    /// Must not be used to change keys.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.chains.iter_mut().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Item(String, u32);
    impl Keyed for Item {
        fn key(&self) -> &[u8] {
            self.0.as_bytes()
        }
    }

    #[test]
    fn grows_past_the_chain_limit_and_keeps_everything() {
        let mut map = StringMap::new();
        for i in 0..2000 {
            map.insert(Item(format!("k{i}"), i));
        }
        assert_eq!(map.len(), 2000);
        assert_eq!(map.table_size, 63, "15 -> 31 -> 63");
        assert!((0..2000).all(|i| map.get(format!("k{i}").as_bytes()).unwrap().1 == i));
        assert_eq!(map.iter().count(), 2000);
    }

    #[test]
    fn duplicate_overwrites_and_remove_works() {
        let mut map = StringMap::new();
        map.insert(Item("a".into(), 1));
        map.insert(Item("a".into(), 2));
        assert_eq!(map.len(), 1);
        assert_eq!(map.get(b"a").unwrap().1, 2);
        assert!(map.get(b"A").is_none());
        assert_eq!(map.remove(b"a"), Some(Item("a".into(), 2)));
        assert!(map.is_empty() && map.get(b"a").is_none());
    }
}
