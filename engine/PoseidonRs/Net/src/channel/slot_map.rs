//! `ImplicitMap` of `Foundation/Containers/Maps.hpp`. Its order decides which channel sends next,
//! and which message is sent again first.
//!
//! Left out: `ExplicitMap`, which has the players of the sessions, and what nothing uses.

/// Sizes of the table.
const PRIMES: [u32; 24] = [
    5, 13, 31, 61, 127, 251, 509, 1021, 2039, 4051, 8111, 16223, 32467, 64937, 129_887, 259_781,
    519_577, 1_039_169, 2_078_339, 4_156_709, 8_313_433, 16_626_941, 33_253_889, 66_507_787,
];

/// `REMOVED_LOW_MARK`
const FEW_REMOVED: u32 = 6;

enum Slot<V> {
    Empty,
    /// The search for something else has to go on behind it.
    Removed,
    Used(u64, V),
}

/// A hash map whose values can be asked for by the number of their slot.
pub(super) struct SlotMap<V> {
    slots: Vec<Slot<V>>,
    used: u32,
    removed: u32,
    load_factor: f32,
    /// With this many slots not empty, the table is made anew.
    limit: u32,
}

impl<V> SlotMap<V> {
    pub fn new(size: u32, load_factor: f32) -> Self {
        let mut map = Self { slots: Vec::new(), used: 0, removed: 0, load_factor, limit: 0 };
        map.resize(size);
        map
    }

    fn resize(&mut self, size: u32) {
        let wanted = (size as f32 / self.load_factor + 1.0) as u32;
        let count = PRIMES.into_iter().find(|&prime| prime >= wanted).unwrap_or(PRIMES[23]);
        let mut slots = Vec::new();
        slots.resize_with(count as usize, || Slot::Empty);
        for slot in std::mem::replace(&mut self.slots, slots) {
            if let Slot::Used(key, value) = slot {
                let place = self.empty_slot(key);
                self.slots[place] = Slot::Used(key, value);
            }
        }
        self.limit = (count as f32 * self.load_factor) as u32 + 1;
        self.removed = 0;
    }

    /// The slots in which to look for `key`, up to the first empty one. There always is one, as
    /// the load factor is below 1.
    fn probe(&self, key: u64) -> impl Iterator<Item = usize> + '_ {
        let start = (key % self.slots.len() as u64) as usize;
        let slots = (start..self.slots.len()).chain(0..start);
        slots.take_while(|&place| !matches!(self.slots[place], Slot::Empty))
    }

    fn empty_slot(&self, key: u64) -> usize {
        let start = (key % self.slots.len() as u64) as usize;
        (start + self.probe(key).count()) % self.slots.len()
    }

    fn find(&self, key: u64) -> Option<usize> {
        self.probe(key)
            .find(|&place| matches!(self.slots[place], Slot::Used(other, _) if other == key))
    }

    pub fn get(&self, key: u64) -> Option<&V> {
        self.at(self.find(key)?)
    }

    pub fn get_mut(&mut self, key: u64) -> Option<&mut V> {
        let place = self.find(key)?;
        match &mut self.slots[place] {
            Slot::Used(_, value) => Some(value),
            _ => None,
        }
    }

    /// Replaces what was there under `key`.
    pub fn put(&mut self, key: u64, value: V) {
        let place = if let Some(place) = self.find(key) {
            place
        } else {
            let old = self.probe(key).filter(|&place| matches!(self.slots[place], Slot::Removed));
            if let Some(place) = old.last() {
                self.removed -= 1;
                self.used += 1;
                place
            } else {
                if self.used + self.removed + 1 >= self.limit {
                    self.resize(match self.removed {
                        0 => self.used + 1,
                        1..FEW_REMOVED => self.used + FEW_REMOVED,
                        _ => self.used + (self.removed >> 1) + 1,
                    });
                }
                self.used += 1;
                self.empty_slot(key)
            }
        };
        self.slots[place] = Slot::Used(key, value);
    }

    pub fn remove(&mut self, key: u64) -> Option<V> {
        let place = self.find(key)?;
        self.used -= 1;
        self.removed += 1;
        match std::mem::replace(&mut self.slots[place], Slot::Removed) {
            Slot::Used(_, value) => Some(value),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.used == 0
    }

    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// What is in slot number `place`.
    pub fn at(&self, place: usize) -> Option<&V> {
        match self.slots.get(place) {
            Some(Slot::Used(_, value)) => Some(value),
            _ => None,
        }
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        (0..self.slots.len()).filter_map(|place| self.at(place))
    }

    /// `getFirstCyclic` and `getNextCyclic`: everything, starting with the slot `origin`, each
    /// with the slot after it.
    pub fn round(&self, origin: usize) -> impl Iterator<Item = (usize, &V)> {
        let slots = (origin..self.slots.len()).chain(0..origin);
        slots.filter_map(|place| Some((place + 1, self.at(place)?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn is_a_map() {
        let (mut map, mut model) = (SlotMap::new(2, 0.5), BTreeMap::new());
        let mut random = 3u32;
        for step in 0..30_000 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let key = u64::from(random >> 16) % (1 + step / 100);
            if random >> 8 & 7 < 4 {
                map.put(key, step);
                model.insert(key, step);
            } else {
                assert_eq!(map.remove(key), model.remove(&key));
            }
            assert_eq!(map.get(key + 1), model.get(&(key + 1)));
            assert_eq!(map.is_empty(), model.is_empty());
        }
        let mut values: Vec<_> = map.values().copied().collect();
        values.sort_unstable();
        let mut expected: Vec<_> = model.into_values().collect();
        expected.sort_unstable();
        assert_eq!(values, expected);
    }

    #[test]
    fn a_removed_slot_is_used_again() {
        let mut map = SlotMap::new(2, 0.5);
        assert_eq!(map.slot_count(), 5);
        for key in [1, 6, 11] {
            map.put(key, key);
        }
        // The third one made the table larger.
        assert_eq!((map.slot_count(), map.values().count()), (13, 3));
        assert_eq!(
            map.round(7).map(|(next, &key)| (next, key)).collect::<Vec<_>>(),
            [(12, 11), (2, 1), (7, 6)]
        );
        map.remove(1);
        map.put(14, 14);
        assert_eq!(map.at(1), Some(&14));
    }
}
