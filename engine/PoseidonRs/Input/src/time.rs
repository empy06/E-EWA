//! `UITime` of `Foundation/Time/Time.hpp`: milliseconds since the start, not stopped by a pause.

#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct UiTime(pub i32);

impl UiTime {
    pub const MIN: Self = Self(-i32::MAX);

    /// DIVERGENCE: the sum wraps where it overflows a C++ `int`.
    pub fn after(self, seconds: f32) -> Self {
        Self(self.0.wrapping_add(to_large_int(1e3 * seconds)))
    }

    /// See [`after`](Self::after).
    pub fn before(self, seconds: f32) -> Self {
        Self(self.0.wrapping_sub(to_large_int(1e3 * seconds)))
    }
}

/// `toLargeInt`: to the nearest number, to the even one if there are two.
fn to_large_int(value: f32) -> i32 {
    value.round_ties_even() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_become_milliseconds() {
        assert_eq!(UiTime(100).after(0.333), UiTime(433));
        assert_eq!(UiTime(100).before(0.1), UiTime(0));
        assert_eq!(UiTime(0).after(0.0005), UiTime(0));
        assert_eq!(UiTime(0).after(0.0015), UiTime(2));
        assert_eq!(UiTime(i32::MAX).after(0.001), UiTime(i32::MIN));
    }
}
