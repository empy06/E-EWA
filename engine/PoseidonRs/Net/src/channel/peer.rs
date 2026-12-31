//! `Legacy/NetPeer`: a port with its channels, and the two threads.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};

use super::link::{
    Arrival, Bandwidth, Latency, Link, Moment, Prepared, Queue, Statistics, Waiting,
};
use super::message::{self, flags, Header, Message, Outgoing, Received, Report, Status};
use super::params::Params;
use super::slot_map::SlotMap;
use super::{Address, ChannelId, Clock, Owner, Udp};

/// Larger packets are cut off, and so not taken for whole.
const MAX_IN_DATA: usize = 1999;
/// So many rounds of the listening thread are between two checks of all channels.
const CHECK_ROUNDS: u32 = 400;
/// The same for the sending thread.
const TICK_ROUNDS: u32 = 40;
/// Threads that wait for the lock may have looked at the clock before the one that had it, but not
/// so many microseconds before. If it seems so, the clock was set back.
const CLOCK_SET_BACK: u64 = 1_000_000;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What all peers have in common, as it is static in C++: settings, and the numbers of messages.
pub struct Shared {
    params: Mutex<Params>,
    next_id: AtomicU32,
}

impl Default for Shared {
    fn default() -> Self {
        Self { params: Mutex::default(), next_id: AtomicU32::new(1) }
    }
}

impl Shared {
    pub fn params(&self) -> Params {
        *lock(&self.params)
    }

    pub fn set_params(&self, params: Params) {
        *lock(&self.params) = params;
    }
}

struct State {
    /// The broadcast channel is one of them.
    links: BTreeMap<ChannelId, Link>,
    by_address: SlotMap<ChannelId>,
    next_channel: u32,
    /// The latest time that anyone with the lock saw.
    now: u64,
    closed: bool,
    /// The thread that is sending a message now, until it has reported that.
    sender: Option<ThreadId>,
}

/// The lock, with the time.
struct Locked<'a> {
    state: MutexGuard<'a, State>,
    now: u64,
    params: Params,
    ids: &'a AtomicU32,
}

impl Locked<'_> {
    fn with<T>(
        &mut self,
        channel: ChannelId,
        run: impl FnOnce(&mut Link, &Moment) -> T,
    ) -> Option<T> {
        let at = Moment { now: self.now, par: &self.params, ids: self.ids };
        self.state.links.get_mut(&channel).map(|link| run(link, &at))
    }

    /// Those with an address, in their order.
    fn for_each(&mut self, mut run: impl FnMut(&mut Link, &Moment)) {
        let channels: Vec<_> = self.state.by_address.values().copied().collect();
        for channel in channels {
            self.with(channel, &mut run);
        }
    }

    /// Forgets the channel. Returns what was not sent.
    fn close(&mut self, channel: ChannelId) -> Vec<Report> {
        let Some(mut link) = self.state.links.remove(&channel) else { return Vec::new() };
        if !link.is_control() {
            // After a failed `reconnect` this is another channel, which then gets no more messages.
            self.state.by_address.remove(link.address.key());
        }
        link.cancel()
    }
}

pub struct Peer {
    shared: Arc<Shared>,
    udp: Box<dyn Udp>,
    clock: Box<dyn Clock>,
    listening: AtomicBool,
    sending: AtomicBool,
    state: Mutex<State>,
}

impl Peer {
    /// How long the threads wait if there is nothing to do.
    pub const PAUSE_MS: u32 = 5;

    /// The threads are up to the caller.
    pub fn new(shared: Arc<Shared>, udp: Box<dyn Udp>, clock: Box<dyn Clock>) -> Self {
        let (now, params) = (clock.now(), shared.params());
        let everyone = Address { ip: Address::EVERYONE, port: 0 };
        let at = Moment { now, par: &params, ids: &shared.next_id };
        let broadcast = Link::new(true, everyone, &at);
        let state = State {
            links: BTreeMap::from([(ChannelId::BROADCAST, broadcast)]),
            by_address: SlotMap::new(2, 0.5),
            next_channel: 1,
            now,
            closed: false,
            sender: None,
        };
        let (listening, sending) = (AtomicBool::new(true), AtomicBool::new(true));
        Self { shared, udp, clock, listening, sending, state: Mutex::new(state) }
    }

    fn lock(&self) -> Locked<'_> {
        let (now, params) = (self.clock.now(), self.shared.params());
        let mut state = lock(&self.state);
        if state.now.saturating_sub(now) < CLOCK_SET_BACK {
            state.now = state.now.max(now);
        } else {
            state.now = now;
        }
        Locked { now: state.now, state, params, ids: &self.shared.next_id }
    }

    /// Waits until the thread that sends has reported about its message. In C++ it has the lock of
    /// the peer for so long.
    fn lock_between_messages(&self) -> Locked<'_> {
        loop {
            let locked = self.lock();
            if locked.state.sender.map_or(true, |it| it == thread::current().id()) {
                return locked;
            }
            drop(locked);
            self.clock.sleep(1);
        }
    }

    fn with<T>(&self, channel: ChannelId, run: impl FnOnce(&mut Link, &Moment) -> T) -> Option<T> {
        self.lock().with(channel, run)
    }

    fn report(owner: &dyn Owner, channel: ChannelId, reports: impl IntoIterator<Item = Report>) {
        for report in reports {
            owner.sent(channel, report);
        }
    }
}

/// For the owner. With a channel that is closed, all of this does nothing.
impl Peer {
    /// `None` if there is a channel to this address already.
    pub fn create_channel(&self, address: Address) -> Option<ChannelId> {
        let mut locked = self.lock();
        if locked.state.closed || locked.state.by_address.get(address.key()).is_some() {
            return None;
        }
        let at = Moment { now: locked.now, par: &locked.params, ids: locked.ids };
        let link = Link::new(false, address, &at);
        let channel = ChannelId(locked.state.next_channel);
        locked.state.next_channel += 1;
        locked.state.links.insert(channel, link);
        locked.state.by_address.put(address.key(), channel);
        Some(channel)
    }

    pub fn find_channel(&self, address: Address) -> Option<ChannelId> {
        self.lock().state.by_address.get(address.key()).copied()
    }

    /// Gives a channel another address, and leaves all else as it is. If it is taken, returns
    /// false, and the channel has the address but gets no more messages.
    pub fn reconnect(&self, channel: ChannelId, address: Address) -> bool {
        let mut locked = self.lock();
        let old = locked.with(channel, |link, _| {
            (!link.is_control()).then(|| std::mem::replace(&mut link.address, address))
        });
        let Some(old) = old.flatten() else { return false };
        locked.state.by_address.remove(old.key());
        let is_free = locked.state.by_address.get(address.key()).is_none();
        if is_free {
            locked.state.by_address.put(address.key(), channel);
        }
        is_free
    }

    /// Reports what was not sent.
    pub fn close_channel(&self, channel: ChannelId, owner: &dyn Owner) {
        if channel != ChannelId::BROADCAST {
            let reports = self.lock().close(channel);
            Self::report(owner, channel, reports);
        }
    }

    /// Closes everything, and waits for the threads to end. Not for use in a call to the owner.
    ///
    /// Channels without an address after a failed [`reconnect`](Self::reconnect) stay open, as in
    /// C++, where the peer does not know them any more. What they did not send is reported by
    /// [`close_channel`](Self::close_channel) or [`close_rest`](Self::close_rest).
    pub fn close(&self, owner: &dyn Owner) {
        self.sending.store(false, Ordering::Relaxed);
        self.listening.store(false, Ordering::Relaxed);
        let mut locked = self.lock_between_messages();
        if std::mem::replace(&mut locked.state.closed, true) {
            return;
        }
        let mut channels: Vec<_> = locked.state.by_address.values().copied().collect();
        channels.push(ChannelId::BROADCAST);
        let reports: Vec<_> =
            channels.into_iter().map(|channel| (channel, locked.close(channel))).collect();
        drop(locked);
        for (channel, reports) in reports {
            Self::report(owner, channel, reports);
        }
        self.udp.finish();
    }

    /// Closes the channels that [`close`](Self::close) left, as deleting them does in C++.
    pub fn close_rest(&self, owner: &dyn Owner) {
        let channels: Vec<_> = self.lock().state.links.keys().copied().collect();
        for channel in channels {
            self.close_channel(channel, owner);
        }
    }

    /// The largest message that can be sent.
    pub fn max_message_data(&self) -> u32 {
        self.shared.params().max_packet_size.wrapping_sub(message::wire_size(0))
    }

    /// Puts a message in the queue, and returns its number, which no other message of any peer has.
    /// It is dropped if it is too large or the channel is closed.
    pub fn send(&self, channel: ChannelId, message: &Outgoing) -> u32 {
        let id = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        let max = self.max_message_data().min(u32::from(u16::MAX) - message::wire_size(0));
        if message.data.len() > max as usize {
            return id;
        }
        let mut new = Message::new(id);
        new.to = message.to;
        new.flags = message.flags & !flags::RESERVED;
        new.data = message.data.to_vec();
        new.timeout = message.timeout;
        new.tag = message.tag;
        self.with(channel, |link, at| {
            if message.in_order {
                link.put_in_order(&mut new);
            }
            link.send(new, message.urgent, at);
        });
        id
    }

    /// Drops what waits to be sent on all channels but the broadcast channel.
    pub fn cancel_all(&self, owner: &dyn Owner) {
        let mut locked = self.lock_between_messages();
        let channels: Vec<_> = locked.state.by_address.values().copied().collect();
        let mut reports = Vec::new();
        for channel in channels {
            reports.push((channel, locked.with(channel, |link, _| link.cancel())));
        }
        drop(locked);
        for (channel, reports) in reports {
            Self::report(owner, channel, reports.into_iter().flatten());
        }
    }

    /// Sends something soon if nothing was sent for too long.
    pub fn check_channel(&self, channel: ChannelId) {
        self.with(channel, |link, at| link.check(at));
    }

    /// Whether nothing has come from there for so long that nothing will.
    pub fn is_dropped(&self, channel: ChannelId) -> Option<bool> {
        self.with(channel, |link, at| link.is_dropped(at))
    }

    pub fn address(&self, channel: ChannelId) -> Option<Address> {
        self.with(channel, |link, _| link.address)
    }

    pub fn latency(&self, channel: ChannelId) -> Option<Latency> {
        self.with(channel, |link, _| link.latency())
    }

    pub fn bandwidth(&self, channel: ChannelId) -> Option<Bandwidth> {
        self.with(channel, |link, at| link.bandwidth(at))
    }

    pub fn queue(&self, channel: ChannelId) -> Option<Queue> {
        self.with(channel, |link, _| link.queue())
    }

    pub fn statistics(&self, channel: ChannelId) -> Option<Statistics> {
        self.with(channel, |link, at| link.statistics(at))
    }

    /// When the last message came, or the channel was made.
    pub fn last_arrival(&self, channel: ChannelId) -> Option<u64> {
        self.with(channel, |link, _| link.last_arrival())
    }

    /// When the message with this [`Progress::serial`](super::Progress::serial) was sent, if that
    /// was not too long ago.
    pub fn time_of(&self, channel: ChannelId, serial: u32) -> Option<u64> {
        self.with(channel, |link, _| link.time_of(serial)).flatten()
    }
}

/// The thread that listens.
impl Peer {
    /// Takes packets until the peer is closed.
    pub fn listen(&self, owner: &dyn Owner) {
        let mut rounds = CHECK_ROUNDS;
        while self.listening.load(Ordering::Relaxed) {
            self.listen_once(&mut rounds, owner);
        }
    }

    /// `rounds`: how many more until the next check.
    fn listen_once(&self, rounds: &mut u32, owner: &dyn Owner) {
        let mut buffer = [0; MAX_IN_DATA];
        if let Some((size, from)) = self.udp.receive(&mut buffer) {
            self.take_packet(&buffer[..size.min(MAX_IN_DATA)], from, owner);
        }
        if *rounds == 0 {
            self.lock().for_each(Link::check);
            *rounds = CHECK_ROUNDS;
        } else {
            *rounds -= 1;
        }
    }

    fn take_packet(&self, packet: &[u8], from: Address, owner: &dyn Owner) {
        let Some(header) = Header::read(packet) else { return };
        let mut locked = self.lock();
        let channel = match locked.state.by_address.get(from.key()) {
            Some(&channel) if header.flags & flags::TO_BROADCAST == 0 => channel,
            _ => ChannelId::BROADCAST,
        };
        let arrival = locked.with(channel, |link, at| {
            let message = Received {
                id: at.next_id(),
                from,
                flags: header.flags,
                serial: header.serial,
                time: at.now,
                data: packet[message::HEADER..].to_vec(),
            };
            link.receive(&header, message, at)
        });
        drop(locked);
        match arrival {
            Some(Arrival::Deliver(message)) => owner.received(channel, message),
            Some(Arrival::Guaranteed(message)) => self.deliver(channel, message, owner),
            Some(Arrival::Nothing) | None => {}
        }
    }

    /// Delivers a guaranteed message and all that waited for it, and those that waited for these.
    fn deliver(&self, channel: ChannelId, message: Received, owner: &dyn Owner) {
        let mut waiting = vec![message];
        while let Some(message) = waiting.pop() {
            let serial = message.serial;
            let is_current = self.with(channel, |link, _| link.is_current(serial));
            if is_current == Some(true) {
                owner.received(channel, message);
            }
            let is_open = self.with(channel, |link, _| {
                link.processed(serial, is_current == Some(true), &mut waiting);
            });
            if is_open.is_none() {
                return;
            }
        }
    }
}

/// What the thread that sends remembers.
struct Turn {
    /// The slot of the channel that is asked first.
    origin: usize,
    /// When the first of the packets went out since when there was no pause.
    bunch_start: Option<u64>,
    /// How many more rounds until the next tick.
    rounds: u32,
}

impl Default for Turn {
    fn default() -> Self {
        Self { origin: usize::MAX, bunch_start: None, rounds: TICK_ROUNDS }
    }
}

/// The thread that sends.
impl Peer {
    /// Sends what is in the queues until the peer is closed.
    pub fn send_all(&self, owner: &dyn Owner) {
        let mut turn = Turn::default();
        while self.sending.load(Ordering::Relaxed) {
            self.send_once(&mut turn, owner);
        }
    }

    fn send_once(&self, turn: &mut Turn, owner: &dyn Owner) {
        if let Some(sent) = self.send_next(turn, owner) {
            turn.bunch_start = turn.bunch_start.or(Some(sent));
        } else {
            turn.bunch_start = None;
            self.clock.sleep(Self::PAUSE_MS);
        }
        if turn.rounds == 0 {
            let mut locked = self.lock();
            locked.for_each(Link::tick);
            locked.with(ChannelId::BROADCAST, Link::tick);
            turn.rounds = TICK_ROUNDS;
        } else {
            turn.rounds -= 1;
        }
    }

    /// Sends one message, if there is one. Returns when.
    fn send_next(&self, turn: &mut Turn, owner: &dyn Owner) -> Option<u64> {
        let mut locked = self.lock();
        locked.state.sender = Some(thread::current().id());
        let sent = self.send_from(locked, turn, owner);
        lock(&self.state).sender = None;
        sent
    }

    fn send_from<'a>(
        &'a self,
        mut locked: Locked<'a>,
        turn: &mut Turn,
        owner: &dyn Owner,
    ) -> Option<u64> {
        let mut waiting = Waiting::default();
        locked.for_each(|link, _| link.count_waiting(&mut waiting));
        locked.with(ChannelId::BROADCAST, |link, _| link.count_waiting(&mut waiting));

        let mut channel = ChannelId::BROADCAST;
        let mut next = 0;
        let mut message;
        (locked, message) = self.prepare(locked, channel, &waiting, owner);
        if message.is_none() && !locked.state.by_address.is_empty() {
            turn.origin = turn.origin.min(locked.state.by_address.slot_count());
            let round = locked.state.by_address.round(turn.origin);
            let round: Vec<_> = round.map(|(next, &channel)| (next, channel)).collect();
            for place in round {
                (next, channel) = place;
                (locked, message) = self.prepare(locked, channel, &waiting, owner);
                if message.is_some() {
                    break;
                }
            }
        }
        let mut message = message?;
        turn.origin = next;
        let to = locked.with(channel, |link, at| {
            link.departs(&mut message, turn.bunch_start, at);
            if link.is_control() {
                message.to
            } else {
                link.address
            }
        })?;
        drop(locked);

        let is_first = message.status() == Status::Pending;
        let time = message.time;
        message.progress.set_status(match self.udp.send(to, &message.packet()) {
            true if is_first => Status::Sent,
            true => Status::Repeated,
            false => Status::Failed,
        });

        let report = self.with(channel, |link, _| link.was_sent(message)).flatten();
        Self::report(owner, channel, report);
        self.with(channel, |link, at| link.check(&Moment { now: time, ..*at }));
        Some(time)
    }

    /// The next message of a channel. Lets go of the lock to report those that are too old.
    fn prepare<'a>(
        &'a self,
        mut locked: Locked<'a>,
        channel: ChannelId,
        waiting: &Waiting,
        owner: &dyn Owner,
    ) -> (Locked<'a>, Option<Message>) {
        let mut prepared = locked.with(channel, |link, at| link.prepare(waiting, at));
        loop {
            match prepared {
                Some(Prepared::Ready(message)) => return (locked, Some(message)),
                Some(Prepared::Expired(report)) => {
                    drop(locked);
                    owner.sent(channel, report);
                    locked = self.lock();
                    prepared = locked.with(channel, Link::prepare_common);
                }
                Some(Prepared::Nothing) | None => return (locked, None),
            }
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
