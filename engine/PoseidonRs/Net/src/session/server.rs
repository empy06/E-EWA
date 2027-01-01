//! Server side of a session: `NetServer`, `ctrlReceive`, `serverReceive`,
//! `destroyPlayerCallback` and `serverSendComplete` in `NetTransportNet.cpp`.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use poseidon_core::text;

use crate::channel::{flags, Address, ChannelId, Outgoing, Owner, Peer, Received, Report};

use super::client::VersionInfo;
use super::inbox::{
    format_statistics, RawMagicMessage, ReceivedQueue, SentReport, SupportMap, UserMessage,
    RELIABLE_FRAGMENT_PAYLOAD,
};
use super::packets::{
    ack_player, i32_at, same_ignoring_case, text_at, u32_at, CreatePlayerRequest, SessionPacket,
    CREATE_PLAYER, CREATE_PLAYER_PACKET, DESTROY_PLAYER, ENUM_REQUEST, ENUM_RESPONSE,
    RECONNECT_PLAYER, RECONNECT_PLAYER_PACKET, SESSION_PACKET, TERMINATE_SESSION,
};
use super::players::PlayerMap;
use super::rate_limit::TokenBucket;
use super::{
    format_ip, Host, CR_ERROR, CR_OK, CR_PASSWORD, CR_SESSION_FULL, CR_VERSION, DESTROY_WAIT,
    NMF_GUARANTEED, NMF_HIGH_PRIORITY, NTR_DISCONNECTED, RECONNECT_SILENCE, SEND_TIMEOUT,
    UNIQUE_TO_TRY,
};

/// Tag values at or above this identify `MAGIC_TERMINATE_SESSION` callbacks carrying a player id
/// in the low 32 bits.
pub const DESTROY_TAG_BASE: u64 = 1 << 48;

/// Information about a newly-connected player delivered by `ProcessPlayers`.
#[derive(Clone, Debug)]
pub struct CreatePlayerInfo {
    pub player: i32,
    pub bot_client: bool,
    pub name: Vec<u8>,
    pub mods: Vec<u8>,
    pub version_tag: Vec<u8>,
}

/// Information about a removed player delivered by `ProcessPlayers`.
#[derive(Clone, Debug)]
pub struct DeletePlayerInfo {
    pub player: i32,
}

struct ServerUsr {
    password: Vec<u8>,
    session: SessionPacket,
    session_port: u16,
    session_name: Vec<u8>,
    users: PlayerMap<ChannelId>,
    bot_id: i32,
    create_players: Vec<CreatePlayerInfo>,
    delete_players: Vec<DeletePlayerInfo>,
    voice_gone: Vec<i32>,
    magic_app: i32,
    enum_reply_bucket: TokenBucket,
    raw_magic_serial: u32,
}

struct ServerRcv {
    received: ReceivedQueue,
    raw_magic: Vec<RawMagicMessage>,
    support: SupportMap,
}

/// `NetServer`. Lock order: `usr` may enter `rcv`, never the other way round. `snd` is a leaf.
pub struct Server {
    usr: Mutex<ServerUsr>,
    rcv: Mutex<ServerRcv>,
    snd: Mutex<Vec<SentReport>>,
    next_msg_id: Arc<AtomicU32>,
}

impl Server {
    pub fn new(session_port: u16) -> Self {
        Self::new_with_counter(session_port, Arc::new(AtomicU32::new(1)))
    }

    pub fn new_with_counter(session_port: u16, next_msg_id: Arc<AtomicU32>) -> Self {
        Self {
            usr: Mutex::new(ServerUsr {
                password: Vec::new(),
                session: SessionPacket::default(),
                session_port,
                session_name: Vec::new(),
                users: PlayerMap::default(),
                bot_id: 0,
                create_players: Vec::new(),
                delete_players: Vec::new(),
                voice_gone: Vec::new(),
                magic_app: 0,
                enum_reply_bucket: TokenBucket::new(50.0, 100.0),
                raw_magic_serial: 0x7100_0000,
            }),
            rcv: Mutex::new(ServerRcv {
                received: ReceivedQueue::default(),
                raw_magic: Vec::new(),
                support: SupportMap::default(),
            }),
            snd: Mutex::new(Vec::new()),
            next_msg_id,
        }
    }

    pub fn session_port(&self) -> u16 {
        self.usr.lock().unwrap_or_else(|e| e.into_inner()).session_port
    }

    pub fn session_name(&self) -> Vec<u8> {
        self.usr.lock().unwrap_or_else(|e| e.into_inner()).session_name.clone()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn init(
        &self,
        host: &dyn Host,
        password: &[u8],
        hostname: &[u8],
        max_players: i32,
        session_name_init: &[u8],
        session_name_format: &[u8],
        player_name: &[u8],
        version: &VersionInfo,
        equal_mod_required: bool,
        magic: i32,
    ) -> bool {
        let mut usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        if usr.session_port == 0 {
            return false;
        }
        usr.password = text::until_nul(password).to_vec();
        usr.magic_app = magic;
        usr.session.actual_version = version.version_actual;
        usr.session.required_version = version.version_required;
        usr.session.equal_mod_required = i16::from(equal_mod_required);
        usr.session.max_players = max_players;
        usr.session.players = 0;
        usr.session.password = i16::from(!usr.password.is_empty());
        usr.session.port = usr.session_port as i16;

        let local_name = if hostname.is_empty() {
            host.local_name().unwrap_or_default()
        } else {
            text::until_nul(hostname).to_vec()
        };
        let buf = if !local_name.is_empty() {
            let player = text::until_nul(player_name);
            if !player.is_empty() {
                format_two_strings(session_name_format, player, &local_name)
            } else {
                truncate_nul(&local_name, 511)
            }
        } else {
            truncate_nul(session_name_init, 511)
        };
        usr.session.name = truncate_nul(&buf, 255);
        usr.session_name = buf;
        usr.session.mods = truncate_nul(&version.mods, 79);
        usr.session.version_tag = truncate_nul(&version.version_tag, 23);
        usr.session.mission.clear();
        usr.session.game_state = 0;
        true
    }

    /// Sends `MAGIC_TERMINATE_SESSION` to every connected player. Caller should sleep
    /// `DESTRUCT_WAIT` afterward without holding any lock.
    pub fn terminate_all(&self, peer: &Peer) {
        let targets: Vec<(i32, ChannelId)> = {
            let usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
            usr.users.iter().map(|(id, &ch)| (id, ch)).collect()
        };
        for (player, ch) in targets {
            send_terminate(peer, ch, player, NTR_DISCONNECTED);
        }
    }

    pub fn send_msg(&self, peer: &Peer, to: i32, data: &[u8], msg_flags: u32) -> (bool, u32) {
        if data.is_empty() {
            return (false, 0);
        }
        let vim = (msg_flags & NMF_GUARANTEED) != 0;
        let urgent = (msg_flags & NMF_HIGH_PRIORITY) != 0;
        let max_message = peer.max_message_data() as usize;
        let max_part = max_message.min(RELIABLE_FRAGMENT_PAYLOAD);
        if (!vim || to == 0) && data.len() > max_message {
            return (false, 0);
        }
        let fl = (if vim { flags::VIM } else { 0 }) | (if urgent { flags::URGENT } else { 0 });

        let usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        if to == 0 {
            let channels: Vec<ChannelId> = usr.users.iter().map(|(_, &ch)| ch).collect();
            let mut last_id = 0;
            for ch in channels {
                let id = self.next_msg_id.fetch_add(1, Ordering::Relaxed).max(1);
                last_id = id;
                peer.send(
                    ch,
                    &Outgoing {
                        flags: fl,
                        data,
                        to: Address::default(),
                        in_order: fl != 0,
                        urgent,
                        timeout: if fl != 0 { 0 } else { SEND_TIMEOUT },
                        tag: if fl != 0 { None } else { Some(u64::from(id)) },
                    },
                );
            }
            return (true, last_id);
        }

        let Some(&ch) = usr.users.get(to) else {
            return (false, 0);
        };
        let id = self.next_msg_id.fetch_add(1, Ordering::Relaxed).max(1);
        drop(usr);

        if data.len() > max_part {
            let mut offset = 0;
            while offset < data.len() {
                let chunk = (data.len() - offset).min(max_part);
                let closing = offset + chunk == data.len();
                let part_flags = fl | flags::PART | if closing { flags::CLOSING } else { 0 };
                peer.send(
                    ch,
                    &Outgoing {
                        flags: part_flags,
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
                ch,
                &Outgoing {
                    flags: fl,
                    data,
                    to: Address::default(),
                    in_order: fl != 0,
                    urgent,
                    timeout: if fl != 0 { 0 } else { SEND_TIMEOUT },
                    tag: if fl != 0 { None } else { Some(u64::from(id)) },
                },
            );
        }
        (true, id)
    }

    pub fn send_raw_magic(&self, peer: &Peer, to: i32, magic: i32, data: &[u8]) -> bool {
        let mut usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        let Some(&ch) = usr.users.get(to) else {
            return false;
        };
        let total = 4 + data.len();
        if total > peer.max_message_data() as usize {
            return false;
        }
        let mut payload = Vec::with_capacity(total);
        payload.extend_from_slice(&(magic as u32).to_le_bytes());
        payload.extend_from_slice(data);
        usr.raw_magic_serial = usr.raw_magic_serial.wrapping_add(1);
        drop(usr);
        peer.send(
            ch,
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

    pub fn get_send_queue_info(&self, peer: &Peer, to: i32) -> (i32, i32, i32, i32) {
        let usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        let Some(&ch) = usr.users.get(to) else {
            return (0, 0, 0, 0);
        };
        match peer.queue(ch) {
            Some(q) => {
                (q.messages as i32, q.bytes as i32, q.vim_messages as i32, q.vim_bytes as i32)
            }
            None => (0, 0, 0, 0),
        }
    }

    pub fn get_connection_info(
        &self,
        peer: &Peer,
        owner: &dyn Owner,
        to: i32,
    ) -> Option<(i32, i32)> {
        let mut usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        let &ch = usr.users.get(to)?;
        let latency_ms = (peer.latency(ch)?.average / 1000) as i32;
        let throughput_bps = peer.bandwidth(ch)?.output as i32;
        let dropped = to != usr.bot_id && peer.is_dropped(ch) == Some(true);
        let close_ch =
            if dropped { self.finish_destroy_player_locked(&mut usr, peer, to) } else { None };
        drop(usr);
        if let Some(closed) = close_ch {
            peer.close_channel(closed, owner);
        }
        Some((latency_ms, throughput_bps))
    }

    pub fn get_last_msg_age_reliable(&self, peer: &Peer, host: &dyn Host, player: i32) -> f32 {
        let usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        let Some(&ch) = usr.users.get(player) else {
            return 1.0;
        };
        let last = peer.last_arrival(ch).unwrap_or(0);
        let now = host.now_us();
        if now < last {
            0.0
        } else {
            1e-6_f32 * ((now - last) as u32) as f32
        }
    }

    pub fn update_session_description(&self, state: i32, mission: &[u8]) {
        let mut usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        usr.session.game_state = state;
        usr.session.mission = truncate_nul(mission, 39);
    }

    pub fn get_url(&self, host: &dyn Host) -> Option<Vec<u8>> {
        let port = self.session_port();
        let local = host.local_address(port)?;
        let mut out = format_ip(local.ip);
        out.extend_from_slice(format!(":{port}").as_bytes());
        Some(out)
    }

    pub fn kick_off(&self, peer: &Peer, player: i32, reason: i32) {
        let ch = {
            let usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
            usr.users.get(player).copied()
        };
        if let Some(ch) = ch {
            send_terminate(peer, ch, player, reason);
        }
    }

    pub fn get_player_host_ip(&self, peer: &Peer, player: i32) -> Option<Vec<u8>> {
        let ch = {
            let usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
            usr.users.get(player).copied()
        }?;
        let addr = peer.address(ch)?;
        Some(format_ip(addr.ip))
    }

    pub fn get_statistics(&self, peer: &Peer, player: i32) -> String {
        let usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        let Some(&ch) = usr.users.get(player) else {
            return format!("Unknown player ID = {player}");
        };
        let (Some(lat), Some(bw), Some(q), Some(stat)) =
            (peer.latency(ch), peer.bandwidth(ch), peer.queue(ch), peer.statistics(ch))
        else {
            return format!("Unknown player ID = {player}");
        };
        format_statistics(lat, bw, q, stat)
    }

    /// Resolves queued user messages to `(player_id, data)`. Messages whose channel no longer maps
    /// to a player are dropped, matching C++.
    pub fn drain_user_messages(&self) -> Vec<(i32, Vec<u8>)> {
        let msgs: Vec<UserMessage> =
            self.rcv.lock().unwrap_or_else(|e| e.into_inner()).received.drain();
        let mut out = Vec::with_capacity(msgs.len());
        for msg in msgs {
            let player = self.channel_to_player(msg.channel);
            if player >= 0 {
                out.push((player, msg.data));
            }
        }
        out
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
        let mut out = std::mem::take(&mut *snd);
        out.reverse(); // C++ prepends to linked list (LIFO)
        out
    }

    pub fn remove_send_complete(&self) {
        self.snd.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// Drains deleted players, created players, and voice cleanup ids (`_voiceGone`).
    pub fn drain_players(&self) -> (Vec<DeletePlayerInfo>, Vec<CreatePlayerInfo>, Vec<i32>) {
        let mut usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        let deleted = std::mem::take(&mut usr.delete_players);
        usr.session.players -= deleted.len() as i32;
        if usr.session.players < 0 {
            usr.session.players = 0;
        }
        let created = std::mem::take(&mut usr.create_players);
        usr.session.players += created.len() as i32;
        let voice_gone = std::mem::take(&mut usr.voice_gone);
        (deleted, created, voice_gone)
    }

    pub fn remove_players(&self) {
        let mut usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        usr.create_players.clear();
        usr.delete_players.clear();
    }

    fn channel_to_player_locked(usr: &ServerUsr, ch: ChannelId) -> i32 {
        for (id, &uch) in usr.users.iter() {
            if uch == ch {
                return id;
            }
        }
        -1
    }

    fn channel_to_player(&self, ch: ChannelId) -> i32 {
        let usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
        Self::channel_to_player_locked(&usr, ch)
    }

    fn finish_destroy_player_locked(
        &self,
        usr: &mut ServerUsr,
        peer: &Peer,
        player: i32,
    ) -> Option<ChannelId> {
        let ch = usr.users.remove(player)?;
        usr.voice_gone.push(player);
        let daddr = peer.address(ch).unwrap_or_default();
        self.rcv.lock().unwrap_or_else(|e| e.into_inner()).support.remove(daddr);
        if let Some(pos) = usr.create_players.iter().position(|p| p.player == player) {
            usr.create_players.remove(pos);
            return Some(ch);
        }
        usr.delete_players.push(DeletePlayerInfo { player });
        Some(ch)
    }

    pub fn finish_destroy_player(&self, peer: &Peer, owner: &dyn Owner, player: i32) {
        let closed = {
            let mut usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
            self.finish_destroy_player_locked(&mut usr, peer, player)
        };
        if let Some(ch) = closed {
            peer.close_channel(ch, owner);
        }
    }

    /// Handles `serverReceive` for packets on a player channel.
    pub fn receive(&self, peer: &Arc<Peer>, owner: &dyn Owner, ch: ChannelId, msg: &Received) {
        if msg.data.is_empty() {
            return;
        }
        if msg.flags & flags::MAGIC != 0 {
            if msg.data.len() < 4 {
                return;
            }
            let magic = u32_at(&msg.data, 0);
            if magic == DESTROY_PLAYER {
                let closed = {
                    let mut usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
                    let player = Self::channel_to_player_locked(&usr, ch);
                    if player >= 0 {
                        self.finish_destroy_player_locked(&mut usr, peer, player)
                    } else {
                        None
                    }
                };
                if let Some(closed_ch) = closed {
                    peer.close_channel(closed_ch, owner);
                }
            } else {
                let player = self.channel_to_player(ch);
                if player >= 0 {
                    let mut rcv = self.rcv.lock().unwrap_or_else(|e| e.into_inner());
                    rcv.raw_magic.push(RawMagicMessage {
                        from: player,
                        magic: magic as i32,
                        data: msg.data[4..].to_vec(),
                    });
                }
            }
            return;
        }

        let mut rcv = self.rcv.lock().unwrap_or_else(|e| e.into_inner());
        let data = if msg.flags & flags::PART != 0 {
            let Some(sup) = rcv.support.get_mut(msg.from) else {
                return;
            };
            let Some(whole) = sup.add(msg.flags, &msg.data) else {
                return;
            };
            whole
        } else {
            msg.data.to_vec()
        };
        rcv.received.insert(UserMessage { channel: ch, serial: msg.serial, data });
    }

    /// Handles `ctrlReceive` for packets on the server's broadcast channel.
    pub fn ctrl_receive(
        &self,
        peer: &Arc<Peer>,
        owner: &dyn Owner,
        host: &dyn Host,
        msg: &Received,
    ) {
        if msg.data.len() < 4 || (msg.flags & flags::MAGIC) == 0 {
            return;
        }
        let magic = u32_at(&msg.data, 0);
        match magic {
            ENUM_REQUEST => {
                if msg.data.len() != 8 {
                    return;
                }
                let app = i32_at(&msg.data, 4);
                let reply = {
                    let mut usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
                    if app == usr.magic_app && usr.enum_reply_bucket.try_take(host.tick_ms()) {
                        usr.session.magic = ENUM_RESPONSE;
                        usr.session.request = msg.serial;
                        usr.session.players = usr.users.len() as i32 - 1;
                        Some(usr.session.bytes())
                    } else {
                        None
                    }
                };
                if let Some(bytes) = reply {
                    peer.send(
                        ChannelId::BROADCAST,
                        &Outgoing {
                            flags: flags::TO_BROADCAST | flags::MAGIC,
                            data: &bytes,
                            to: msg.from,
                            in_order: false,
                            urgent: true,
                            timeout: 0,
                            tag: None,
                        },
                    );
                }
            }
            CREATE_PLAYER => {
                if msg.data.len() != CREATE_PLAYER_PACKET {
                    return;
                }
                let req = CreatePlayerRequest(&msg.data);
                let mut usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
                if req.application() != usr.magic_app {
                    return;
                }
                let mut result = evaluate_create_player(&usr.session, &usr.password, &req);
                let mut player = 0;
                let mut created_ch: Option<ChannelId> = None;

                if result == CR_OK {
                    if let Some(existing) = peer.find_channel(msg.from) {
                        let mut p = req.unique_id();
                        let p_end = p.wrapping_sub(UNIQUE_TO_TRY);
                        let mut dup = false;
                        loop {
                            if usr.users.get(p) == Some(&existing) {
                                dup = true;
                                break;
                            }
                            p = p.wrapping_sub(1);
                            if p == p_end {
                                break;
                            }
                        }
                        if dup {
                            return;
                        }
                        let old_player = Self::channel_to_player_locked(&usr, existing);
                        let closed = if old_player >= 0 {
                            self.finish_destroy_player_locked(&mut usr, peer, old_player)
                        } else {
                            None
                        };
                        drop(usr);
                        if let Some(ch) = closed {
                            peer.close_channel(ch, owner);
                        }
                        host.sleep_ms(DESTROY_WAIT);
                        usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
                    }

                    player = req.unique_id();
                    let p_end = player.wrapping_add(UNIQUE_TO_TRY);
                    while player != p_end && usr.users.get(player).is_some() {
                        player = player.wrapping_add(1);
                    }
                    if player == p_end
                        || (usr.session.max_players > 0
                            && usr.users.len().saturating_add(2) > usr.session.max_players as u32)
                    {
                        result = CR_SESSION_FULL;
                    } else if let Some(ch) = peer.create_channel(msg.from) {
                        usr.users.put(player, ch);
                        self.rcv
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .support
                            .insert(msg.from, player);
                        let bot = req.bot();
                        if bot {
                            usr.bot_id = player;
                        }
                        usr.create_players.push(CreatePlayerInfo {
                            player,
                            bot_client: bot,
                            name: req.name(),
                            mods: text_at(req.mods(), 0, 80),
                            version_tag: text_at(req.version_tag(), 0, 24),
                        });
                        created_ch = Some(ch);
                    } else {
                        result = CR_ERROR;
                    }
                }
                drop(usr);

                let ack = ack_player(result, player);
                if let Some(ch) = created_ch {
                    peer.send(
                        ch,
                        &Outgoing {
                            flags: flags::MAGIC | flags::VIM,
                            data: &ack,
                            to: Address::default(),
                            in_order: false,
                            urgent: true,
                            timeout: 0,
                            tag: None,
                        },
                    );
                    peer.check_channel(ch);
                } else {
                    peer.send(
                        ChannelId::BROADCAST,
                        &Outgoing {
                            flags: flags::MAGIC | flags::FROM_BROADCAST,
                            data: &ack,
                            to: msg.from,
                            in_order: false,
                            urgent: true,
                            timeout: 0,
                            tag: None,
                        },
                    );
                }
            }
            RECONNECT_PLAYER => {
                if msg.data.len() != RECONNECT_PLAYER_PACKET {
                    return;
                }
                let player_no = i32_at(&msg.data, 4);
                let mut result = CR_ERROR;
                let mut target_ch: Option<ChannelId> = None;
                {
                    let usr = self.usr.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(&ch) = usr.users.get(player_no) {
                        let there = peer.find_channel(msg.from);
                        let last = peer.last_arrival(ch).unwrap_or(0);
                        let silent = host.now_us() >= last.saturating_add(1000 * RECONNECT_SILENCE);
                        if there == Some(ch) || (there.is_none() && silent) {
                            let before = peer.address(ch).unwrap_or_default();
                            if peer.reconnect(ch, msg.from) {
                                result = CR_OK;
                                target_ch = Some(ch);
                                self.rcv
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .support
                                    .move_entry(before, msg.from);
                            }
                        }
                    }
                }
                let ack = ack_player(result, player_no);
                if let Some(ch) = target_ch {
                    peer.send(
                        ch,
                        &Outgoing {
                            flags: flags::MAGIC | flags::VIM,
                            data: &ack,
                            to: Address::default(),
                            in_order: false,
                            urgent: true,
                            timeout: 0,
                            tag: None,
                        },
                    );
                    peer.check_channel(ch);
                } else {
                    peer.send(
                        ChannelId::BROADCAST,
                        &Outgoing {
                            flags: flags::MAGIC | flags::FROM_BROADCAST,
                            data: &ack,
                            to: msg.from,
                            in_order: false,
                            urgent: true,
                            timeout: 0,
                            tag: None,
                        },
                    );
                }
            }
            _ => {}
        }
    }

    /// Handles `serverSendComplete` and `destroyPlayerCallback`.
    pub fn send_complete(&self, peer: &Peer, owner: &dyn Owner, report: Report) {
        if report.tag >= DESTROY_TAG_BASE {
            let player = (report.tag & 0xffff_ffff) as i32;
            self.finish_destroy_player(peer, owner, player);
        } else {
            let mut snd = self.snd.lock().unwrap_or_else(|e| e.into_inner());
            snd.push(SentReport { id: report.tag as u32, was_sent: report.progress.was_sent() });
        }
    }

    pub fn cancel_all_messages_in(peer: &Peer, owner: &dyn Owner) {
        peer.cancel_all(owner);
    }

    pub fn _keep_session_packet_size() -> usize {
        SESSION_PACKET
    }
}

fn send_terminate(peer: &Peer, ch: ChannelId, player: i32, reason: i32) {
    let mut magic = [0u8; 8];
    magic[..4].copy_from_slice(&TERMINATE_SESSION.to_le_bytes());
    magic[4..].copy_from_slice(&(reason as u32).to_le_bytes());
    let tag = DESTROY_TAG_BASE | u64::from(player as u32);
    peer.send(
        ch,
        &Outgoing {
            flags: flags::MAGIC,
            data: &magic,
            to: Address::default(),
            in_order: false,
            urgent: true,
            timeout: 0,
            tag: Some(tag),
        },
    );
}

fn evaluate_create_player(
    session: &SessionPacket,
    server_password: &[u8],
    req: &CreatePlayerRequest<'_>,
) -> i32 {
    let version_bad = req.actual_version() < session.required_version
        || session.actual_version < req.required_version()
        || ((session.equal_mod_required & 1) != 0
            && !same_ignoring_case(&session.mods, req.mods()))
        || !same_ignoring_case(&session.version_tag, req.version_tag());
    if version_bad {
        return CR_VERSION;
    }
    let req_pwd = text::until_nul(req.password());
    let srv_pwd = text::until_nul(server_password);
    if req_pwd != &srv_pwd[..srv_pwd.len().min(req.password().len())] {
        return CR_PASSWORD;
    }
    CR_OK
}

fn truncate_nul(bytes: &[u8], max_len: usize) -> Vec<u8> {
    let s = text::until_nul(bytes);
    s[..s.len().min(max_len)].to_vec()
}

/// Minimal `snprintf(buf, 512, fmt, a, b)` supporting `%s` and `%%`, matching `NetServer::Init`.
fn format_two_strings(fmt: &[u8], a: &[u8], b: &[u8]) -> Vec<u8> {
    let fmt = text::until_nul(fmt);
    let mut out = Vec::with_capacity(fmt.len() + a.len() + b.len());
    let mut arg_idx = 0;
    let mut i = 0;
    while i < fmt.len() && out.len() < 511 {
        if fmt[i] == b'%' && i + 1 < fmt.len() {
            match fmt[i + 1] {
                b's' => {
                    let arg = match arg_idx {
                        0 => a,
                        1 => b,
                        _ => &[],
                    };
                    arg_idx += 1;
                    let take = arg.len().min(511 - out.len());
                    out.extend_from_slice(&arg[..take]);
                    i += 2;
                    continue;
                }
                b'%' => {
                    out.push(b'%');
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(fmt[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_session_name_two_strings() {
        assert_eq!(
            format_two_strings(b"%s on %s", b"Player", b"The %s server"),
            b"Player on The %s server"
        );
    }

    #[test]
    fn evaluate_checks_version_mod_tag_and_password() {
        let session = SessionPacket {
            actual_version: 200,
            required_version: 196,
            mods: b"@one".to_vec(),
            equal_mod_required: 1,
            version_tag: b"tag".to_vec(),
            ..Default::default()
        };
        let make = |act, req, mods: &[u8], tag: &[u8], pwd: &[u8]| {
            super::super::packets::CreatePlayerPacket {
                actual_version: act,
                required_version: req,
                mods: mods.to_vec(),
                version_tag: tag.to_vec(),
                password: pwd.to_vec(),
                ..Default::default()
            }
            .bytes()
        };
        let ok = make(200, 196, b"@ONE", b"TAG", b"secret");
        assert_eq!(evaluate_create_player(&session, b"secret", &CreatePlayerRequest(&ok)), CR_OK);
        let bad_pwd = make(200, 196, b"@one", b"tag", b"wrong");
        assert_eq!(
            evaluate_create_player(&session, b"secret", &CreatePlayerRequest(&bad_pwd)),
            CR_PASSWORD
        );
        let bad_ver = make(190, 196, b"@one", b"tag", b"secret");
        assert_eq!(
            evaluate_create_player(&session, b"secret", &CreatePlayerRequest(&bad_ver)),
            CR_VERSION
        );
        let bad_mod = make(200, 196, b"@two", b"tag", b"secret");
        assert_eq!(
            evaluate_create_player(&session, b"secret", &CreatePlayerRequest(&bad_mod)),
            CR_VERSION
        );
    }
}
