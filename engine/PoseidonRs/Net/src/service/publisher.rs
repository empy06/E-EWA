//! When a game server tells the master server about itself.

/// Milliseconds until the next message, or until the next attempt.
const INTERVAL: u64 = 30_000;
const RETRY: u64 = 5_000;

#[derive(Debug, Default)]
pub struct Publisher {
    /// The server as it is on the list; empty if it is not.
    published: Vec<u8>,
    next: u64,
}

impl Publisher {
    /// `TickMasterServerPublisher`: whether it is time for a message. True from the start.
    pub fn is_due(&self, now: u64) -> bool {
        now >= self.next
    }

    /// Whether the next message is a heartbeat, and not a registration.
    pub fn is_registered(&self) -> bool {
        !self.published.is_empty()
    }

    /// The id under which the server has to be taken off the list.
    pub fn published(&self) -> &[u8] {
        &self.published
    }

    /// A message was sent, at any time. `now`: when the answer was there.
    ///
    /// After a failure the server still counts as registered, if it was. So a master server that
    /// has forgotten it gets only heartbeats.
    pub fn sent(&mut self, server_id: &[u8], ok: bool, now: u64) {
        if ok {
            self.published = server_id.to_vec();
        }
        self.next = now.wrapping_add(if ok { INTERVAL } else { RETRY });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule() {
        let mut publisher = Publisher::default();
        assert!(publisher.is_due(0) && !publisher.is_registered());
        publisher.sent(b"a:1", false, 1000);
        assert!(!publisher.is_due(5999) && publisher.is_due(6000));
        assert!(!publisher.is_registered());
        publisher.sent(b"a:1", true, 6000);
        assert!(!publisher.is_due(35_999) && publisher.is_due(36_000));
        publisher.sent(b"b:1", false, 36_000);
        assert_eq!((publisher.published(), publisher.is_due(41_000)), (&b"a:1"[..], true));
    }
}
