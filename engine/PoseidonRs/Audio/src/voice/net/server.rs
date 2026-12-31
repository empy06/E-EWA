//! `VoNServer`: hands the voice of each player on to those who hear it.

use std::collections::HashMap;

use super::{read_data_packet, sample, DataHeader, Notes};

/// Packets that are kept for a player who has no route yet: a second of speech.
const MAX_PENDING: usize = 50;

struct Route {
    chat: u8,
    targets: Vec<u32>,
    /// For the log.
    forwarded: u32,
}

/// Pending packets that a new route lets go, each to each of `targets`, packet after packet.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Flush {
    pub packets: Vec<Vec<u8>>,
    pub targets: Vec<u32>,
}

/// `VoNServer`. What C++ handed to its forwarder is returned.
#[derive(Default)]
pub struct Server {
    routes: HashMap<u32, Route>,
    /// Packets of players who have no route yet, which may come before it.
    pending: HashMap<u32, Vec<Vec<u8>>>,
    has_forwarder: bool,
    notes: Notes,
}

impl Server {
    /// Whether what is returned goes anywhere; C++ forwarded nothing without a forwarder.
    pub fn set_forwarder(&mut self, has_forwarder: bool) {
        self.has_forwarder = has_forwarder;
    }

    pub fn notes(&mut self) -> &mut Notes {
        &mut self.notes
    }

    /// `setRouting`: who hears `sender` on `chat`. No targets remove the route, so that packets
    /// are kept until the next one.
    pub fn set_routing(&mut self, sender: u32, chat: u8, targets: &[u32]) -> Flush {
        if targets.is_empty() {
            self.routes.remove(&sender);
            note!(self.notes, Debug, "VoN# srv route- sender={sender} ch={chat}");
            return Flush::default();
        }
        let route = Route { chat, targets: targets.to_vec(), forwarded: 0 };
        let list: Vec<String> = targets.iter().map(u32::to_string).collect();
        note!(
            self.notes,
            Debug,
            "VoN# srv route+ sender={sender} ch={chat} targets=[{}]",
            list.join(",")
        );
        let flush = self.flush_pending(sender, &route);
        self.routes.insert(sender, route);
        flush
    }

    /// `onDataPacket`: a packet as it came from `sender`, which the caller has checked to be the
    /// player in it. Returns to whom it goes.
    pub fn data_packet(&mut self, packet: &[u8]) -> Vec<u32> {
        let Some(header) = read_data_packet(packet) else {
            note!(self.notes, Warn, "VoN srv: invalid packet ({}B)", packet.len());
            return Vec::new();
        };
        let (sender, origin) = (header.channel, header.origin);
        let Some(route) = self.routes.get_mut(&sender) else {
            let pending = self.pending.entry(sender).or_default();
            if pending.len() < MAX_PENDING {
                pending.push(packet.to_vec());
                let count = pending.len();
                if count == 1 || count % 25 == 0 {
                    note!(
                        self.notes,
                        Debug,
                        "VoN# srv NO-ROUTE pend sender={sender} origin={origin} pending={count}"
                    );
                }
            } else {
                note!(
                    self.notes,
                    Warn,
                    "VoN# srv NO-ROUTE overflow-drop sender={sender} origin={origin} (cap {MAX_PENDING})"
                );
            }
            return Vec::new();
        };
        if route.chat != header.chat {
            note!(
                self.notes,
                Warn,
                "VoN# srv CH-DROP sender={sender} pktCh={} routeCh={} origin={origin}",
                header.chat,
                route.chat
            );
            return Vec::new();
        }
        route.forwarded = route.forwarded.wrapping_add(1);
        if sample(route.forwarded) {
            let (count, targets, hook) = (route.forwarded, route.targets.len(), self.has_forwarder);
            note!(
                self.notes,
                Trace,
                "VoN# srv fwd sender={sender} n={count} origin={origin} targets={targets} \
                 fwd-hook={hook}"
            );
        }
        targets(self.has_forwarder, sender, &route.targets)
    }

    /// `removePlayer`, when one leaves.
    pub fn remove_player(&mut self, channel: u32) {
        self.routes.remove(&channel);
        self.pending.remove(&channel);
        note!(self.notes, Debug, "VoN srv: removed player ch={channel}");
    }

    /// `flushPending`
    fn flush_pending(&mut self, sender: u32, route: &Route) -> Flush {
        let mut flush = Flush::default();
        match self.pending.get(&sender) {
            Some(pending) if !pending.is_empty() => {}
            _ => return flush,
        }
        let pending = self.pending.remove(&sender).unwrap_or_default();
        let mut dropped = 0;
        for packet in pending {
            // They were read before they were kept; this is shorter than in C++.
            let Some(header) = DataHeader::parse(&packet) else { continue };
            if !header.is_valid() || header.chat != route.chat {
                dropped += 1;
                continue;
            }
            flush.packets.push(packet);
        }
        let forwarded = flush.packets.len();
        note!(self.notes, Debug, "VoN# srv flush sender={sender} fwd={forwarded} chDrop={dropped}");
        flush.targets = targets(self.has_forwarder, sender, &route.targets);
        if flush.targets.is_empty() {
            flush.packets.clear();
        }
        flush
    }
}

/// Everyone but the sender, if there is a forwarder.
fn targets(has_forwarder: bool, sender: u32, targets: &[u32]) -> Vec<u32> {
    if !has_forwarder {
        return Vec::new();
    }
    targets.iter().copied().filter(|&target| target != sender).collect()
}
