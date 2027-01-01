//! Finding games, joining, passwords and versions, splitting of messages, leaving and kicking.
//! Replaces `NetTransportNet.cpp`, `NetTransportNetEnum.cpp`, `NetTransportNetDecls.hpp` and
//! `RateLimit.hpp`.
//!
//! Voice routing, targets and speakers stay in the C++ shell (`NetTransportNet.cpp`).

pub mod browser;
pub mod client;
pub mod inbox;
pub mod packets;
mod players;
pub mod rate_limit;
pub mod server;

use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};

use crate::channel::{Address, ChannelId, Clock, Owner, Peer, Received, Report, Shared, Udp};

pub use browser::{Browser, RemoteHost, SessionInfo};
pub use client::{Client, VersionInfo};
pub use inbox::{RawMagicMessage, SentReport, UserMessage};
pub use server::{CreatePlayerInfo, DeletePlayerInfo, Server};

pub const NUM_PORTS_TO_TRY: u32 = 15;
pub const PORT_INTERVAL: u32 = 12;
pub const UNIQUE_TO_TRY: i32 = 12;

pub const ACK_PLAYER_TIMEOUT: u64 = 8000;
pub const CREATE_PLAYER_RESEND: u64 = 2000;
pub const RECONNECT_SILENCE: u64 = 3000;
pub const NET_CHECK_WAIT: u32 = 100;
pub const DESTRUCT_WAIT: u32 = 500;
pub const DESTROY_WAIT: u32 = 100;
pub const SEND_TIMEOUT: u64 = 800_000;

/// `ConnectResult` from `NetTransport.hpp`.
pub const CR_NONE: i32 = -1;
pub const CR_OK: i32 = 0;
pub const CR_PASSWORD: i32 = 1;
pub const CR_VERSION: i32 = 2;
pub const CR_ERROR: i32 = 3;
pub const CR_SESSION_FULL: i32 = 4;

/// `NetMsgFlags` from `NetTransport.hpp`.
pub const NMF_GUARANTEED: u32 = 1;
pub const NMF_HIGH_PRIORITY: u32 = 2;

/// `NetTerminationReason` from `NetTransport.hpp`.
pub const NTR_TIMEOUT: i32 = 0;
pub const NTR_DISCONNECTED: i32 = 1;
pub const NTR_OTHER: i32 = 6;

/// Return value of [`Host::open_udp`].
pub type OpenedUdp = (u16, Box<dyn Udp>, Box<dyn Clock>);

/// Platform/OS services provided by C++ (clock, sleeping, address lookup, UDP port opening).
pub trait Host: Send + Sync {
    fn now_us(&self) -> u64;
    fn tick_ms(&self) -> u32;
    fn sleep_ms(&self, ms: u32);
    fn local_address(&self, port: u16) -> Option<Address>;
    fn local_name(&self) -> Option<Vec<u8>>;
    fn host_address(&self, ip: Option<&[u8]>, port: u16) -> Option<Address>;
    /// Opens a UDP port trying `ports` in order, returning `(bound_port, udp, clock)`.
    fn open_udp(&self, server: bool, ports: &[u16]) -> Option<OpenedUdp>;
    /// Starts the peer's listener and sender threads with the given callbacks.
    fn start_peer(&self, peer: Arc<Peer>, owner: Arc<dyn Owner>);
    /// Called after `peer.close()` / `peer.close_rest()` have returned and threads have joined.
    fn peer_closed(&self, _peer: &Peer) {}
    /// Discards any pending UDP handle opened before losing a peer-creation race.
    fn discard_pending_udp(&self) {}
}

/// No-op [`Owner`] used when closing channels whose owner is already torn down.
pub(crate) struct NoOwner;

impl Owner for NoOwner {
    fn received(&self, _channel: ChannelId, _message: Received) {}
    fn sent(&self, _channel: ChannelId, _report: Report) {}
}

/// `decodeURLAddress`: splits `"host:port"` at the last `':'`.
pub fn decode_url_address(address: &[u8], port: i32) -> (Vec<u8>, i32) {
    let address = poseidon_core::text::until_nul(address);
    match address.iter().rposition(|&b| b == b':') {
        Some(pos) => {
            let ip = address[..pos].to_vec();
            let parsed = parse_atoi(&address[pos + 1..]);
            (ip, parsed)
        }
        None => (address.to_vec(), port),
    }
}

/// C `atoi` on leading ASCII whitespace, optional sign, and digits.
fn parse_atoi(bytes: &[u8]) -> i32 {
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let neg = if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
        true
    } else if i < bytes.len() && bytes[i] == b'+' {
        i += 1;
        false
    } else {
        false
    };
    let mut acc: i64 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        acc = acc.saturating_mul(10).saturating_add(i64::from(bytes[i] - b'0'));
        i += 1;
    }
    if neg {
        (-acc) as i32
    } else {
        acc as i32
    }
}

/// Formats an IPv4 address (host order, 127.0.0.1 = 0x7f000001) as dotted decimal bytes.
pub fn format_ip(ip: u32) -> Vec<u8> {
    format!("{}.{}.{}.{}", (ip >> 24) & 0xff, (ip >> 16) & 0xff, (ip >> 8) & 0xff, ip & 0xff)
        .into_bytes()
}

struct PoolInner {
    client_peer: Option<Arc<Peer>>,
    server_peer: Option<(Arc<Peer>, u16)>,
    browser: Option<Arc<Browser>>,
    client: Option<Arc<Client>>,
    server: Option<Arc<Server>>,
}

/// Global-equivalent pool coordinating the client peer, server peer, browser, client, and server.
pub struct Pool {
    shared: Arc<Shared>,
    next_msg_id: Arc<AtomicU32>,
    inner: Mutex<PoolInner>,
}

struct ClientOwner {
    pool: Arc<Pool>,
    host: Arc<dyn Host>,
}

impl Owner for ClientOwner {
    fn received(&self, channel: ChannelId, message: Received) {
        let (peer, browser, client) = {
            let inner = self.pool.inner.lock().unwrap_or_else(|e| e.into_inner());
            (inner.client_peer.clone(), inner.browser.clone(), inner.client.clone())
        };
        if channel == ChannelId::BROADCAST {
            if let (Some(peer), Some(browser)) = (peer, browser) {
                browser.receive(&peer, self.host.as_ref(), client.is_some(), &message);
            }
        } else if let Some(client) = client {
            client.receive(channel, &message);
        }
    }

    fn sent(&self, _channel: ChannelId, report: Report) {
        let client = self.pool.inner.lock().unwrap_or_else(|e| e.into_inner()).client.clone();
        if let Some(client) = client {
            client.send_complete(report);
        }
    }
}

struct ServerOwner {
    pool: Arc<Pool>,
    host: Arc<dyn Host>,
}

impl Owner for ServerOwner {
    fn received(&self, channel: ChannelId, message: Received) {
        let (peer, server) = {
            let inner = self.pool.inner.lock().unwrap_or_else(|e| e.into_inner());
            (inner.server_peer.as_ref().map(|(p, _)| p.clone()), inner.server.clone())
        };
        let (Some(peer), Some(server)) = (peer, server) else {
            return;
        };
        if channel == ChannelId::BROADCAST {
            server.ctrl_receive(&peer, self, self.host.as_ref(), &message);
        } else {
            server.receive(&peer, self, channel, &message);
        }
    }

    fn sent(&self, _channel: ChannelId, report: Report) {
        let (peer, server) = {
            let inner = self.pool.inner.lock().unwrap_or_else(|e| e.into_inner());
            (inner.server_peer.as_ref().map(|(p, _)| p.clone()), inner.server.clone())
        };
        if let (Some(peer), Some(server)) = (peer, server) {
            server.send_complete(&peer, self, report);
        }
    }
}

impl Pool {
    pub fn new(shared: Arc<Shared>) -> Arc<Self> {
        Arc::new(Self {
            shared,
            next_msg_id: Arc::new(AtomicU32::new(1)),
            inner: Mutex::new(PoolInner {
                client_peer: None,
                server_peer: None,
                browser: None,
                client: None,
                server: None,
            }),
        })
    }

    pub fn next_msg_id_counter(&self) -> Arc<AtomicU32> {
        self.next_msg_id.clone()
    }

    pub fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    fn ensure_client_peer(
        self: &Arc<Self>,
        host: &Arc<dyn Host>,
        ports: &[u16],
    ) -> Option<Arc<Peer>> {
        let existing = self.inner.lock().unwrap_or_else(|e| e.into_inner()).client_peer.clone();
        if existing.is_some() {
            return existing;
        }
        let (_port, udp, clock) = host.open_udp(false, ports)?;
        let peer = Arc::new(Peer::new(self.shared.clone(), udp, clock));
        let owner: Arc<dyn Owner> =
            Arc::new(ClientOwner { pool: self.clone(), host: host.clone() });
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = inner.client_peer.clone() {
            drop(inner);
            host.discard_pending_udp();
            peer.close(owner.as_ref());
            peer.close_rest(owner.as_ref());
            return Some(p);
        }
        inner.client_peer = Some(peer.clone());
        drop(inner);
        host.start_peer(peer.clone(), owner);
        Some(peer)
    }

    fn ensure_server_peer(
        self: &Arc<Self>,
        host: &Arc<dyn Host>,
        ports: &[u16],
    ) -> Option<(Arc<Peer>, u16)> {
        let existing = self.inner.lock().unwrap_or_else(|e| e.into_inner()).server_peer.clone();
        if existing.is_some() {
            return existing;
        }
        let (port, udp, clock) = host.open_udp(true, ports)?;
        let peer = Arc::new(Peer::new(self.shared.clone(), udp, clock));
        let owner: Arc<dyn Owner> =
            Arc::new(ServerOwner { pool: self.clone(), host: host.clone() });
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = inner.server_peer.clone() {
            drop(inner);
            host.discard_pending_udp();
            peer.close(owner.as_ref());
            peer.close_rest(owner.as_ref());
            return Some(p);
        }
        inner.server_peer = Some((peer.clone(), port));
        drop(inner);
        host.start_peer(peer.clone(), owner);
        Some((peer, port))
    }

    pub fn set_browser(
        self: &Arc<Self>,
        host: &Arc<dyn Host>,
        browser: Option<Arc<Browser>>,
        ports: &[u16],
    ) {
        if browser.is_some() {
            let _ = self.ensure_client_peer(host, ports);
        }
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).browser = browser;
    }

    pub fn set_client(
        self: &Arc<Self>,
        host: &Arc<dyn Host>,
        client: Option<Arc<Client>>,
        ports: &[u16],
    ) {
        if client.is_some() {
            let _ = self.ensure_client_peer(host, ports);
        }
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).client = client;
    }

    pub fn open_server(
        self: &Arc<Self>,
        host: &Arc<dyn Host>,
        ports: &[u16],
    ) -> (Arc<Server>, u16) {
        let port = self.ensure_server_peer(host, ports).map(|(_, p)| p).unwrap_or(0);
        let server = Arc::new(Server::new_with_counter(port, self.next_msg_id.clone()));
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).server = Some(server.clone());
        (server, port)
    }

    pub fn clear_server(&self) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).server = None;
    }

    pub fn client_peer(&self) -> Option<Arc<Peer>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).client_peer.clone()
    }

    pub fn server_peer(&self) -> Option<Arc<Peer>> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .server_peer
            .as_ref()
            .map(|(p, _)| p.clone())
    }

    pub fn server_owner(self: &Arc<Self>, host: &Arc<dyn Host>) -> Arc<dyn Owner> {
        Arc::new(ServerOwner { pool: self.clone(), host: host.clone() })
    }

    /// Closes the server peer without holding the pool lock (`JoinServerPeerWithoutPoolLock`).
    pub fn close_server_peer(self: &Arc<Self>, host: &Arc<dyn Host>) {
        let peer = self.inner.lock().unwrap_or_else(|e| e.into_inner()).server_peer.take();
        if let Some((peer, _)) = peer {
            let owner = ServerOwner { pool: self.clone(), host: host.clone() };
            peer.close(&owner);
            peer.close_rest(&owner);
            host.peer_closed(&peer);
        }
    }

    /// If browser, client, and server are all gone, closes both peers without holding the pool lock.
    pub fn check_pool(self: &Arc<Self>, host: &Arc<dyn Host>) {
        let (client_peer, server_peer) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.browser.is_some() || inner.client.is_some() || inner.server.is_some() {
                return;
            }
            (inner.client_peer.take(), inner.server_peer.take())
        };
        if let Some(peer) = client_peer {
            let owner = ClientOwner { pool: self.clone(), host: host.clone() };
            peer.close(&owner);
            peer.close_rest(&owner);
            host.peer_closed(&peer);
        }
        if let Some((peer, _)) = server_peer {
            let owner = ServerOwner { pool: self.clone(), host: host.clone() };
            peer.close(&owner);
            peer.close_rest(&owner);
            host.peer_closed(&peer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_decode_and_ip_format() {
        assert_eq!(decode_url_address(b"10.0.0.1:2302", 999), (b"10.0.0.1".to_vec(), 2302));
        assert_eq!(decode_url_address(b"10.0.0.1", 2302), (b"10.0.0.1".to_vec(), 2302));
        assert_eq!(format_ip(0x0a00_0001), b"10.0.0.1");
        assert_eq!(format_ip(0x7f00_0001), b"127.0.0.1");
    }
}
