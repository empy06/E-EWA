//! Finding games on the network: `NetSessionEnum` in `NetTransportNetEnum.cpp` and `enumReceive`
//! in `NetTransportNet.cpp`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::channel::{flags, Address, ChannelId, Outgoing, Peer, Received};

use super::packets::{
    magic_and, SessionPacket, ENUM_REQUEST, ENUM_RESPONSE, SESSION_PACKET, SESSION_PACKET_2,
    SESSION_PACKET_3,
};
use super::{decode_url_address, format_ip, Host, NUM_PORTS_TO_TRY, PORT_INTERVAL};

pub const MAX_SESSIONS: usize = 16;
pub const MAX_ENUM_AGE: u32 = 15_000;
pub const MIN_ENUM_RETRY: u32 = 4_000;

/// A host passed to [`Browser::start_enum_hosts`].
#[derive(Clone, Debug)]
pub struct RemoteHost {
    pub ip: Vec<u8>,
    pub port: i32,
}

/// Information returned by [`Browser::get_sessions`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionInfo {
    pub guid: Vec<u8>,
    pub name: Vec<u8>,
    pub last_time: u32,
    pub password: bool,
    pub actual_version: i32,
    pub required_version: i32,
    pub game_state: i32,
    pub mission: Vec<u8>,
    pub num_players: i32,
    pub max_players: i32,
    pub ping: u32,
    pub mods: Vec<u8>,
    pub version_tag: Vec<u8>,
    pub equal_mod_required: bool,
}

#[derive(Clone, Debug)]
struct SessionEntry {
    packet: SessionPacket,
    address: Vec<u8>,
    ip: u32,
    port: u16,
    last_time: u32,
    ping_time: u32,
}

/// `NetSessionEnum`.
pub struct Browser {
    sessions: Mutex<Vec<SessionEntry>>,
    running: AtomicBool,
    magic_app: Mutex<i32>,
}

impl Default for Browser {
    fn default() -> Self {
        Self::new()
    }
}

impl Browser {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(Vec::new()),
            running: AtomicBool::new(false),
            magic_app: Mutex::new(0),
        }
    }

    pub fn init(&self, magic: i32) {
        *self.magic_app.lock().unwrap_or_else(|e| e.into_inner()) = magic;
    }

    pub fn done(&self) {
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        self.stop_enum_hosts();
        sessions.clear();
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn stop_enum_hosts(&self) {
        self.running.store(false, Ordering::Relaxed);
    }

    pub fn n_sessions(&self) -> i32 {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).len() as i32
    }

    fn needs_request(&self, ip: u32, port: u16, host: &dyn Host) -> bool {
        let sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let port_u = u32::from(port);
        for src in sessions.iter() {
            let src_port = u32::from(src.port);
            if src.ip == ip
                && src_port >= port_u
                && src_port < port_u + NUM_PORTS_TO_TRY * PORT_INTERVAL
                && (src_port - port_u) % PORT_INTERVAL == 0
            {
                let now = (host.now_us() / 1000) as u32;
                return now.wrapping_sub(src.last_time) >= MIN_ENUM_RETRY;
            }
        }
        true
    }

    fn send_request(&self, peer: &Peer, ip: u32, port: u16) {
        let magic_app = *self.magic_app.lock().unwrap_or_else(|e| e.into_inner());
        let payload = magic_and(ENUM_REQUEST, magic_app);
        for i in 0..NUM_PORTS_TO_TRY {
            let target_port = port.wrapping_add((i * PORT_INTERVAL) as u16);
            peer.send(
                ChannelId::BROADCAST,
                &Outgoing {
                    flags: flags::TO_BROADCAST | flags::MAGIC,
                    data: &payload,
                    to: Address { ip, port: target_port },
                    in_order: false,
                    urgent: false,
                    timeout: 0,
                    tag: None,
                },
            );
        }
    }

    pub fn start_enum_hosts(
        &self,
        peer: &Peer,
        host: &dyn Host,
        ip: &[u8],
        port: i32,
        hosts: &[RemoteHost],
    ) -> bool {
        self.running.store(true, Ordering::Relaxed);
        let mut anything = false;
        if ip.is_empty() {
            if let Some(addr) = host.host_address(None, port as u16) {
                if self.needs_request(addr.ip, port as u16, host) {
                    self.send_request(peer, addr.ip, port as u16);
                    anything = true;
                }
            }
            if let Some(addr) = host.local_address(port as u16) {
                if self.needs_request(addr.ip, port as u16, host) {
                    self.send_request(peer, addr.ip, port as u16);
                    anything = true;
                }
            }
        } else {
            let (ipaddr, p) = decode_url_address(ip, port);
            if let Some(addr) = host.host_address(Some(&ipaddr), p as u16) {
                if self.needs_request(addr.ip, p as u16, host) {
                    self.send_request(peer, addr.ip, p as u16);
                    anything = true;
                }
            }
        }
        for remote in hosts {
            if !self.is_running() {
                break;
            }
            let (ipaddr, p) = decode_url_address(&remote.ip, remote.port);
            if let Some(addr) = host.host_address(Some(&ipaddr), p as u16) {
                if self.needs_request(addr.ip, p as u16, host) {
                    self.send_request(peer, addr.ip, p as u16);
                    anything = true;
                }
            }
        }
        anything
    }

    pub fn get_sessions(&self, host: &dyn Host) -> Vec<SessionInfo> {
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let now_ms = (host.now_us() / 1000) as u32;
        sessions.retain(|desc| now_ms.wrapping_sub(desc.last_time) <= MAX_ENUM_AGE);
        let tick = host.tick_ms();
        sessions
            .iter()
            .map(|src| SessionInfo {
                guid: src.address.clone(),
                name: src.packet.name.clone(),
                last_time: tick.wrapping_sub(now_ms.wrapping_sub(src.last_time)),
                password: src.packet.password != 0,
                actual_version: src.packet.actual_version,
                required_version: src.packet.required_version,
                game_state: src.packet.game_state,
                mission: src.packet.mission.clone(),
                num_players: src.packet.players,
                max_players: src.packet.max_players,
                ping: src.ping_time,
                mods: src.packet.mods.clone(),
                version_tag: src.packet.version_tag.clone(),
                equal_mod_required: (src.packet.equal_mod_required & 1) != 0,
            })
            .collect()
    }

    /// Handles `enumReceive` for a broadcast packet arriving on the client peer.
    /// In C++, `enumReceive` runs whenever the browser is running OR a client exists.
    pub fn receive(&self, peer: &Peer, host: &dyn Host, has_client: bool, msg: &Received) {
        if (!self.is_running() && !has_client)
            || msg.data.len() < 4
            || (msg.flags & flags::MAGIC) == 0
        {
            return;
        }
        let magic = super::packets::u32_at(&msg.data, 0);
        if magic != ENUM_RESPONSE {
            return;
        }
        let len = msg.data.len();
        if len != SESSION_PACKET_2 && len != SESSION_PACKET_3 && len != SESSION_PACKET {
            return;
        }
        let Some(packet) = SessionPacket::read(&msg.data) else {
            return;
        };
        let ip = msg.from.ip;
        let port = msg.from.port;
        let req_time = peer.time_of(ChannelId::BROADCAST, packet.request).unwrap_or(0);
        let ping_time =
            if req_time != 0 { (msg.time.wrapping_sub(req_time) / 1000) as u32 } else { 0 };
        let now_ms = (host.now_us() / 1000) as u32;

        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let found = sessions.iter().position(|e| e.ip == ip && e.port == port);
        let idx = match found {
            Some(i) => i,
            None => {
                if sessions.len() >= MAX_SESSIONS {
                    return;
                }
                let mut address = format_ip(ip);
                address.extend_from_slice(format!(":{port}").as_bytes());
                sessions.push(SessionEntry {
                    packet: packet.clone(),
                    address,
                    ip,
                    port,
                    last_time: now_ms,
                    ping_time,
                });
                sessions.len() - 1
            }
        };
        let desc = &mut sessions[idx];
        desc.packet = packet;
        desc.last_time = now_ms;
        desc.ping_time =
            (3u32.wrapping_mul(desc.ping_time).wrapping_add(ping_time).wrapping_add(2)) >> 2;
    }
}
