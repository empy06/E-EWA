//! Client side of a session: `NetClient`, `clientReceive` and `clientSendComplete` in
//! `NetTransportNet.cpp`.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::channel::{flags, Address, ChannelId, Outgoing, Params, Peer, Received, Report};

use super::inbox::{
    format_statistics, MessageParts, RawMagicMessage, ReceivedQueue, SentReport, UserMessage,
    RELIABLE_FRAGMENT_PAYLOAD,
};
use super::packets::{
    u32_at, CreatePlayerPacket, ACK_PLAYER, ACK_PLAYER_PACKET, DESTROY_PLAYER, RECONNECT_PLAYER,
    TERMINATE_SESSION,
};
use super::{
    decode_url_address, Host, ACK_PLAYER_TIMEOUT, CREATE_PLAYER_RESEND, CR_ERROR, CR_NONE,
    DESTRUCT_WAIT, NET_CHECK_WAIT, NMF_GUARANTEED, NMF_HIGH_PRIORITY, NTR_DISCONNECTED, NTR_OTHER,
    NTR_TIMEOUT, SEND_TIMEOUT, UNIQUE_TO_TRY,
};

/// Version information passed to [`Client::init`].
#[derive(Clone, Debug, Default)]
pub struct VersionInfo {
    pub version_actual: i32,
    pub version_required: i32,
    pub mods: Vec<u8>,
    pub version_tag: Vec<u8>,
}

struct ClientRcv {
    received: ReceivedQueue,
    raw_magic: Vec<RawMagicMessage>,
    parts: MessageParts,
    urgent_parts: MessageParts,
}

struct ClientSnd {
    peer: Option<Arc<Peer>>,
    channel: Option<ChannelId>,
    ack_player: i32,
    player_no: i32,
    am_i_bot: bool,
    session_terminated: bool,
    why_terminated: i32,
    sent: Vec<SentReport>,
    raw_magic_serial: u32,
    magic_app: i32,
}

/// `NetClient`.
pub struct Client {
    rcv: Mutex<ClientRcv>,
    snd: Mutex<ClientSnd>,
    next_msg_id: Arc<AtomicU32>,
    last_msg_reported: AtomicU64,
    terminated_flag: AtomicBool,
    accepted_voice_player: AtomicI32,
    has_accepted_voice_player: AtomicBool,
}

impl Client {
    pub fn new(host: &dyn Host) -> Self {
        Self::new_with_counter(host, Arc::new(AtomicU32::new(1)))
    }

    pub fn new_with_counter(host: &dyn Host, next_msg_id: Arc<AtomicU32>) -> Self {
        Self {
            rcv: Mutex::new(ClientRcv {
                received: ReceivedQueue::default(),
                raw_magic: Vec::new(),
                parts: MessageParts::default(),
                urgent_parts: MessageParts::default(),
            }),
            snd: Mutex::new(ClientSnd {
                peer: None,
                channel: None,
                ack_player: CR_NONE,
                player_no: 0,
                am_i_bot: false,
                session_terminated: false,
                why_terminated: NTR_OTHER,
                sent: Vec::new(),
                raw_magic_serial: 0x7000_0000,
                magic_app: 0,
            }),
            next_msg_id,
            last_msg_reported: AtomicU64::new(host.now_us()),
            terminated_flag: AtomicBool::new(false),
            accepted_voice_player: AtomicI32::new(0),
            has_accepted_voice_player: AtomicBool::new(false),
        }
    }

    pub fn player_no(&self) -> i32 {
        self.snd.lock().unwrap_or_else(|e| e.into_inner()).player_no
    }

    /// Returns and clears a newly-accepted player id from `MAGIC_ACK_PLAYER`, so the C++ shell can
    /// update the VoN client sender id outside Rust locks.
    pub fn take_accepted_voice_player(&self) -> Option<i32> {
        if self.has_accepted_voice_player.swap(false, Ordering::AcqRel) {
            Some(self.accepted_voice_player.load(Ordering::Acquire))
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn init(
        &self,
        peer: Arc<Peer>,
        host: &dyn Host,
        address: &[u8],
        password: &[u8],
        bot_client: bool,
        port: &mut i32,
        player: &[u8],
        version: &VersionInfo,
        magic: i32,
    ) -> i32 {
        let mut snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        if snd.channel.is_some() {
            return CR_ERROR;
        }
        snd.magic_app = magic;
        let addr_buf;
        let addr_slice = if address.is_empty() {
            addr_buf = format!("127.0.0.1:{}", *port).into_bytes();
            &addr_buf[..]
        } else {
            address
        };
        let (ip, mut p) = decode_url_address(addr_slice, *port);
        let Some(daddr) = host.host_address(Some(&ip), p as u16) else {
            *port = p;
            return CR_ERROR;
        };
        p = i32::from(daddr.port);
        *port = p;

        snd.session_terminated = false;
        self.terminated_flag.store(false, Ordering::Release);
        snd.why_terminated = NTR_OTHER;

        let Some(channel) = peer.create_channel(daddr) else {
            return CR_ERROR;
        };
        snd.peer = Some(peer.clone());
        snd.channel = Some(channel);
        snd.am_i_bot = bot_client;

        let now_us = host.now_us();
        let packet = CreatePlayerPacket {
            application: magic,
            name: player.to_vec(),
            password: password.to_vec(),
            mods: version.mods.clone(),
            actual_version: version.version_actual,
            required_version: version.version_required,
            bot: i16::from(bot_client),
            unique_id: ((now_us & 0x7fff_ffff) as i32).wrapping_add(UNIQUE_TO_TRY),
            version_tag: version.version_tag.clone(),
        }
        .bytes();

        snd.ack_player = CR_NONE;

        let mut now = host.now_us();
        let mut next = now;
        let timeout = now.wrapping_add(1000 * ACK_PLAYER_TIMEOUT);
        loop {
            if now >= next {
                peer.send(
                    channel,
                    &Outgoing {
                        flags: flags::TO_BROADCAST | flags::MAGIC,
                        data: &packet,
                        to: Address::default(),
                        in_order: false,
                        urgent: true,
                        timeout: 0,
                        tag: None,
                    },
                );
                next = now.wrapping_add(1000 * CREATE_PLAYER_RESEND);
            }
            drop(snd);
            host.sleep_ms(NET_CHECK_WAIT);
            snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
            now = host.now_us();
            if snd.ack_player != CR_NONE || now >= timeout {
                break;
            }
        }

        let ack = snd.ack_player;
        if ack != CR_NONE {
            peer.check_channel(channel);
            if let Some(distant) = peer.address(channel) {
                *port = i32::from(distant.port);
            }
        }
        if ack == CR_NONE {
            CR_ERROR
        } else {
            ack
        }
    }

    pub fn re_init(&self, host: &dyn Host) -> i32 {
        let mut snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        let (Some(peer), Some(channel)) = (snd.peer.clone(), snd.channel) else {
            return CR_ERROR;
        };
        let packet = super::packets::magic_and(RECONNECT_PLAYER, snd.player_no);
        snd.ack_player = CR_NONE;

        let mut now = host.now_us();
        let mut next = now;
        let timeout = now.wrapping_add(1000 * ACK_PLAYER_TIMEOUT);
        loop {
            if now >= next {
                peer.send(
                    channel,
                    &Outgoing {
                        flags: flags::TO_BROADCAST | flags::MAGIC,
                        data: &packet,
                        to: Address::default(),
                        in_order: false,
                        urgent: true,
                        timeout: 0,
                        tag: None,
                    },
                );
                next = now.wrapping_add(1000 * CREATE_PLAYER_RESEND);
            }
            drop(snd);
            host.sleep_ms(NET_CHECK_WAIT);
            snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
            now = host.now_us();
            if snd.ack_player != CR_NONE || now >= timeout {
                break;
            }
        }

        let ack = snd.ack_player;
        if ack != CR_NONE {
            peer.check_channel(channel);
        }
        if ack == CR_NONE {
            CR_ERROR
        } else {
            ack
        }
    }

    /// Sends a goodbye packet if still connected, sleeps `DESTRUCT_WAIT`, and closes the channel.
    pub fn close(&self, host: &dyn Host) {
        let mut snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        if !snd.session_terminated {
            snd.session_terminated = true;
            self.terminated_flag.store(true, Ordering::Release);
            snd.why_terminated = NTR_DISCONNECTED;
            if let (Some(peer), Some(channel)) = (snd.peer.clone(), snd.channel) {
                let magic = DESTROY_PLAYER.to_le_bytes();
                peer.send(
                    channel,
                    &Outgoing {
                        flags: flags::MAGIC,
                        data: &magic,
                        to: Address::default(),
                        in_order: false,
                        urgent: true,
                        timeout: 0,
                        tag: None,
                    },
                );
                drop(snd);
                host.sleep_ms(DESTRUCT_WAIT);
                snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
            }
        }
        let peer_and_ch = snd.peer.take().zip(snd.channel.take());
        snd.sent.clear();
        drop(snd);
        self.remove_user_messages();
        if let Some((peer, channel)) = peer_and_ch {
            peer.close_channel(channel, &super::NoOwner);
        }
    }

    pub fn send_msg(&self, data: &[u8], msg_flags: u32) -> (bool, u32) {
        let vim = (msg_flags & NMF_GUARANTEED) != 0;
        let urgent = (msg_flags & NMF_HIGH_PRIORITY) != 0;
        let snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        let (Some(peer), Some(channel)) = (snd.peer.clone(), snd.channel) else {
            return (false, 0);
        };
        if data.is_empty() {
            return (false, 0);
        }
        let max_message = peer.max_message_data() as usize;
        let max_part = max_message.min(RELIABLE_FRAGMENT_PAYLOAD);
        if !vim && data.len() > max_message {
            return (false, 0);
        }
        let id = self.next_msg_id.fetch_add(1, Ordering::Relaxed).max(1);
        drop(snd);

        if vim {
            let base_flags = flags::VIM | if urgent { flags::URGENT } else { 0 };
            if data.len() > max_part {
                let mut offset = 0;
                while offset < data.len() {
                    let chunk = (data.len() - offset).min(max_part);
                    let closing = offset + chunk == data.len();
                    let fl = base_flags | flags::PART | if closing { flags::CLOSING } else { 0 };
                    peer.send(
                        channel,
                        &Outgoing {
                            flags: fl,
                            data: &data[offset..offset + chunk],
                            to: Address::default(),
                            in_order: true,
                            urgent,
                            timeout: 0,
                            tag: None,
                        },
                    );
                    offset += chunk;
                }
            } else {
                peer.send(
                    channel,
                    &Outgoing {
                        flags: base_flags,
                        data,
                        to: Address::default(),
                        in_order: true,
                        urgent,
                        timeout: 0,
                        tag: None,
                    },
                );
            }
        } else {
            peer.send(
                channel,
                &Outgoing {
                    flags: 0,
                    data,
                    to: Address::default(),
                    in_order: false,
                    urgent: false,
                    timeout: SEND_TIMEOUT,
                    tag: Some(u64::from(id)),
                },
            );
        }
        (true, id)
    }

    pub fn send_raw_magic(&self, magic: i32, data: &[u8]) -> bool {
        let mut snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        let (Some(peer), Some(channel)) = (snd.peer.clone(), snd.channel) else {
            return false;
        };
        let total = 4 + data.len();
        if total > peer.max_message_data() as usize {
            return false;
        }
        let mut payload = Vec::with_capacity(total);
        payload.extend_from_slice(&(magic as u32).to_le_bytes());
        payload.extend_from_slice(data);
        snd.raw_magic_serial = snd.raw_magic_serial.wrapping_add(1);
        drop(snd);
        peer.send(
            channel,
            &Outgoing {
                flags: flags::MAGIC,
                data: &payload,
                to: Address::default(),
                in_order: false,
                urgent: false,
                timeout: 0,
                tag: None,
            },
        );
        true
    }

    pub fn get_connection_info(&self) -> Option<(i32, i32)> {
        let snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        let (peer, channel) = (snd.peer.as_ref()?, snd.channel?);
        let latency_ms = (peer.latency(channel)?.average / 1000) as i32;
        let throughput_bps = peer.bandwidth(channel)?.output as i32;
        Some((latency_ms, throughput_bps))
    }

    pub fn set_network_params(&self, shared: &crate::channel::Shared, params: Params) {
        shared.set_params(params);
    }

    pub fn get_last_msg_age(&self, host: &dyn Host) -> f32 {
        let snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        let Some((peer, channel)) = snd.peer.as_ref().zip(snd.channel) else {
            return 1.0;
        };
        let last = peer.last_arrival(channel).unwrap_or(0);
        let now = host.now_us();
        if now < last {
            0.0
        } else {
            1e-6_f32 * ((now - last) as u32) as f32
        }
    }

    pub fn get_last_msg_age_reported(&self, host: &dyn Host) -> f32 {
        let last = self.last_msg_reported.load(Ordering::Relaxed);
        let now = host.now_us();
        1e-6_f32 * now.wrapping_sub(last) as f32
    }

    pub fn mark_last_msg_age_reported(&self, host: &dyn Host) {
        self.last_msg_reported.store(host.now_us(), Ordering::Relaxed);
    }

    pub fn is_session_terminated(&self) -> bool {
        let mut snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        let Some((peer, channel)) = snd.peer.as_ref().zip(snd.channel) else {
            return true;
        };
        if !snd.am_i_bot && peer.is_dropped(channel) == Some(true) {
            snd.session_terminated = true;
            self.terminated_flag.store(true, Ordering::Release);
            snd.why_terminated = NTR_TIMEOUT;
        }
        snd.session_terminated
    }

    pub fn why_session_terminated(&self) -> i32 {
        self.snd.lock().unwrap_or_else(|e| e.into_inner()).why_terminated
    }

    pub fn drain_user_messages(&self) -> Vec<UserMessage> {
        self.rcv.lock().unwrap_or_else(|e| e.into_inner()).received.drain()
    }

    pub fn drain_raw_magic(&self) -> Vec<RawMagicMessage> {
        let mut rcv = self.rcv.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut rcv.raw_magic)
    }

    pub fn remove_user_messages(&self) {
        let mut rcv = self.rcv.lock().unwrap_or_else(|e| e.into_inner());
        rcv.received.clear();
        rcv.raw_magic.clear();
    }

    pub fn drain_send_complete(&self) -> Vec<SentReport> {
        let mut snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = std::mem::take(&mut snd.sent);
        out.reverse(); // C++ prepends to linked list (LIFO)
        out
    }

    pub fn remove_send_complete(&self) {
        self.snd.lock().unwrap_or_else(|e| e.into_inner()).sent.clear();
    }

    pub fn get_statistics(&self) -> String {
        let snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        let Some((peer, channel)) = snd.peer.as_ref().zip(snd.channel) else {
            return "No NetChannel is connected to this NetClient".to_string();
        };
        let (Some(lat), Some(bw), Some(q), Some(stat)) = (
            peer.latency(channel),
            peer.bandwidth(channel),
            peer.queue(channel),
            peer.statistics(channel),
        ) else {
            return "No NetChannel is connected to this NetClient".to_string();
        };
        format_statistics(lat, bw, q, stat)
    }

    /// Handles `clientReceive`.
    pub fn receive(&self, channel: ChannelId, msg: &Received) {
        self.last_msg_reported.store(msg.time, Ordering::Relaxed);
        if msg.data.is_empty() {
            return;
        }
        if msg.flags & flags::MAGIC != 0 {
            if msg.data.len() < 4 {
                return;
            }
            let magic = u32_at(&msg.data, 0);
            match magic {
                ACK_PLAYER => {
                    if msg.data.len() == ACK_PLAYER_PACKET {
                        let result = u32_at(&msg.data, 4) as i32;
                        let player_no = u32_at(&msg.data, 8) as i32;
                        let mut snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
                        if snd.ack_player == CR_NONE {
                            snd.player_no = player_no;
                            snd.ack_player = result;
                            if result == super::CR_OK {
                                self.accepted_voice_player.store(player_no, Ordering::Release);
                                self.has_accepted_voice_player.store(true, Ordering::Release);
                            }
                        }
                    }
                }
                TERMINATE_SESSION => {
                    let reason =
                        if msg.data.len() >= 8 { u32_at(&msg.data, 4) as i32 } else { NTR_OTHER };
                    let mut snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
                    snd.session_terminated = true;
                    self.terminated_flag.store(true, Ordering::Release);
                    snd.why_terminated = reason;
                }
                _ => {
                    let mut rcv = self.rcv.lock().unwrap_or_else(|e| e.into_inner());
                    rcv.raw_magic.push(RawMagicMessage {
                        from: 0,
                        magic: magic as i32,
                        data: msg.data[4..].to_vec(),
                    });
                }
            }
            return;
        }

        let mut rcv = self.rcv.lock().unwrap_or_else(|e| e.into_inner());
        let data = if msg.flags & flags::PART != 0 {
            let closing = msg.flags & flags::CLOSING != 0;
            let parts =
                if msg.flags & flags::URGENT != 0 { &mut rcv.urgent_parts } else { &mut rcv.parts };
            match parts.add(&msg.data, closing) {
                Some(whole) => whole,
                None => return,
            }
        } else {
            msg.data.to_vec()
        };
        rcv.received.insert(UserMessage { channel, serial: msg.serial, data });
    }

    /// Handles `clientSendComplete`.
    pub fn send_complete(&self, report: Report) {
        if self.terminated_flag.load(Ordering::Acquire) {
            return;
        }
        let mut snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
        snd.sent.push(SentReport { id: report.tag as u32, was_sent: report.progress.was_sent() });
    }
}
