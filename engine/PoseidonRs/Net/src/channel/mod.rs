//! Packets between two computers: acknowledging, sending again, order and speed.
//! `Network/Legacy` in C++.
//!
//! A [`Peer`] is one UDP port. It has a broadcast channel, which takes messages from anywhere, and
//! a channel for each computer on the other side. Two threads run it: [`Peer::listen`] and
//! [`Peer::send_all`].
//!
//! # Threads
//!
//! One lock holds a peer with all its channels, and nobody waits, calls an [`Owner`] or reaches
//! C++ ([`Udp`], [`Clock`]) while holding it.
//!
//! The owner is called by the two threads, in the middle of what they do, and may use the peer
//! then. It would be simpler if the threads left everything in a queue for the game to pick up.
//! But the sessions answer from the thread that listens: a player who asks to join gets the
//! channel and the answer before the next packet is read, and the game may be loading a mission
//! for seconds meanwhile. An answer that waits for the game would go out at another time and
//! acknowledge other messages. So whoever wants a queue makes one in [`Owner::received`].
//!
//! What follows from this, as in C++:
//!
//! - A guaranteed message counts as delivered after the owner has returned. Only then those come
//!   that waited for it.
//! - A report about a message comes after it has been sent, and before the channel is checked. The
//!   owner may close the channel there, which is how players are thrown out.
//! - Closing a peer reports everything that was not sent, and then waits for both threads. So this
//!   must not be done in a call to the owner, nor holding a lock that the owner takes. The same
//!   lock must not be held for [`Peer::cancel_all`]: both first let the report come about the
//!   message that is being sent.
//!
//! Unlike in C++, the lock is free while a packet is handed to the network. A channel that is
//! closed at that time still sends this one packet; so it does in C++, where closing one channel
//! does not wait for the threads either.
//!
//! # Left out
//!
//! - `NetPool` and `PeerChannelFactory`: lists of what the sessions know anyway. Opening the port
//!   belongs to C++, see [`Udp`].
//! - `NetNegotiator` and `RandomJames`: nothing uses them.
//! - `getLocalAddress`, `getLocalName` and `getHostAddress` only ask the operating system.
//! - Logging, which is compiled only with `NET_LOG`; and `NET_ERROR`, which writes to the log when
//!   the sessions make a mistake, such as sending a message before the one that it comes after.
//!
//! More in [`message`] and `link.rs`.

mod bit_mask;
mod link;
pub mod message;
mod params;
mod peer;
mod slot_map;

pub use link::{Bandwidth, Latency, Queue, Statistics};
pub use message::{flags, Outgoing, Progress, Received, Report, Status};
pub use params::{Grow, Params};
pub use peer::{Peer, Shared};

/// The address and port of a computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(C)]
pub struct Address {
    /// 127.0.0.1 is 0x7f000001.
    pub ip: u32,
    pub port: u16,
}

impl Address {
    /// `INADDR_BROADCAST`: everyone in this network.
    pub const EVERYONE: u32 = u32::MAX;

    /// `sockaddrKey`
    fn key(self) -> u64 {
        u64::from(self.ip) | u64::from(self.port) << 32
    }
}

/// A channel of a [`Peer`]. Numbers are never used again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct ChannelId(pub u32);

impl ChannelId {
    /// Gets messages from computers without a channel, and those with
    /// [`flags::TO_BROADCAST`]. Messages sent here need [`Outgoing::to`].
    pub const BROADCAST: Self = Self(0);
}

/// A UDP port, already open.
pub trait Udp: Send + Sync {
    /// Waits at most [`Peer::PAUSE_MS`] for a packet. Returns its size, and who sent it.
    fn receive(&self, buffer: &mut [u8]) -> Option<(usize, Address)>;

    /// Returns whether it worked, as far as is known here.
    fn send(&self, to: Address, packet: &[u8]) -> bool;

    /// Waits until the threads with [`Peer::send_all`] and [`Peer::listen`] are over, in this
    /// order, and closes the port. Called once.
    fn finish(&self);
}

pub trait Clock: Send + Sync {
    /// In microseconds, from any start.
    fn now(&self) -> u64;

    fn sleep(&self, milliseconds: u32);
}

/// Who gets the messages. Called by the threads of the peer, and by who closes something.
pub trait Owner: Sync {
    fn received(&self, channel: ChannelId, message: Received);

    /// For messages with a [`Outgoing::tag`]: it was sent for the first time or failed, its time
    /// is over, or it was cancelled.
    fn sent(&self, channel: ChannelId, report: Report);
}
