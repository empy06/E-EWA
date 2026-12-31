//! `Legacy/NetChannel`: one side of a connection between two computers.
//!
//! Everything here is told what time it is, and what has to be told to others is returned.
//!
//! Left out: large messages of acknowledgements are read but never sent, as the measuring with
//! pairs of packets that sent them is switched off in C++ (`PACKET_PAIRS`).

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use super::bit_mask::BitMask;
use super::message::{
    flags, short_ack, wire_size, Header, Message, Progress, Received, Report, Status,
};
use super::params::Params;
use super::slot_map::SlotMap;
use super::Address;

const LATENCY_FADE: f32 = 0.30;
const BANDWIDTH_FADE: f32 = 0.15;
const LOCAL_BANDWIDTH_FADE: f32 = 0.25;

const MAX_PING_GAP: u64 = 6_000_000;
const PING_TRY_INTERVAL: u64 = 3_000_000;
const MAX_ACK_TIMEOUT: u64 = 7_000_000;
const MAX_HEART_BEAT_GAP: u32 = 2_000_000;
const MAX_TIMEOUT: u32 = 4_000_000;
/// Until the first latency is known.
const INIT_TIMEOUT: u32 = 1_000_000;
const BANDWIDTH_INTERVAL: u64 = 600_000;
const INIT_MIN_LATENCY: u32 = 800_000;
const MAX_PAIR_SEND_GAP: u64 = 50_000;
const GOOD_CHANNEL_BIT_MASK: u32 = 4096;
const BIG_ACK_MAGIC: u32 = 0xb18a_c212;
/// Magic number, bandwidth, highest and lowest number; then the acknowledgements.
const BIG_ACK_HEADER: usize = 16;
const OUT_QUEUE_GRANULARITY: u64 = 50_000;
const ACK_QUEUE_GRANULARITY: u32 = 100_000;
/// With more urgent messages than this waiting on all channels, nothing else is sent.
const URGENT_THRESHOLD: u32 = 30;
const VIM_THRESHOLD: u32 = 10;
const RUN_INTERVAL: u64 = 50_000;
const ADJUST_INTERVAL: u64 = 1_000_000;
const MAX_GROW: i32 = 2;

/// `MAX_ACK_ARRAY`
const ACKS: usize = 1024;
const NOT_RECEIVED: u8 = 0xff;
/// One slot of `MAX_OLD_ACKS` always stays empty.
const MAX_OLD_ACKS: usize = 7;

/// Higher numbers of incoming messages are refused.
const MAX_SERIAL: u32 = 0x7f00_0000;
/// How much may wait for messages that come before it, in bytes with [`DEFERRED_COST`] for each.
/// A connection at full speed with a lost message stays far below this.
const MAX_DEFERRED: usize = if cfg!(test) { 1 << 20 } else { 8 << 20 };
const DEFERRED_COST: usize = 256;
/// How many urgent messages may wait before requests for the latency are no longer answered.
const MAX_ANSWERS: usize = if cfg!(test) { 512 } else { 4096 };

/// `(unsigned)value`, as compiled for x86-64.
fn to_u32(value: f32) -> u32 {
    if value < i64::MAX as f32 {
        value as i64 as u32
    } else {
        0
    }
}

/// Moves `average` towards `value`.
fn fade(average: u32, value: u32, weight: f32) -> u32 {
    to_u32((1.0 - weight) * average as f32 + weight * value as f32)
}

fn fade_from_0(average: u32, value: u32, weight: f32) -> u32 {
    if average == 0 {
        value
    } else {
        fade(average, value, weight)
    }
}

/// How many bytes in all had gone over the wire at some points in time. A ring.
struct Traffic<const N: usize> {
    entries: [(u64, u64); N],
    last: usize,
}

impl<const N: usize> Traffic<N> {
    fn last(&self) -> (u64, u64) {
        self.entries[self.last]
    }

    /// Adds to the last entry, if there is not to be a new one.
    fn add(&mut self, time: u64, bytes: u32, new_entry: bool) {
        let mut total = self.last().1;
        if new_entry {
            self.last = (self.last + 1) % N;
            self.entries[self.last].0 = time;
        }
        total = total.wrapping_add(bytes.into());
        self.entries[self.last].1 = total;
    }
}

/// Messages that wait on all channels: `DispatcherStatusBasic`.
#[derive(Clone, Copy, Default)]
pub(super) struct Waiting {
    urgent: u32,
    vim: u32,
}

pub(super) enum Prepared {
    Nothing,
    Ready(Message),
    /// Tell this, then ask [`Link::prepare_common`].
    Expired(Report),
}

pub(super) enum Arrival {
    Nothing,
    Deliver(Received),
    /// Deliver this, then ask [`Link::processed`] for those that waited for it.
    Guaranteed(Received),
}

/// `EnhancedBWInfo` with the result of `getOutputBandWidth`. In bytes per second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Bandwidth {
    /// How much may be sent.
    pub output: u32,
    /// How much was acknowledged of late.
    pub acknowledged: u32,
    /// The most that was acknowledged without trouble.
    pub good: u32,
    pub sent: u32,
    /// As the other side has measured it.
    pub measured_out: u32,
    pub measured_in: u32,
    /// From -2 to 3.
    pub grow: i32,
    pub grow_lost: i32,
    pub grow_ping: i32,
}

/// In microseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Latency {
    pub average: u32,
    pub last: u32,
    pub best: u32,
}

/// `getOutputQueueStatistics`: what waits to be sent. The guaranteed ones include all urgent ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Queue {
    pub messages: u32,
    pub bytes: u32,
    pub vim_messages: u32,
    pub vim_bytes: u32,
}

/// `ChannelStatistics`: guaranteed messages without an acknowledgement, and those of the last
/// messages that are considered lost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Statistics {
    pub waiting: u32,
    pub average_age: u32,
    pub max_age: u32,
    pub ack_total: u32,
    pub ack_lost: u32,
}

/// What every step needs to know.
pub(super) struct Moment<'a> {
    pub now: u64,
    pub par: &'a Params,
    /// Of the next message. All channels count together.
    pub ids: &'a AtomicU32,
}

impl Moment<'_> {
    pub fn next_id(&self) -> u32 {
        self.ids.fetch_add(1, Ordering::Relaxed)
    }
}

pub(super) struct Link {
    /// The broadcast channel has no other side of its own, so there it only sends.
    control: bool,
    pub address: Address,

    // Output.
    next_serial: u32,
    last_serial_sent: u32,
    urgent: VecDeque<Message>,
    vim: VecDeque<Message>,
    common: VecDeque<Message>,
    last_urgent: Option<Arc<Progress>>,
    last_vim: Option<Arc<Progress>>,
    /// Sent, and maybe acknowledged, but not for long.
    revisited: SlotMap<Message>,
    /// Numbers of messages that are considered lost, from `ack_min` to `ack_max`.
    lost: BitMask,
    /// Of messages that were sent and have no acknowledgement yet.
    unanswered: BitMask,
    ack_min: u32,
    ack_max: u32,
    sent: Traffic<128>,
    acknowledged: Traffic<32>,
    ack_timeout: u32,
    heart_beat_gap: u32,

    // Input.
    /// How often each of the last messages is to be acknowledged still.
    acks: Box<[u8; ACKS]>,
    ack_time: Box<[u32; ACKS]>,
    /// The place of `input_max` in these two.
    ack_place: usize,
    input_max: u32,
    input_min: u32,
    /// Older ones than those in `acks` that came again.
    old_acks: VecDeque<u32>,
    received: BitMask,
    /// Guaranteed messages that were delivered.
    processed: BitMask,
    /// The lowest number in these two. Everything below counts as received.
    mask_min: u32,
    /// By the number of the message for which they wait.
    deferred: BTreeMap<u32, Vec<Received>>,
    deferred_size: usize,
    /// Many messages came in and none goes out that could acknowledge them.
    starvation: bool,
    /// Guaranteed messages that came since the last one was sent.
    recent_vims: u32,

    // Times.
    last_arrival: u64,
    last_departure: u64,
    last_ping_arrival: u64,
    last_ping_departure: u64,
    next_bandwidth_departure: u64,
    run_time: u64,
    adjust_time: u64,

    // Estimates.
    average_latency: u32,
    last_latency: u32,
    min_latency: u32,
    min_latency_time: u64,
    good_bandwidth: u32,
    max_bandwidth: u32,
    measured_out: u32,
    measured_in: u32,
    /// For the next `measured_in`.
    in_delay: u32,
    in_size: u32,
    grow_ping: i32,
    grow_lost: i32,
    grow: i32,
}

impl Link {
    pub fn new(control: bool, address: Address, at: &Moment) -> Self {
        let (now, par) = (at.now, at.par);
        let mut acknowledged = [(now.wrapping_sub(par.ack_window.into()), 0); 32];
        let total = u64::from(par.init_bandwidth) * u64::from(par.ack_window) / 1_000_000;
        acknowledged[0] = (now, total);
        Self {
            control,
            address,
            next_serial: 1,
            last_serial_sent: u32::MAX,
            urgent: VecDeque::new(),
            vim: VecDeque::new(),
            common: VecDeque::new(),
            last_urgent: None,
            last_vim: None,
            revisited: SlotMap::new(80, 0.75),
            lost: BitMask::default(),
            unanswered: BitMask::default(),
            ack_min: 0,
            ack_max: 0,
            sent: Traffic { entries: [(now, 0); 128], last: 0 },
            acknowledged: Traffic { entries: acknowledged, last: 0 },
            ack_timeout: INIT_TIMEOUT,
            heart_beat_gap: INIT_TIMEOUT,
            acks: Box::new([NOT_RECEIVED; ACKS]),
            ack_time: Box::new([0; ACKS]),
            ack_place: 1,
            input_max: 1,
            input_min: 1,
            old_acks: VecDeque::new(),
            received: BitMask::default(),
            processed: BitMask::default(),
            mask_min: 1,
            deferred: BTreeMap::new(),
            deferred_size: 0,
            starvation: false,
            recent_vims: 0,
            last_arrival: now,
            last_departure: now.wrapping_sub(INIT_TIMEOUT.into()),
            last_ping_arrival: now.wrapping_sub(MAX_PING_GAP),
            last_ping_departure: now.wrapping_sub(PING_TRY_INTERVAL),
            next_bandwidth_departure: now,
            run_time: now,
            adjust_time: now,
            average_latency: par.init_latency,
            last_latency: 0,
            min_latency: INIT_MIN_LATENCY,
            min_latency_time: now.wrapping_sub(par.min_latency_update.into()),
            good_bandwidth: par.init_bandwidth,
            max_bandwidth: par.init_bandwidth,
            measured_out: 0,
            measured_in: 0,
            in_delay: 0,
            in_size: 0,
            grow_ping: MAX_GROW,
            grow_lost: MAX_GROW,
            grow: MAX_GROW + 1,
        }
    }

    pub fn is_control(&self) -> bool {
        self.control
    }
}

/// Incoming messages.
impl Link {
    /// `processData`
    pub fn receive(&mut self, header: &Header, message: Received, at: &Moment) -> Arrival {
        let has = |flag| header.flags & flag != 0;
        if self.control {
            return Arrival::Deliver(message);
        }
        if self.was_received(header.serial) {
            self.received_again(header, at);
            return Arrival::Nothing;
        }
        if has(flags::FROM_BROADCAST) {
            return Arrival::Deliver(message);
        }
        let before = (has(flags::VIM) && has(flags::ORDERED)).then_some(header.control[1]);
        let size = message.data.len() + DEFERRED_COST;
        // Too much is waiting already: this one counts as lost, and will be sent again.
        if self.deferred_size + size > MAX_DEFERRED && before.is_some_and(|it| self.is_missing(it))
        {
            return Arrival::Nothing;
        }
        if !self.input_statistics(header, &message.data, at) {
            return Arrival::Nothing;
        }
        if has(flags::INSTANT) {
            self.answer(header.serial, at);
        }
        if has(flags::DUMMY) {
            return Arrival::Nothing;
        }
        if !has(flags::VIM) {
            return Arrival::Deliver(message);
        }
        match before {
            Some(before) if self.is_missing(before) => {
                self.deferred_size += size;
                self.deferred.entry(before).or_default().push(message);
                Arrival::Nothing
            }
            _ => Arrival::Guaranteed(message),
        }
    }

    fn was_received(&self, serial: u32) -> bool {
        serial < self.mask_min || self.received.get(serial)
    }

    /// Whether this guaranteed message still has to be delivered.
    fn is_missing(&self, serial: u32) -> bool {
        self.is_current(serial) && !self.processed.get(serial)
    }

    /// Whether the message is not too old to be delivered.
    pub fn is_current(&self, serial: u32) -> bool {
        serial >= self.mask_min
    }

    /// The second half of `processVIM`. Adds those that waited for this message to `next`, whose
    /// last one is to be delivered first: of several, the one that came last.
    pub fn processed(&mut self, serial: u32, delivered: bool, next: &mut Vec<Received>) {
        // While it was delivered, it may have become too old.
        if delivered && self.is_current(serial) {
            self.processed.on(serial);
        }
        for message in self.deferred.remove(&serial).unwrap_or_default() {
            self.deferred_size -= message.data.len() + DEFERRED_COST;
            next.push(message);
        }
    }

    /// Where the message is in `acks`.
    fn place(&self, serial: u32) -> Option<usize> {
        let back = self.input_max.checked_sub(serial)? as usize;
        (serial >= self.input_min && back < ACKS).then(|| (self.ack_place + ACKS - back) % ACKS)
    }

    /// `inputResent`
    fn received_again(&mut self, header: &Header, at: &Moment) {
        if header.serial < self.mask_min {
            return;
        }
        if let Some(place) = self.place(header.serial) {
            self.ack_time[place] = at.now as u32;
            if header.flags & flags::VIM != 0 {
                self.acks[place] = at.par.ack_redundancy as u8;
            }
        } else if self.old_acks.len() < MAX_OLD_ACKS {
            self.old_acks.push_back(header.serial);
        }
    }

    /// False if the message cannot be from the other side.
    fn input_statistics(&mut self, header: &Header, data: &[u8], at: &Moment) -> bool {
        let (serial, flags) = (header.serial, header.flags);
        let span = i64::from(at.par.max_channel_bit_mask);
        let ahead = i64::from(serial.wrapping_sub(self.input_max) as i32);
        let behind = i64::from(self.mask_min.wrapping_sub(serial) as i32);
        if serial > MAX_SERIAL {
            return false;
        }
        if ahead > span || behind > span || i64::from(serial) - i64::from(self.input_max) > span {
            return false;
        }
        self.received.on(serial);
        if flags & flags::VIM != 0 {
            self.recent_vims = self.recent_vims.wrapping_add(1);
        }
        self.advance_to(serial, at.par.max_channel_bit_mask);
        let place = self.place(serial);
        if let Some(place) = place {
            self.acks[place] = at.par.ack_redundancy as u8;
        }
        if self.input_max.wrapping_sub(self.oldest_to_acknowledge()) > 31
            && self.urgent.is_empty()
            && self.vim.is_empty()
            && self.common.is_empty()
        {
            self.starvation = true;
        }

        self.last_arrival = at.now;
        if let Some(place) = place {
            self.ack_time[place] = at.now as u32;
        }
        if flags & flags::DELAY != 0 {
            self.latency_measured(header, at);
        }
        if flags & flags::BANDWIDTH != 0 {
            self.measured_out = fade_from_0(self.measured_out, header.control[1], BANDWIDTH_FADE);
        }
        let before = serial.wrapping_sub(1);
        if flags & flags::BUNCH != 0 && self.was_received(before) {
            if let (Some(place), Some(before)) = (place, self.place(before)) {
                let delta = self.ack_time[place].wrapping_sub(self.ack_time[before]);
                self.measure_input(delta, wire_size(data.len()));
            }
        }
        self.acknowledged_by(header, data, at.now);
        self.check(at);
        true
    }

    /// Makes room for `serial` in `acks`, and forgets what is too old.
    fn advance_to(&mut self, serial: u32, max_mask: u32) {
        let steps = serial.saturating_sub(self.input_max) as usize;
        for step in 0..steps.min(ACKS) {
            self.acks[(self.ack_place + steps - step) % ACKS] = NOT_RECEIVED;
        }
        self.ack_place = (self.ack_place + steps) % ACKS;
        self.input_max = self.input_max.max(serial);
        if self.input_max - self.input_min >= ACKS as u32 {
            self.input_min = self.input_max - ACKS as u32 + 1;
        }
        if self.input_max.wrapping_sub(self.mask_min) > max_mask {
            let min = (self.input_max - max_mask).wrapping_add(GOOD_CHANNEL_BIT_MASK);
            self.received.clear_below(min);
            self.processed.clear_below(min);
            self.mask_min = min;
        }
    }

    /// The oldest message that is to be acknowledged, or else the newest message.
    fn oldest_to_acknowledge(&self) -> u32 {
        let waits = |back: &u32| {
            let ack = self.acks[(self.ack_place + ACKS - *back as usize) % ACKS];
            ack > 0 && ack != NOT_RECEIVED
        };
        let back = (0..ACKS as u32).rev().find(waits).unwrap_or(0);
        self.input_max.wrapping_sub(back)
    }

    /// The answer to a request for the latency has come.
    fn latency_measured(&mut self, header: &Header, at: &Moment) {
        let (now, par) = (at.now, at.par);
        self.last_ping_arrival = now;
        let Some(request) = self.revisited.get_mut(header.ack_origin.into()) else { return };
        let Some(latency) = (now.wrapping_sub(request.time) as u32).checked_sub(header.control[1])
        else {
            return;
        };
        request.wait_for_latency = false;
        self.last_latency = latency;
        if latency <= self.min_latency {
            self.min_latency = latency;
            self.min_latency_time = now;
        }
        if now.wrapping_sub(self.min_latency_time) > par.min_latency_update.into() {
            // It may be that the connection has become slower for good.
            self.min_latency =
                to_u32(par.min_latency_mul * self.min_latency as f32 + par.min_latency_add);
            if to_u32(self.acknowledged_bandwidth(par.ack_window)) < self.good_bandwidth {
                let least = to_u32(par.min_bandwidth as f32 / par.safe_max_band_over_good);
                let good = to_u32(self.good_bandwidth as f32 * par.good_ack_band_fade);
                self.good_bandwidth = good.max(least);
            }
            self.min_latency_time = now;
        }
        self.average_latency = if self.average_latency == par.init_latency {
            latency
        } else {
            fade(self.average_latency, latency, LATENCY_FADE)
        };

        let above = |mul: f32, add| latency as f32 > mul * self.min_latency as f32 + add;
        self.grow_ping = if above(par.latency_over_mul, par.latency_over_add) {
            -2
        } else if above(par.latency_worse_mul, par.latency_worse_add) {
            -1
        } else if above(par.latency_ok_mul, par.latency_ok_add) {
            0
        } else if above(par.latency_best_mul, par.latency_best_add) {
            1
        } else {
            2
        };

        let average = self.average_latency;
        let timeout = average.wrapping_mul(par.ack_timeout_a).wrapping_add(par.ack_timeout_b);
        let gap = timeout.wrapping_sub(average).wrapping_sub(par.ack_timeout_b >> 1);
        self.heart_beat_gap = gap.min(MAX_HEART_BEAT_GAP);
        self.ack_timeout = timeout.min(MAX_TIMEOUT);
    }

    /// Two packets that were sent together came `delta` microseconds after each other.
    fn measure_input(&mut self, mut delta: u32, size: u32) {
        let scaled = size.wrapping_mul(500_000);
        let quarter = self.measured_in >> 2;
        if quarter != 0 {
            if scaled < delta.wrapping_mul(quarter) {
                delta = scaled / quarter;
            }
            if scaled > delta.wrapping_mul(self.measured_in) {
                delta = scaled / self.measured_in;
            }
        }
        self.in_delay = self.in_delay.wrapping_add(delta);
        self.in_size = self.in_size.wrapping_add(size);
    }

    /// Reads what the message acknowledges.
    fn acknowledged_by(&mut self, header: &Header, data: &[u8], now: u64) {
        let [low, high] = header.control.map(u64::from);
        let short = short_ack(header.flags);
        let (mut acks, count) = if short { (low, 32) } else { (low | high << 32, 64) };
        let mut serial = header.ack_origin;
        let oldest = serial.saturating_sub(count - 1);
        let mut bytes = 0;
        let mut any = false;
        let mut acknowledge = |link: &mut Self, serial| {
            if let Some(size) = link.acknowledge(serial) {
                any = true;
                bytes += size;
            }
        };
        // The highest one that did not arrive although a later one did, or for large messages of
        // acknowledgements the highest that arrived.
        let mut highest = None;
        while acks != 0 && serial >= oldest {
            if acks & 1 != 0 {
                acknowledge(self, serial);
            } else {
                highest = highest.or(Some(serial));
            }
            acks >>= 1;
            serial = serial.wrapping_sub(1);
        }

        let mut words =
            data.chunks_exact(4).map(|it| u32::from_le_bytes([it[0], it[1], it[2], it[3]]));
        if header.flags & flags::DUMMY != 0
            && data.len() >= BIG_ACK_HEADER + 4
            && words.next() == Some(BIG_ACK_MAGIC)
        {
            let mut field = || words.next().unwrap_or(0);
            let (bandwidth, newest, mut oldest) = (field(), field(), field());
            if bandwidth != 0 {
                self.measured_out = fade_from_0(self.measured_out, bandwidth, BANDWIDTH_FADE);
            }
            let mut arrived = 0;
            let mut is_missing = false;
            for word in words {
                if oldest.wrapping_add(31) > newest {
                    break;
                }
                for bit in 0..32 {
                    if word >> bit & 1 != 0 {
                        acknowledge(self, oldest);
                        arrived = arrived.max(oldest);
                    } else {
                        is_missing = true;
                    }
                    oldest = oldest.wrapping_add(1);
                }
            }
            if is_missing || highest.is_some() {
                highest = Some(highest.unwrap_or(0).max(arrived));
            }
        }

        if let Some(highest) = highest {
            let mut next = self.unanswered.first();
            while let Some(serial) = next.filter(|&serial| serial <= highest) {
                self.unanswered.off(serial);
                if serial >= self.ack_min {
                    self.lost.on(serial);
                }
                next = self.unanswered.after(serial);
            }
        }
        if any {
            let age = now.wrapping_sub(self.acknowledged.last().0) as u32;
            self.acknowledged.add(now, bytes, age >= ACK_QUEUE_GRANULARITY);
        }
    }

    /// `newAcknowledgement`. Returns the size of the message, if this is news.
    fn acknowledge(&mut self, serial: u32) -> Option<u32> {
        self.lost.off(serial);
        self.unanswered.off(serial);
        let message = self.revisited.get(serial.into())?;
        if message.status() == Status::Acknowledged {
            return None;
        }
        message.progress.set_status(Status::Acknowledged);
        Some(message.wire_size())
    }

    /// `setDelayMessage`: has a message answer this request for the latency.
    fn answer(&mut self, serial: u32, at: &Moment) {
        let free = self.urgent.iter().position(|message| !short_ack(message.flags));
        if free.is_none() && self.urgent.len() >= MAX_ANSWERS {
            return;
        }
        let place = free.unwrap_or_else(|| {
            let message = self.common.pop_front();
            self.urgent.push_back(message.unwrap_or_else(|| Message::new(at.next_id())));
            self.urgent.len() - 1
        });
        let message = &mut self.urgent[place];
        message.flags |= flags::DELAY;
        message.request = (serial, at.now);
    }
}

/// Outgoing messages.
impl Link {
    /// `dispatchMessage`
    pub fn send(&mut self, mut message: Message, urgent: bool, at: &Moment) {
        if message.has(flags::VIM) {
            message.timeout = 0;
            let last =
                if message.has(flags::URGENT) { &mut self.last_urgent } else { &mut self.last_vim };
            *last = Some(message.progress.clone());
        } else if message.timeout != 0 {
            message.time = at.now;
        }
        if urgent || message.has(flags::URGENT) {
            self.urgent.push_back(message);
        } else if message.has(flags::VIM) {
            self.vim.push_back(message);
        } else {
            self.common.push_back(message);
        }
    }

    /// `setOrderedPrevious`
    pub fn put_in_order(&self, message: &mut Message) {
        let urgent = message.has(flags::URGENT);
        let Some(last) = (if urgent { &self.last_urgent } else { &self.last_vim }) else { return };
        message.flags |= flags::ORDERED | flags::VIM;
        match last.serial() {
            0 => message.after = Some(last.clone()),
            serial => message.control[1] = serial,
        }
    }

    pub fn count_waiting(&self, waiting: &mut Waiting) {
        waiting.urgent += self.urgent.len() as u32;
        waiting.vim += self.vim.len() as u32;
    }

    /// `getPreparedMessage`: the next message to be sent now, if any.
    pub fn prepare(&mut self, waiting: &Waiting, at: &Moment) -> Prepared {
        if !self.control && self.is_too_fast(at) {
            return Prepared::Nothing;
        }
        let mut next = self.urgent.pop_front();
        if next.is_none() && waiting.urgent < URGENT_THRESHOLD {
            next = self.vim.pop_front();
            if next.is_none() && waiting.vim < VIM_THRESHOLD {
                return self.prepare_common(at);
            }
        }
        next.map_or(Prepared::Nothing, |message| self.fill_in(message, at))
    }

    /// `getCommonMessage`
    pub fn prepare_common(&mut self, at: &Moment) -> Prepared {
        while let Some(mut message) = self.common.pop_front() {
            if message.timeout == 0 || at.now <= message.time.wrapping_add(message.timeout) {
                return self.fill_in(message, at);
            }
            message.progress.set_status(Status::Obsolete);
            if let Some(report) = message.report() {
                return Prepared::Expired(report);
            }
        }
        Prepared::Nothing
    }

    /// Looks at how many messages got lost, and whether the bandwidth is used up.
    fn is_too_fast(&mut self, at: &Moment) -> bool {
        let par = at.par;
        let sent = self.sent_bandwidth(par.out_window, at.now);
        let count = self.ack_max.wrapping_sub(self.ack_min);
        self.grow_lost = 2;
        if count >= par.min_ack_history {
            let ratio = self.lost.len() as f32 / count as f32;
            if ratio > par.max_dropouts {
                let good =
                    self.good_bandwidth.max(par.min_bandwidth) as f32 * par.safe_max_band_over_good;
                if self.max_bandwidth as f32 > good {
                    self.max_bandwidth = to_u32(good);
                }
                self.grow_lost = -2;
            } else if ratio > par.mid_dropouts {
                self.grow_lost = -1;
            } else if ratio > par.ok_dropouts {
                self.grow_lost = 0;
            } else if ratio > par.min_dropouts {
                self.grow_lost = 1;
            }
        }
        sent >= self.max_bandwidth as f32
    }

    /// `setOutputData`: gives the message its number, if it has none, and acknowledgements.
    fn fill_in(&mut self, mut message: Message, at: &Moment) -> Prepared {
        if message.status() == Status::New {
            message.progress.set_serial(self.next_serial);
            self.next_serial = self.next_serial.checked_add(1).unwrap_or(1);
            message.progress.set_status(Status::Pending);
            message.ack_timeout = self.ack_timeout.into();
            message.wait_for_latency = message.has(flags::INSTANT);
        } else {
            message.ack_timeout =
                (message.ack_timeout + u64::from(self.ack_timeout)).min(MAX_ACK_TIMEOUT);
            message.can_be_secondary = false;
        }

        if self.in_delay != 0 && !short_ack(message.flags) && at.now > self.next_bandwidth_departure
        {
            let bandwidth = 1_000_000 * u64::from(self.in_size) / u64::from(self.in_delay);
            message.flags |= flags::BANDWIDTH;
            message.control[1] = bandwidth as u32;
            self.measured_in =
                fade_from_0(self.measured_in, message.control[1], LOCAL_BANDWIDTH_FADE);
            self.next_bandwidth_departure = at.now.wrapping_add(BANDWIDTH_INTERVAL);
            self.in_delay = 0;
            self.in_size = 0;
        }

        let short = short_ack(message.flags);
        let below = if short { 31 } else { 63 };
        let newest = if message.has(flags::DELAY) {
            message.request.0
        } else if self.acks[self.ack_place] == NOT_RECEIVED {
            self.input_max
        } else if let Some(serial) = self.old_acks.pop_front() {
            serial
        } else {
            self.oldest_to_acknowledge().wrapping_add(below).min(self.input_max)
        };
        let oldest = newest.saturating_sub(below);
        message.ack_origin = newest;
        let mut acks = 0u64;
        for serial in oldest..=newest {
            acks = acks << 1 | u64::from(self.received.get(serial));
            if let Some(place) = self.place(serial) {
                let ack = &mut self.acks[place];
                if *ack > 0 && *ack != NOT_RECEIVED {
                    *ack -= 1;
                }
            }
        }
        self.recent_vims = 0;
        message.control[0] = acks as u32;
        if !short {
            message.control[1] = (acks >> 32) as u32;
        } else if message.has(flags::ORDERED) {
            if let Some(before) = message.after.take() {
                message.control[1] = before.serial();
            }
        }
        Prepared::Ready(message)
    }

    /// `preSend`: the message goes out now. `bunch_start` is when the packets began that went out
    /// without a pause, if this is not the first of them.
    pub fn departs(&mut self, message: &mut Message, bunch_start: Option<u64>, at: &Moment) {
        let previous = std::mem::replace(&mut self.last_departure, at.now);
        message.time = at.now;
        if message.has(flags::DELAY) {
            message.control[1] = at.now.wrapping_sub(message.request.1) as u32;
        }
        if message.has(flags::INSTANT) {
            self.last_ping_departure = at.now;
        }
        let serial = message.serial();
        message.flags &= !flags::BUNCH;
        if message.can_be_secondary
            && self.last_serial_sent.wrapping_add(1) == serial
            && bunch_start.is_some_and(|start| previous >= start)
            && previous >= at.now.wrapping_sub(MAX_PAIR_SEND_GAP)
        {
            message.flags |= flags::BUNCH;
        }
        self.last_serial_sent = serial;
        if message.status() == Status::Pending {
            if serial >= self.ack_min {
                self.unanswered.on(serial);
            }
            if serial >= self.ack_max {
                self.ack_max = serial.wrapping_add(1);
            }
        }
    }

    /// `postSend`
    pub fn was_sent(&mut self, mut message: Message) -> Option<Report> {
        let age = message.time.wrapping_sub(self.sent.last().0);
        self.sent.add(message.time, message.wire_size(), age >= OUT_QUEUE_GRANULARITY);
        let report = message.report();
        self.revisited.put(message.serial().into(), message);
        report
    }

    /// `checkConnectivityInternal`: makes sure that something is sent now and then, so that the
    /// other side gets its acknowledgements and the latency is known.
    pub fn check(&mut self, at: &Moment) {
        if self.control {
            return;
        }
        let now = at.now;
        let gap = u64::from(self.heart_beat_gap);
        let departed = |gap| now >= self.last_departure.wrapping_add(gap);
        let ping_is_due = now >= self.last_ping_arrival.wrapping_add(MAX_PING_GAP)
            && now >= self.last_ping_departure.wrapping_add(PING_TRY_INTERVAL);
        if !self.starvation
            && !(self.recent_vims != 0 && departed(gap >> 1))
            && !ping_is_due
            && !departed(gap)
        {
            return;
        }
        if self.urgent.is_empty() {
            let mut message = Message::new(at.next_id());
            message.flags = flags::DUMMY;
            self.urgent.push_back(message);
        }
        if now > self.last_ping_departure.wrapping_add(PING_TRY_INTERVAL) {
            self.urgent[0].flags |= flags::INSTANT;
            self.last_ping_departure = now;
        }
        self.starvation = false;
        self.last_departure = now;
    }

    pub fn tick(&mut self, at: &Moment) {
        if self.run_time.wrapping_add(RUN_INTERVAL) < at.now {
            self.run_revisited(at);
        }
        if self.adjust_time.wrapping_add(ADJUST_INTERVAL) < at.now {
            self.adjust(at);
        }
    }

    /// Sends messages again, and forgets old ones.
    fn run_revisited(&mut self, at: &Moment) {
        let (now, par) = (at.now, at.par);
        let window = u64::from(par.out_window);
        self.run_time = now;
        let patience = par.lost_latency_mul * self.average_latency as f32 + par.lost_latency_add;
        let lost_time = now.wrapping_sub(patience as u64);
        for message in self.revisited.values() {
            let serial = message.serial();
            if message.time < lost_time && self.unanswered.get(serial) {
                self.unanswered.off(serial);
                if serial >= self.ack_min {
                    self.lost.on(serial);
                }
            }
        }

        let revisited = &self.revisited;
        let is_old = |serial: u32| {
            let message = revisited.get(serial.into());
            message.map_or(true, |message| message.time.wrapping_add(window) < now)
        };
        for mask in [&mut self.lost, &mut self.unanswered] {
            let mut next = mask.first();
            while let Some(serial) = next {
                if is_old(serial) {
                    mask.off(serial);
                }
                next = mask.after(serial);
            }
        }
        if let Some(last) = (self.ack_min..self.ack_max).rev().find(|&serial| is_old(serial)) {
            self.ack_min = last + 1;
        }
        if self.ack_min.wrapping_add(par.max_output_ack_mask) < self.ack_max {
            self.ack_min = self.ack_max - par.max_output_ack_mask;
        }
        self.lost.clear_below(self.ack_min);
        self.unanswered.clear_below(self.ack_min);

        for place in 0..self.revisited.slot_count() {
            let Some(message) = self.revisited.at(place) else { continue };
            let serial = message.serial().into();
            let repeat = message.has(flags::VIM) && message.status() != Status::Acknowledged;
            let time = if repeat {
                message.ack_timeout
            } else {
                window.max(message.ack_timeout << if message.wait_for_latency { 2 } else { 1 })
            };
            if message.time.wrapping_add(time) < now {
                let message = self.revisited.remove(serial);
                if let Some(message) = message.filter(|_| repeat) {
                    self.send_again(message);
                }
            }
        }
    }

    /// `insertResend`: the queue is searched for the first message that is younger.
    fn send_again(&mut self, message: Message) {
        let place = match self.urgent.front() {
            None => 0,
            Some(first) if message.id < first.id => 0,
            _ => {
                let mut others = self.urgent.iter().skip(1);
                1 + others.position(|other| other.id >= message.id).unwrap_or(self.urgent.len() - 1)
            }
        };
        self.urgent.insert(place, message);
    }

    /// `adjustChannel`: how much may be sent from now on.
    fn adjust(&mut self, at: &Moment) {
        self.adjust_time = at.now;
        if self.control {
            return;
        }
        let par = at.par;
        let grow = self.grow_ping.min(self.grow_lost);
        if self.grow <= MAX_GROW {
            self.grow = grow;
            let sent = || self.sent_bandwidth(par.out_window, at.now);
            if grow > 0 && sent() < par.min_activity as f32 {
                self.grow = 0;
            }
        } else if grow < MAX_GROW {
            self.grow = grow;
        }
        let step = par.grow[(self.grow + MAX_GROW) as usize];
        let max = to_u32(self.max_bandwidth as f32 * step.mul + step.add);
        self.max_bandwidth =
            if max < par.min_bandwidth { par.min_bandwidth } else { max.min(par.max_bandwidth) };

        let acknowledged = self.acknowledged_bandwidth(par.ack_window);
        let mut good = self.good_bandwidth as f32;
        if acknowledged > good && self.grow > 0 {
            let safe = self.max_bandwidth as f32 / par.safe_max_band_over_good;
            good = if acknowledged > safe { safe } else { acknowledged };
            self.good_bandwidth = to_u32(good);
        }
        if good < par.min_bandwidth as f32 {
            good = par.min_bandwidth as f32;
        }
        good *= par.max_band_over_good;
        if self.max_bandwidth as f32 > good {
            self.max_bandwidth = to_u32(good);
        }
    }

    /// `cancelAllMessages`: those that were never sent, in the order in which they are reported.
    pub fn cancel(&mut self) -> Vec<Report> {
        self.last_urgent = None;
        self.last_vim = None;
        let queues = [&mut self.urgent, &mut self.vim, &mut self.common];
        let messages = queues.into_iter().flat_map(|queue| queue.drain(..));
        let cancelled = messages.filter_map(|mut message| {
            message.progress.set_status(Status::Cancelled);
            message.report()
        });
        cancelled.collect()
    }
}

/// What others want to know.
impl Link {
    /// `getAckBandwidth`
    fn acknowledged_bandwidth(&self, window: u32) -> f32 {
        let entries = &self.acknowledged.entries;
        let window = u64::from(window);
        let (time, total) = self.acknowledged.last();
        let edge = time.wrapping_sub(window);
        let mut oldest = (self.acknowledged.last + 1) % entries.len();
        if entries[oldest].0 > edge {
            let bytes = total.wrapping_sub(entries[oldest].1);
            return 1e6 * bytes as f32 / time.wrapping_sub(entries[oldest].0) as f32;
        }
        let mut probe = (oldest + 1) % entries.len();
        // DIVERGENCE: with a window of 0 in the settings, C++ does not get past the last one.
        while entries[probe].0 <= edge && probe != self.acknowledged.last {
            oldest = probe;
            probe = (probe + 1) % entries.len();
        }
        let since_probe = total.wrapping_sub(entries[probe].1);
        let since_oldest = total.wrapping_sub(entries[oldest].1);
        let part = entries[probe].0.wrapping_sub(edge) as f32;
        let whole = entries[probe].0.wrapping_sub(entries[oldest].0) as f32;
        let bytes =
            since_probe as f32 + since_oldest.wrapping_sub(since_probe) as f32 * part / whole;
        1e6 * bytes / window as f32
    }

    /// `getSentBandwidth`
    fn sent_bandwidth(&self, window: u32, now: u64) -> f32 {
        let entries = &self.sent.entries;
        let (time, total) = self.sent.last();
        let last = self.sent.last;
        let mut oldest = (last + 2) % entries.len();
        while time.wrapping_sub(entries[oldest].0) > window.into() {
            oldest = (oldest + 1) % entries.len();
        }
        if oldest == last {
            oldest = (last + entries.len() - 1) % entries.len();
        }
        match now.wrapping_sub(entries[oldest].0) {
            0 => 0.0,
            age => 1e6 * total.wrapping_sub(entries[oldest].1) as f32 / age as f32,
        }
    }

    /// `getOutputBandWidth`
    pub fn bandwidth(&self, at: &Moment) -> Bandwidth {
        Bandwidth {
            // C++ mixes in the measured one with a weight of 0.
            output: to_u32(self.max_bandwidth as f32),
            acknowledged: to_u32(self.acknowledged_bandwidth(at.par.ack_window)),
            good: self.good_bandwidth,
            sent: to_u32(self.sent_bandwidth(at.par.out_window, at.now)),
            measured_out: self.measured_out,
            measured_in: self.measured_in,
            grow: self.grow,
            grow_lost: self.grow_lost,
            grow_ping: self.grow_ping,
        }
    }

    pub fn latency(&self) -> Latency {
        Latency { average: self.average_latency, last: self.last_latency, best: self.min_latency }
    }

    pub fn queue(&self) -> Queue {
        let size = |queue: &VecDeque<Message>| queue.iter().map(Message::wire_size).sum::<u32>();
        Queue {
            messages: self.common.len() as u32,
            bytes: size(&self.common),
            vim_messages: (self.vim.len() + self.urgent.len()) as u32,
            vim_bytes: size(&self.vim) + size(&self.urgent),
        }
    }

    pub fn statistics(&self, at: &Moment) -> Statistics {
        let messages = self.revisited.values();
        let waiting =
            messages.filter(|it| it.has(flags::VIM) && it.status() != Status::Acknowledged);
        let (mut count, mut total, mut max) = (0, 0u64, 0);
        for message in waiting {
            let age = at.now.wrapping_sub(message.time);
            count += 1;
            total = total.wrapping_add(age);
            max = max.max(age);
        }
        Statistics {
            waiting: count,
            average_age: total.checked_div(count.into()).unwrap_or(0) as u32,
            max_age: max as u32,
            ack_total: self.ack_max.wrapping_sub(self.ack_min),
            ack_lost: self.lost.len(),
        }
    }

    pub fn last_arrival(&self) -> u64 {
        self.last_arrival
    }

    /// `getMessageTime`: when a message was sent that is not forgotten yet.
    pub fn time_of(&self, serial: u32) -> Option<u64> {
        self.revisited.get(serial.into()).map(|message| message.time)
    }

    /// Whether the other side has been silent for too long.
    pub fn is_dropped(&self, at: &Moment) -> bool {
        let gap = u64::from(at.par.drop_gap.wrapping_mul(1_000_000));
        at.now > self.last_ping_arrival.wrapping_add(2 * MAX_PING_GAP)
            && at.now > self.last_arrival.wrapping_add(gap)
    }
}

#[cfg(test)]
impl Link {
    /// How many messages and words of numbers this holds.
    pub fn held(&self) -> usize {
        let queues = [&self.urgent, &self.vim, &self.common];
        let masks = [&self.received, &self.processed, &self.lost, &self.unanswered];
        queues.map(VecDeque::len).iter().sum::<usize>()
            + masks.map(BitMask::word_count).iter().sum::<usize>()
            + self.deferred.values().map(Vec::len).sum::<usize>()
            + self.revisited.slot_count()
    }
}
