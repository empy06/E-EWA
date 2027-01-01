//! Merging of split messages, the sorted inbox of received messages, and formatting of statistics
//! as `NetTransportNet.cpp` does them.

use std::collections::HashMap;

use poseidon_net_channel_types::{
    flags, Address, Bandwidth, ChannelId, Latency, Queue, Statistics,
};

mod poseidon_net_channel_types {
    pub use crate::channel::{flags, Address, Bandwidth, ChannelId, Latency, Queue, Statistics};
}

/// `MsgHeader` is 24 bytes (`channel::message::HEADER`), so the longest message a header can
/// describe is `0xffff - 24` (65511 bytes).
pub const MAX_MERGED_LENGTH: usize = 0xffff - 24;
/// Many more than the longest message has with the smallest packets that are of use.
pub const MAX_MERGED_PARTS: usize = 4096;
/// `NetTransportReliableFragmentPayload`.
pub const RELIABLE_FRAGMENT_PAYLOAD: usize = 512;

/// `sockaddrKey`: IP in low 32 bits, port in high 32 bits.
pub fn addr_key(addr: Address) -> u64 {
    u64::from(addr.ip) | (u64::from(addr.port) << 32)
}

/// A message handed from a peer's listener thread to a client or server.
#[derive(Clone, Debug)]
pub struct UserMessage {
    pub channel: ChannelId,
    pub serial: u32,
    pub data: Vec<u8>,
}

/// A raw magic message (everything after the 4-byte magic word).
#[derive(Clone, Debug)]
pub struct RawMagicMessage {
    pub from: i32,
    pub magic: i32,
    pub data: Vec<u8>,
}

/// A send completion report waiting for the game loop.
#[derive(Clone, Copy, Debug)]
pub struct SentReport {
    pub id: u32,
    pub was_sent: bool,
}

/// A part that has arrived, waiting for the closing part.
struct Part {
    data: Vec<u8>,
}

/// The parts of a message that was split by the sender, until the last one arrives.
/// Matches `MessageParts` in `NetTransportNet.cpp`.
#[derive(Default)]
pub struct MessageParts {
    parts: Vec<Part>,
    length: usize,
    dropping: bool,
}

impl MessageParts {
    /// Takes the next part. Returns the merged bytes when `closing` is true and the message is
    /// valid; otherwise `None`.
    pub fn add(&mut self, data: &[u8], closing: bool) -> Option<Vec<u8>> {
        if self.dropping {
            self.dropping = !closing;
            return None;
        }
        if closing && self.parts.is_empty() {
            return None;
        }
        if self.length + data.len() > MAX_MERGED_LENGTH || self.parts.len() >= MAX_MERGED_PARTS {
            self.clear();
            self.dropping = !closing;
            return None;
        }
        self.length += data.len();
        self.parts.push(Part { data: data.to_vec() });
        if !closing {
            return None;
        }
        let mut whole = Vec::with_capacity(self.length);
        for part in self.parts.drain(..) {
            whole.extend_from_slice(&part.data);
        }
        self.clear();
        Some(whole)
    }

    pub fn clear(&mut self) {
        self.parts.clear();
        self.length = 0;
        self.dropping = false;
    }

    #[cfg(test)]
    pub fn length(&self) -> usize {
        self.length
    }
}

/// Per-address fragment assembly state (`ChannelSupport`).
#[derive(Default)]
pub struct ChannelSupport {
    pub id: i32,
    pub parts: MessageParts,
    pub urgent_parts: MessageParts,
}

impl ChannelSupport {
    pub fn new(id: i32) -> Self {
        Self { id, parts: MessageParts::default(), urgent_parts: MessageParts::default() }
    }

    pub fn add(&mut self, msg_flags: u16, data: &[u8]) -> Option<Vec<u8>> {
        let closing = msg_flags & flags::CLOSING != 0;
        if msg_flags & flags::URGENT != 0 {
            self.urgent_parts.add(data, closing)
        } else {
            self.parts.add(data, closing)
        }
    }
}

/// Server-side `m_support` map keyed by `addr_key(distant)`.
#[derive(Default)]
pub struct SupportMap {
    map: HashMap<u64, ChannelSupport>,
}

impl SupportMap {
    pub fn insert(&mut self, addr: Address, id: i32) {
        self.map.insert(addr_key(addr), ChannelSupport::new(id));
    }

    pub fn get_mut(&mut self, addr: Address) -> Option<&mut ChannelSupport> {
        self.map.get_mut(&addr_key(addr))
    }

    pub fn remove(&mut self, addr: Address) {
        self.map.remove(&addr_key(addr));
    }

    pub fn move_entry(&mut self, from: Address, to: Address) {
        let before = addr_key(from);
        let after = addr_key(to);
        if before == after {
            return;
        }
        if let Some(sup) = self.map.remove(&before) {
            self.map.insert(after, sup);
        }
    }
}

/// Sorted list of received user messages, matching `insertReceived` in `NetTransportNet.cpp`:
/// - if `serial < head.serial`, insert at 0;
/// - otherwise walk while `next.serial < serial`, and insert after `ptr`.
#[derive(Default)]
pub struct ReceivedQueue {
    items: Vec<UserMessage>,
}

impl ReceivedQueue {
    pub fn insert(&mut self, msg: UserMessage) {
        if self.items.is_empty() {
            self.items.push(msg);
            return;
        }
        if msg.serial < self.items[0].serial {
            self.items.insert(0, msg);
            return;
        }
        let mut pos = 1;
        while pos < self.items.len() && self.items[pos].serial < msg.serial {
            pos += 1;
        }
        self.items.insert(pos, msg);
    }

    pub fn drain(&mut self) -> Vec<UserMessage> {
        std::mem::take(&mut self.items)
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// Per-channel message sequence numbers for user sends and completions.
#[derive(Clone, Copy, Debug)]
pub struct MsgEntry {
    pub channel: ChannelId,
    pub serial: u32,
}

/// Matches `GetStatistics()` formatting in `NetTransportNet.cpp`.
/// Note: C++ `snprintf` has `%%%%`, which outputs literal `%%`.
pub fn format_statistics(
    latency: Latency,
    bandwidth: Bandwidth,
    queue: Queue,
    stat: Statistics,
) -> String {
    let latency_ave = (latency.average / 1000) as i32;
    let latency_act = latency.last / 1000;
    let latency_min = latency.best / 1000;
    let throughput_ave = bandwidth.output as i32;
    let kbps = throughput_ave < (9 << 17);
    let bw_val = if kbps {
        (throughput_ave.wrapping_add(64)) >> 7
    } else {
        (throughput_ave.wrapping_add(65536)) >> 17
    };
    let unit = if kbps { 'K' } else { 'M' };
    let grow_c = |g: i32| char::from(g.wrapping_add(b'c' as i32) as u8);
    let lost_pct = if stat.ack_total != 0 {
        f64::from(stat.ack_lost) * 100.0 / f64::from(stat.ack_total)
    } else {
        0.0
    };
    format!(
        "ping{latency_ave:4}ms({latency_act:4},{latency_min:4}) BW{}{}{}{bw_val:5}{unit}b({:4},{:4},{:4}) lost{lost_pct:4.1}%%({:3}) queue{:4}B({:4}) ackWait{:3}({:3.1},{:3.1})",
        grow_c(bandwidth.grow),
        grow_c(bandwidth.grow_ping),
        grow_c(bandwidth.grow_lost),
        bandwidth.acknowledged.wrapping_add(64) >> 7,
        bandwidth.good.wrapping_add(64) >> 7,
        bandwidth.sent.wrapping_add(64) >> 7,
        stat.ack_lost,
        queue.bytes as i32,
        queue.vim_bytes as i32,
        stat.waiting,
        1e-6 * f64::from(stat.average_age),
        1e-6 * f64::from(stat.max_age),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_parts_merge_and_cap() {
        let mut parts = MessageParts::default();
        assert_eq!(parts.add(b"orph", true), None);
        assert_eq!(parts.add(b"ab", false), None);
        assert_eq!(parts.add(b"cde", true), Some(b"abcde".to_vec()));
        assert_eq!(parts.length(), 0);

        // Over MAX_MERGED_LENGTH drops up to closing part, then accepts the next message.
        let big = vec![b'x'; MAX_MERGED_LENGTH];
        assert_eq!(parts.add(&big, false), None);
        assert_eq!(parts.add(b"y", false), None); // triggers drop
        assert_eq!(parts.add(b"z", false), None); // still dropping
        assert_eq!(parts.add(b"end", true), None); // closing dropped
        assert_eq!(parts.add(b"ok", false), None);
        assert_eq!(parts.add(b"!", true), Some(b"ok!".to_vec()));
    }

    #[test]
    fn message_parts_cap_count() {
        let mut parts = MessageParts::default();
        for _ in 0..MAX_MERGED_PARTS {
            assert_eq!(parts.add(b"a", false), None);
        }
        // MAX_PARTS + 1 drops up to closing.
        assert_eq!(parts.add(b"b", true), None);
        assert_eq!(parts.add(b"c", true), None);
    }

    #[test]
    fn received_queue_matches_cpp_order() {
        let mut q = ReceivedQueue::default();
        for (serial, tag) in [(5, b"a"), (3, b"b"), (5, b"c"), (4, b"d"), (3, b"e")] {
            q.insert(UserMessage { channel: ChannelId(1), serial, data: tag.to_vec() });
        }
        let tags: Vec<&[u8]> = q
            .drain()
            .into_iter()
            .map(|m| {
                // leak is avoided below
                match m.data.as_slice() {
                    b"a" => &b"a"[..],
                    b"b" => &b"b"[..],
                    b"c" => &b"c"[..],
                    b"d" => &b"d"[..],
                    _ => &b"e"[..],
                }
            })
            .collect();
        // Insertion trace matching C++:
        // [5a]
        // [3b, 5a]
        // [3b, 5a, 5c] -> wait: s=5, head=3 (<5), walks while next<5: next=5a (not <5), inserts after 3b -> [3b, 5c, 5a]
        // [3b, 4d, 5c, 5a]
        // [3b, 3e, 4d, 5c, 5a]
        assert_eq!(tags, vec![&b"b"[..], &b"e"[..], &b"d"[..], &b"c"[..], &b"a"[..]]);
    }
}
