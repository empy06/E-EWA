//! `ExplicitMap<int, ...>` of `Foundation/Containers/Maps.hpp`, which has the players of a server.
//! Its order decides who gets a message to all first, and who is told first that the game is
//! over.

/// Sizes of the table, `hashSize`.
const PRIMES: [u32; 24] = [
    5, 13, 31, 61, 127, 251, 509, 1021, 2039, 4051, 8111, 16223, 32467, 64937, 129_887, 259_781,
    519_577, 1_039_169, 2_078_339, 4_156_709, 8_313_433, 16_626_941, 33_253_889, 66_507_787,
];
const LOAD_FACTOR: f32 = 0.5;
/// `REMOVED_LOW_MARK`
const FEW_REMOVED: u32 = 6;
/// `keyNull` and `zombie`: these numbers cannot be kept.
const EMPTY: i32 = 0;
const REMOVED: i32 = -1;

#[derive(Clone, Debug)]
pub(super) struct PlayerMap<V> {
    keys: Vec<i32>,
    values: Vec<Option<V>>,
    used: u32,
    removed: u32,
    limit: u32,
}

impl<V> Default for PlayerMap<V> {
    fn default() -> Self {
        Self { keys: Vec::new(), values: Vec::new(), used: 0, removed: 0, limit: 0 }
    }
}

impl<V> PlayerMap<V> {
    fn start(&self, key: i32) -> usize {
        (key as u32 % self.keys.len() as u32) as usize
    }

    fn next(&self, place: usize) -> usize {
        if place + 1 >= self.keys.len() {
            0
        } else {
            place + 1
        }
    }

    fn resize(&mut self, size: u32) {
        if size < self.used {
            return;
        }
        let wanted = (size as f32 / LOAD_FACTOR + 1.0) as u32;
        let count = PRIMES.into_iter().find(|&prime| prime >= wanted).unwrap_or(PRIMES[23]);
        let keys = std::mem::replace(&mut self.keys, vec![EMPTY; count as usize]);
        let values = std::mem::take(&mut self.values);
        self.values.resize_with(count as usize, || None);
        for (key, value) in keys.into_iter().zip(values) {
            if key != EMPTY && key != REMOVED {
                let mut place = self.start(key);
                while self.keys[place] != EMPTY {
                    place = self.next(place);
                }
                self.keys[place] = key;
                self.values[place] = value;
            }
        }
        self.limit = (count as f32 * LOAD_FACTOR) as u32 + 1;
        self.removed = 0;
    }

    fn find(&self, key: i32) -> Option<usize> {
        if self.used == 0 || key == EMPTY || key == REMOVED {
            return None;
        }
        let mut place = self.start(key);
        while self.keys[place] != EMPTY {
            if self.keys[place] == key {
                return Some(place);
            }
            place = self.next(place);
        }
        None
    }

    pub fn get(&self, key: i32) -> Option<&V> {
        self.values[self.find(key)?].as_ref()
    }

    /// Does nothing with the numbers that cannot be kept.
    pub fn put(&mut self, key: i32, value: V) {
        if key == EMPTY || key == REMOVED {
            return;
        }
        if self.keys.is_empty() {
            self.resize(2);
        }
        let mut place = self.start(key);
        let mut reuse = None;
        while self.keys[place] != EMPTY {
            if self.keys[place] == REMOVED {
                reuse = Some(place);
            } else if self.keys[place] == key {
                self.values[place] = Some(value);
                return;
            }
            place = self.next(place);
        }
        if let Some(place) = reuse {
            self.used += 1;
            self.removed -= 1;
            self.keys[place] = key;
            self.values[place] = Some(value);
            return;
        }
        if self.used + self.removed + 1 >= self.limit {
            self.resize(match self.removed {
                0 => self.used + 1,
                1..FEW_REMOVED => self.used + FEW_REMOVED,
                _ => self.used + (self.removed >> 1) + 1,
            });
            place = self.start(key);
            while self.keys[place] != EMPTY {
                place = self.next(place);
            }
        }
        self.used += 1;
        self.keys[place] = key;
        self.values[place] = Some(value);
    }

    pub fn remove(&mut self, key: i32) -> Option<V> {
        let place = self.find(key)?;
        self.keys[place] = REMOVED;
        self.used -= 1;
        self.removed += 1;
        self.values[place].take()
    }

    /// `card()`
    pub fn len(&self) -> u32 {
        self.used
    }

    /// In the order of the table.
    pub fn iter(&self) -> impl Iterator<Item = (i32, &V)> {
        let pairs = self.keys.iter().zip(&self.values);
        pairs.filter_map(|(&key, value)| Some((key, value.as_ref()?)))
    }
}

#[cfg(test)]
mod tests {
    use super::PlayerMap;
    use std::collections::BTreeMap;

    #[test]
    fn is_a_map() {
        let (mut map, mut model) = (PlayerMap::default(), BTreeMap::new());
        let mut random = 7u32;
        for step in 0..20_000 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let key = (random >> 16) as i32 % (2 + step / 100) - 3;
            if random >> 8 & 7 < 4 {
                map.put(key, step);
                if key != 0 && key != -1 {
                    model.insert(key, step);
                }
            } else {
                assert_eq!(map.remove(key), model.remove(&key));
            }
            assert_eq!(map.get(key + 1), model.get(&(key + 1)));
            assert_eq!(map.len() as usize, model.len());
        }
        let mut pairs: Vec<_> = map.iter().map(|(key, &value)| (key, value)).collect();
        pairs.sort_unstable();
        assert_eq!(pairs, model.into_iter().collect::<Vec<_>>());
    }

    #[test]
    fn in_the_order_of_the_table() {
        let mut map = PlayerMap::default();
        for key in [1006, 1001, 7] {
            map.put(key, ());
        }
        // 13 slots after the third.
        assert_eq!(map.iter().map(|(key, _)| key).collect::<Vec<_>>(), [1001, 1006, 7]);
    }
}
