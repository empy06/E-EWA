//! `Foundation/Containers/Bitmask`: a set of numbers that are close to each other.
//!
//! Left out: everything that nothing uses here, or that is only about memory.

use std::collections::VecDeque;

/// In C++ the numbers are signed. They stay below 2^31, see `MAX_SERIAL` in `link.rs`.
#[derive(Default)]
pub(super) struct BitMask {
    /// Of the first bit. Always a multiple of 32.
    start: u32,
    words: VecDeque<u32>,
}

impl BitMask {
    /// Uses memory for everything between the numbers in here and `number`.
    pub fn on(&mut self, number: u32) {
        if self.words.is_empty() {
            self.start = number & !31;
        }
        while number < self.start {
            self.words.push_front(0);
            self.start -= 32;
        }
        let place = (number - self.start) as usize;
        if place / 32 >= self.words.len() {
            self.words.resize(place / 32 + 1, 0);
        }
        self.words[place / 32] |= 1 << (place % 32);
    }

    pub fn off(&mut self, number: u32) {
        if let Some((word, bit)) = self.place(number) {
            self.words[word] &= !bit;
        }
    }

    pub fn get(&self, number: u32) -> bool {
        self.place(number).is_some_and(|(word, bit)| self.words[word] & bit != 0)
    }

    fn place(&self, number: u32) -> Option<(usize, u32)> {
        let place = number.checked_sub(self.start)? as usize;
        (place / 32 < self.words.len()).then_some((place / 32, 1 << (place % 32)))
    }

    /// Forgets everything below `number`, and the memory for it.
    pub fn clear_below(&mut self, number: u32) {
        while number.saturating_sub(self.start) >= 32 && self.words.pop_front().is_some() {
            self.start += 32;
        }
        if let Some(first) = self.words.front_mut() {
            *first &= u32::MAX << number.saturating_sub(self.start);
        }
    }

    pub fn len(&self) -> u32 {
        self.words.iter().map(|word| word.count_ones()).sum()
    }

    #[cfg(test)]
    pub fn word_count(&self) -> usize {
        self.words.len()
    }

    pub fn first(&self) -> Option<u32> {
        self.at_least(self.start)
    }

    pub fn after(&self, number: u32) -> Option<u32> {
        self.at_least(number.checked_add(1)?)
    }

    fn at_least(&self, number: u32) -> Option<u32> {
        let place = number.saturating_sub(self.start);
        let mut wanted = u32::MAX << (place % 32);
        for (index, word) in self.words.iter().enumerate().skip(place as usize / 32) {
            let word = word & wanted;
            if word != 0 {
                return Some(self.start + index as u32 * 32 + word.trailing_zeros());
            }
            wanted = u32::MAX;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn all(mask: &BitMask) -> Vec<u32> {
        std::iter::successors(mask.first(), |&number| mask.after(number)).collect()
    }

    #[test]
    fn is_a_set() {
        let (mut mask, mut set) = (BitMask::default(), BTreeSet::new());
        let mut random = 7u32;
        for step in 0..20_000 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let number = (random >> 16) % 900 + step / 20;
            match random >> 8 & 7 {
                0..=3 => {
                    mask.on(number);
                    set.insert(number);
                }
                4 if step % 50 == 0 => {
                    mask.clear_below(number);
                    set.retain(|&other| other >= number);
                }
                _ => {
                    mask.off(number);
                    set.remove(&number);
                }
            }
            assert_eq!(mask.get(number + 1), set.contains(&(number + 1)));
            assert_eq!(mask.first(), set.first().copied());
            if step % 100 == 0 {
                assert_eq!(mask.len() as usize, set.len());
                assert!(all(&mask).into_iter().eq(set.iter().copied()));
            }
        }
    }

    #[test]
    fn has_no_number_beyond_its_ends() {
        let mut mask = BitMask::default();
        assert_eq!((mask.first(), mask.after(5), mask.get(0)), (None, None, false));
        mask.on(u32::MAX);
        mask.on(u32::MAX - 40);
        assert_eq!(all(&mask), [u32::MAX - 40, u32::MAX]);
        assert!(!mask.get(0) && !mask.get(u32::MAX - 100));
        mask.off(1);
        mask.clear_below(u32::MAX);
        assert_eq!(all(&mask), [u32::MAX]);
        mask.off(u32::MAX);
        mask.clear_below(3);
        assert_eq!(all(&mask), []);
    }
}
