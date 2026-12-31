//! `RateLimit.hpp`: how many answers to requests for the description of a game go out.

/// Fills with `rate` tokens a second, up to `burst`. Each answer takes one.
#[derive(Clone, Debug)]
pub struct TokenBucket {
    tokens: f64,
    rate: f64,
    burst: f64,
    last: u32,
    started: bool,
}

impl TokenBucket {
    pub fn new(rate: f64, burst: f64) -> Self {
        Self { tokens: burst, rate, burst, last: 0, started: false }
    }

    /// `now` in milliseconds, which may start again from 0.
    pub fn try_take(&mut self, now: u32) -> bool {
        if !self.started {
            self.started = true;
            self.last = now;
            self.tokens = self.burst;
        }
        let elapsed = now.wrapping_sub(self.last);
        self.last = now;
        self.tokens += f64::from(elapsed) / 1000.0 * self.rate;
        if self.tokens > self.burst {
            self.tokens = self.burst;
        }
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TokenBucket;

    #[test]
    fn burst_then_rate() {
        let mut bucket = TokenBucket::new(50.0, 100.0);
        assert_eq!((0..150).filter(|_| bucket.try_take(1000)).count(), 100);
        assert!(!bucket.try_take(1000));
        // 20 ms make one more.
        assert!(bucket.try_take(1020));
        assert!(!bucket.try_take(1020));
        // The clock starts again from 0.
        assert!(bucket.try_take(1020u32.wrapping_add(u32::MAX - 1000).wrapping_add(41)));
    }
}
