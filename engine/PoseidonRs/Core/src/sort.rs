//! `Foundation::QSort` (`Foundation/Algorithms/Qsort.hpp`), all four variants of it.
//!
//! It is not stable, and callers depend on where it leaves equal elements, so no other sort can
//! take its place.

use std::cmp::Ordering;

/// Up to this many elements are sorted by selection.
const CUTOFF: usize = 8;

/// Sorts `items` and leaves equal ones in the same order as C++. `compare` need not be a
/// consistent order; the result is then the same nonsense as in C++.
pub fn qsort<T>(items: &mut [T], mut compare: impl FnMut(&T, &T) -> Ordering) {
    if items.len() < 2 {
        return;
    }
    // Parts still to sort, both ends included. The smaller part always goes first, so there are
    // never more than log2(len) of them.
    let mut later = vec![(0, items.len() - 1)];
    while let Some((mut lo, mut hi)) = later.pop() {
        while hi - lo + 1 > CUTOFF {
            let (left_end, right_start) = partition(items, lo, hi, &mut compare);
            let left = (lo + 1 < left_end).then(|| (lo, left_end - 1));
            let right = (right_start < hi).then_some((right_start, hi));
            let left_is_larger = left_end + right_start > hi + lo;
            let (larger, smaller) = if left_is_larger { (left, right) } else { (right, left) };
            later.extend(larger);
            let Some(next) = smaller.or_else(|| later.pop()) else { return };
            (lo, hi) = next;
        }
        short_sort(items, lo, hi, &mut compare);
    }
}

/// Moves the largest element to the end, again and again.
fn short_sort<T>(
    items: &mut [T],
    lo: usize,
    hi: usize,
    compare: &mut impl FnMut(&T, &T) -> Ordering,
) {
    for end in (lo + 1..=hi).rev() {
        let mut max = lo;
        for i in lo + 1..=end {
            if compare(&items[i], &items[max]).is_gt() {
                max = i;
            }
        }
        items.swap(max, end);
    }
}

/// Splits `lo..=hi` around its middle element. Returns where that ends up, and the start of the
/// part above it; everything in between equals it.
fn partition<T>(
    items: &mut [T],
    lo: usize,
    hi: usize,
    compare: &mut impl FnMut(&T, &T) -> Ordering,
) -> (usize, usize) {
    items.swap(lo + (hi - lo).div_ceil(2), lo);
    let mut up = lo;
    let mut down = hi + 1;
    loop {
        up += 1;
        while up <= hi && compare(&items[up], &items[lo]).is_le() {
            up += 1;
        }
        down -= 1;
        while down > lo && compare(&items[down], &items[lo]).is_ge() {
            down -= 1;
        }
        if down < up {
            items.swap(lo, down);
            return (down, up);
        }
        items.swap(up, down);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(count: usize, range: u64) -> Vec<(u64, usize)> {
        let mut state = 7u64;
        let next = |i| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            ((state >> 40) % range, i)
        };
        (0..count).map(next).collect()
    }

    #[test]
    fn sorts_and_keeps_every_element() {
        for count in [0, 1, 2, 7, 8, 9, 10, 100, 1000] {
            for range in [1, 3, 1_000_000] {
                let mut items = numbers(count, range);
                qsort(&mut items, |a, b| a.0.cmp(&b.0));
                assert!(items.windows(2).all(|pair| pair[0].0 <= pair[1].0));
                items.sort_unstable_by_key(|item| item.1);
                assert_eq!(items, numbers(count, range));
            }
        }
    }

    /// Written down from the C++ version.
    #[test]
    fn order_of_equal_elements() {
        let sorted = |count: usize| {
            let mut items: Vec<usize> = (0..count).collect();
            qsort(&mut items, |_, _| Ordering::Equal);
            items
        };
        assert_eq!(sorted(3), [1, 2, 0]);
        assert_eq!(sorted(8), [1, 2, 3, 4, 5, 6, 7, 0]);
        assert_eq!(sorted(9), [4, 1, 2, 3, 0, 5, 6, 7, 8]);
    }

    #[test]
    fn survives_an_inconsistent_order() {
        let mut items = numbers(500, 1_000_000);
        let mut calls = 0u32;
        qsort(&mut items, |_, _| {
            calls += 1;
            if calls % 3 == 0 {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        });
        assert_eq!(items.len(), 500);
    }
}
