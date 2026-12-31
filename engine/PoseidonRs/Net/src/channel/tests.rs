use std::collections::VecDeque;
use std::sync::atomic::AtomicU64;

use super::*;

struct Random(u32);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    fn below(&mut self, limit: u32) -> u32 {
        self.next() % limit
    }

    fn one_in(&mut self, count: u32) -> bool {
        self.below(count) == 0
    }
}

#[derive(Default)]
struct Wire {
    now: AtomicU64,
    incoming: Mutex<VecDeque<(Address, Vec<u8>)>>,
    outgoing: Mutex<Vec<(Address, Vec<u8>)>>,
    finished: AtomicU32,
    broken: AtomicBool,
    /// Sending takes until this is false again.
    slow: AtomicBool,
}

struct End(Arc<Wire>);

impl Udp for End {
    fn receive(&self, buffer: &mut [u8]) -> Option<(usize, Address)> {
        let (from, packet) = lock(&self.0.incoming).pop_front()?;
        let size = packet.len().min(buffer.len());
        buffer[..size].copy_from_slice(&packet[..size]);
        Some((size, from))
    }

    fn send(&self, to: Address, packet: &[u8]) -> bool {
        lock(&self.0.outgoing).push((to, packet.to_vec()));
        while self.0.slow.load(Ordering::Relaxed) {
            thread::yield_now();
        }
        !self.0.broken.load(Ordering::Relaxed)
    }

    fn finish(&self) {
        self.0.finished.fetch_add(1, Ordering::Relaxed);
    }
}

impl Clock for End {
    fn now(&self) -> u64 {
        self.0.now.load(Ordering::Relaxed)
    }

    fn sleep(&self, _: u32) {}
}

#[derive(Default)]
struct Log {
    received: Mutex<Vec<(ChannelId, Received)>>,
    sent: Mutex<Vec<(ChannelId, u64, Status)>>,
}

impl Owner for Log {
    fn received(&self, channel: ChannelId, message: Received) {
        lock(&self.received).push((channel, message));
    }

    fn sent(&self, channel: ChannelId, report: Report) {
        lock(&self.sent).push((channel, report.tag, report.status));
    }
}

struct Computer {
    wire: Arc<Wire>,
    peer: Peer,
    log: Log,
    rounds: u32,
    turn: Turn,
}

impl Computer {
    fn new() -> Self {
        let wire = Arc::new(Wire { now: AtomicU64::new(1 << 32), ..Wire::default() });
        let (udp, clock) = (Box::new(End(wire.clone())), Box::new(End(wire.clone())));
        let peer = Peer::new(Arc::default(), udp, clock);
        Self { wire, peer, log: Log::default(), rounds: CHECK_ROUNDS, turn: Turn::default() }
    }

    fn step(&mut self) {
        self.wire.now.fetch_add(5000, Ordering::Relaxed);
        while !lock(&self.wire.incoming).is_empty() {
            self.peer.listen_once(&mut self.rounds, &self.log);
        }
        self.peer.listen_once(&mut self.rounds, &self.log);
        self.peer.send_once(&mut self.turn, &self.log);
    }

    fn give(&self, from: Address, packet: Vec<u8>) {
        lock(&self.wire.incoming).push_back((from, packet));
    }

    fn sent(&self) -> Vec<(Address, Vec<u8>)> {
        std::mem::take(&mut lock(&self.wire.outgoing))
    }

    fn received(&self) -> Vec<(ChannelId, Received)> {
        std::mem::take(&mut lock(&self.log.received))
    }

    fn held(&self) -> usize {
        lock(&self.peer.state).links.values().map(Link::held).sum()
    }
}

fn address(number: u32) -> Address {
    Address { ip: 0x0a00_0000 + number, port: 2302 }
}

fn packet(flags: u16, serial: u32, origin: u32, control: [u32; 2], data: &[u8]) -> Vec<u8> {
    let mut message = Message::new(0);
    (message.flags, message.ack_origin, message.control) = (flags, origin, control);
    message.data = data.to_vec();
    message.progress.set_serial(serial);
    message.packet()
}

#[test]
fn guaranteed_messages_arrive_once_and_in_order() {
    let mut random = Random(5);
    let mut ends = [Computer::new(), Computer::new()];
    let channels = [0, 1].map(|it| ends[it].peer.create_channel(address(1 - it as u32)).unwrap());
    let mut arrived = [Vec::new(), Vec::new()];
    let mut count = [0u32; 2];
    for step in 0..60_000 {
        for it in 0..2 {
            if step < 40_000 && random.one_in(30) {
                let data = count[it].to_le_bytes();
                let message = Outgoing {
                    flags: flags::VIM,
                    data: &data,
                    in_order: true,
                    ..Outgoing::default()
                };
                ends[it].peer.send(channels[it], &message);
                count[it] += 1;
            }
            ends[it].step();
            for (_, mut packet) in ends[it].sent() {
                if random.one_in(12) {
                    continue;
                }
                if random.one_in(20) {
                    ends[1 - it].give(address(it as u32), packet.clone());
                }
                if random.one_in(20) {
                    let place = random.below(packet.len() as u32) as usize;
                    packet[place] ^= 1 << random.below(8);
                }
                ends[1 - it].give(address(it as u32), packet);
            }
            let numbers = ends[it].received().into_iter().filter_map(|(channel, message)| {
                assert_eq!(channel, channels[it]);
                // Without data, it only answers a request for the latency.
                message.data.try_into().ok().map(u32::from_le_bytes)
            });
            arrived[it].extend(numbers);
        }
    }
    for it in 0..2 {
        assert!(count[it] > 1000);
        assert!(arrived[1 - it].iter().copied().eq(0..count[it]));
        assert_eq!(ends[it].peer.is_dropped(channels[it]), Some(false));
        assert_eq!(ends[it].peer.statistics(channels[it]).unwrap().waiting, 0);
    }
}

#[test]
fn a_report_comes_once() {
    let mut end = Computer::new();
    let channel = end.peer.create_channel(address(1)).unwrap();
    let send = |tag, timeout| {
        let message = Outgoing { data: b"x", tag: Some(tag), timeout, ..Outgoing::default() };
        end.peer.send(channel, &message);
    };
    send(1, 1000);
    send(2, 1_000_000);
    end.step();
    assert_eq!(*lock(&end.log.sent), [(channel, 1, Status::Obsolete), (channel, 2, Status::Sent)]);

    lock(&end.log.sent).clear();
    end.wire.broken.store(true, Ordering::Relaxed);
    let message = Outgoing { data: b"x", tag: Some(3), ..Outgoing::default() };
    end.peer.send(channel, &message);
    // The channel has messages of its own, too.
    (0..200).for_each(|_| end.step());
    end.peer.send(channel, &Outgoing { tag: Some(4), flags: flags::VIM, ..message });
    end.peer.send(channel, &Outgoing { tag: Some(5), urgent: true, ..message });
    end.peer.send(ChannelId::BROADCAST, &Outgoing { tag: Some(6), ..message });
    end.peer.close(&end.log);
    end.peer.close(&end.log);
    let reports = lock(&end.log.sent).clone();
    let expected = [(channel, 3, Status::Failed), (channel, 5, Status::Cancelled)];
    assert_eq!(reports[..2], expected);
    let expected = [(channel, 4, Status::Cancelled), (ChannelId::BROADCAST, 6, Status::Cancelled)];
    assert_eq!(reports[2..], expected);
    assert_eq!(end.wire.finished.load(Ordering::Relaxed), 1);
    assert_eq!(end.peer.create_channel(address(2)), None);
}

#[test]
fn an_address_that_is_taken_leaves_the_channel_without_messages() {
    let mut end = Computer::new();
    let [first, second] = [1, 2].map(|it| end.peer.create_channel(address(it)).unwrap());
    assert_eq!(end.peer.create_channel(address(1)), None);
    assert!(end.peer.reconnect(first, address(3)));
    assert_eq!(end.peer.find_channel(address(3)), Some(first));
    assert!(!end.peer.reconnect(first, address(2)));
    assert_eq!(end.peer.address(first), Some(address(2)));
    assert_eq!(end.peer.find_channel(address(2)), Some(second));
    // As in C++, this takes the address from the other one.
    end.peer.close_channel(first, &end.log);
    assert_eq!(end.peer.find_channel(address(2)), None);
    assert_eq!(end.peer.address(second), Some(address(2)));
    end.step();
    assert_eq!(end.sent(), []);
}

#[test]
fn channels_without_an_address_report_when_they_are_closed() {
    let end = Computer::new();
    let channels = [1, 2, 3, 4].map(|it| end.peer.create_channel(address(it)).unwrap());
    let message = Outgoing { data: b"x", tag: Some(1), ..Outgoing::default() };
    for channel in channels {
        end.peer.send(channel, &message);
    }
    for channel in &channels[1..] {
        assert!(!end.peer.reconnect(*channel, address(1)));
    }
    let reports = || std::mem::take(&mut *lock(&end.log.sent));
    end.peer.close(&end.log);
    assert_eq!(reports(), [(channels[0], 1, Status::Cancelled)]);
    assert_eq!(end.peer.address(channels[2]), Some(address(1)));
    end.peer.send(channels[2], &Outgoing { tag: Some(2), ..message });
    end.peer.close_channel(channels[2], &end.log);
    let expected = [1, 2].map(|tag| (channels[2], tag, Status::Cancelled));
    assert_eq!(reports(), expected);
    end.peer.close_rest(&end.log);
    let expected = [1, 3].map(|it: usize| (channels[it], 1, Status::Cancelled));
    assert_eq!(reports(), expected);
}

/// What is being sent is reported before all that will not be.
#[test]
fn closing_waits_for_the_message_that_is_being_sent() {
    for close in [Peer::close, Peer::cancel_all] {
        let end = Computer::new();
        let channel = end.peer.create_channel(address(1)).unwrap();
        for tag in 1..=2 {
            let message = Outgoing { data: b"x", tag: Some(tag), ..Outgoing::default() };
            end.peer.send(channel, &message);
        }
        end.wire.slow.store(true, Ordering::Relaxed);
        thread::scope(|scope| {
            scope.spawn(|| end.peer.send_once(&mut Turn::default(), &end.log));
            while lock(&end.wire.outgoing).is_empty() {
                thread::yield_now();
            }
            scope.spawn(|| close(&end.peer, &end.log));
            thread::sleep(std::time::Duration::from_millis(30));
            let early = lock(&end.log.sent).clone();
            // Before the check, so that a failure ends the threads instead of waiting for them.
            end.wire.slow.store(false, Ordering::Relaxed);
            assert_eq!(early, []);
        });
        let expected = [(channel, 1, Status::Sent), (channel, 2, Status::Cancelled)];
        assert_eq!(*lock(&end.log.sent), expected);
    }
}

#[test]
fn messages_without_a_channel_are_for_the_broadcast_channel() {
    let mut end = Computer::new();
    let channel = end.peer.create_channel(address(1)).unwrap();
    end.give(address(1), packet(0, 1, 1, [0; 2], b"a"));
    end.give(address(1), packet(flags::TO_BROADCAST, 2, 1, [0; 2], b"b"));
    end.give(address(2), packet(0, 1, 1, [0; 2], b"c"));
    end.give(address(1), packet(flags::FROM_BROADCAST, 9, 1, [0; 2], b"d"));
    end.give(address(1), packet(flags::FROM_BROADCAST, 1, 1, [0; 2], b"e"));
    end.step();
    let received = end.received().into_iter().map(|(channel, it)| (channel, it.data[0]));
    let received: Vec<_> = received.collect();
    let all = ChannelId::BROADCAST;
    assert_eq!(received, [(channel, b'a'), (all, b'b'), (all, b'c'), (channel, b'd')]);
}

/// Each message waits for the one before it, and the first comes last.
#[test]
fn a_long_chain_is_delivered() {
    let mut end = Computer::new();
    end.peer.create_channel(address(1)).unwrap();
    const LAST: u32 = 4000;
    let flags = flags::VIM | flags::ORDERED;
    for serial in 2..=LAST {
        end.give(address(1), packet(flags, serial, 1, [0, serial - 1], b""));
    }
    end.step();
    assert_eq!(end.received(), []);
    end.give(address(1), packet(flags::VIM, 1, 1, [0; 2], b""));
    end.step();
    let received = end.received().into_iter().map(|(_, message)| message.serial);
    assert!(received.eq(1..=LAST));
}

#[test]
fn memory_has_a_limit() {
    for mix in 0..16 {
        let mut flags = 0;
        for (bit, flag) in [flags::VIM, flags::ORDERED, flags::INSTANT].into_iter().enumerate() {
            flags |= if mix >> bit & 1 != 0 { flag } else { 0 };
        }
        let mut end = Computer::new();
        end.peer.create_channel(address(1)).unwrap();
        for it in 2..8000 {
            let control = if mix & 8 != 0 { u32::MAX - it } else { 1 };
            end.give(address(1), packet(flags, it, 1, [0, control], &[0; 9]));
            if it % 1000 == 0 {
                end.step();
                end.received();
                end.sent();
                assert!(end.held() < 6000);
            }
        }
    }
}

#[test]
fn high_numbers_are_refused() {
    let mut end = Computer::new();
    let channel = end.peer.create_channel(address(1)).unwrap();
    let mut serial = 1;
    let mut count = 0;
    while serial <= 0x7f00_0000 {
        end.give(address(1), packet(flags::VIM | flags::BUNCH, serial, 1, [0; 2], b""));
        serial += 65_536;
        count += 1;
    }
    for serial in [serial, 0x7f00_0001, 0x7fff_ffff, 0x8000_0000, u32::MAX, 0, 1, 0x7f00_0000] {
        end.give(address(1), packet(flags::VIM | flags::INSTANT, serial, u32::MAX, [!0; 2], b""));
    }
    end.step();
    assert_eq!(end.received().len(), count + 1);
    assert!(end.peer.last_arrival(channel).is_some());
}

#[test]
fn no_packet_does_harm() {
    let limits = [0, 1, 31, 32, 63, 64, 1023, 1024, 65_535, 65_536, 1 << 31, u32::MAX];
    for seed in 1..=40 {
        let mut random = Random(seed);
        let mut end = Computer::new();
        let mut channels = Vec::new();
        for it in 0..4 {
            channels.extend(end.peer.create_channel(address(it)));
        }
        let mut serials = [1u32; 6];
        for _ in 0..4000 {
            let from = random.below(6);
            let serial = &mut serials[from as usize];
            let near = |random: &mut Random, serial: u32| match random.below(8) {
                0 => random.next(),
                1 => limits[random.below(12) as usize],
                2 => serial.wrapping_sub(limits[random.below(12) as usize]),
                3 => serial.wrapping_add(limits[random.below(12) as usize]),
                _ => serial.wrapping_sub(random.below(70)),
            };
            *serial = serial.wrapping_add(random.below(4));
            let number = near(&mut random, *serial);
            let origin = near(&mut random, 200);
            let mut control = [near(&mut random, *serial), near(&mut random, *serial)];
            if random.one_in(2) {
                control = [random.next(), random.next()];
            }
            let mut flags = random.next() as u16;
            if random.one_in(2) {
                flags &= random.next() as u16;
            }
            let mut data = vec![0; random.below(200) as usize];
            data.fill_with(|| random.next() as u8);
            if random.one_in(6) {
                flags |= flags::DUMMY;
                let words =
                    [0xb18a_c212, random.next(), near(&mut random, 200), near(&mut random, 1)];
                data.splice(..0, words.into_iter().flat_map(u32::to_le_bytes));
            }
            let mut packet = packet(flags, number, origin, control, &data);
            if random.one_in(10) {
                packet.truncate(random.below(packet.len() as u32) as usize);
            }
            end.give(address(from), packet);
            let channel = channels[random.below(4) as usize];
            let tag = random.one_in(2).then_some(7);
            let message = Outgoing {
                flags: random.next() as u16,
                data: &data,
                to: address(random.below(9)),
                in_order: random.one_in(2),
                urgent: random.one_in(4),
                timeout: u64::from(random.below(3)) * 4000,
                tag,
            };
            match random.below(200) {
                0..=30 => {
                    end.peer.send(channel, &message);
                }
                31 => {
                    end.peer.send(ChannelId::BROADCAST, &message);
                }
                32 => {
                    end.peer.reconnect(channel, address(random.below(8)));
                }
                33 => {
                    end.peer.close_channel(channel, &end.log);
                    channels.retain(|&it| it != channel);
                    let mut number = 0;
                    while channels.len() < 4 {
                        channels.extend(end.peer.create_channel(address(number)));
                        number += 1;
                    }
                }
                34 => end.peer.cancel_all(&end.log),
                35 => {
                    // The clock is set.
                    end.wire.now.fetch_add(u64::from(random.next()) << 8, Ordering::Relaxed);
                }
                36 => {
                    let back = u64::from(random.next());
                    let now = end.wire.now.load(Ordering::Relaxed);
                    end.wire.now.store(now.saturating_sub(back), Ordering::Relaxed);
                }
                _ => {}
            }
            if random.one_in(3) {
                end.step();
            }
            end.peer.bandwidth(channel);
            end.peer.statistics(channel);
        }
        assert!(end.held() < 20_000);
        end.peer.close(&end.log);
        end.step();
    }
}

/// The two threads and the game at the same time.
#[test]
fn threads_do_not_wait_for_each_other() {
    struct Answering<'a>(&'a Peer, Log);
    impl Owner for Answering<'_> {
        fn received(&self, channel: ChannelId, message: Received) {
            if channel == ChannelId::BROADCAST {
                self.0.create_channel(message.from);
            } else if message.serial % 100 == 0 {
                self.0.close_channel(channel, self);
            } else {
                self.0
                    .send(channel, &Outgoing { data: b"yes", tag: Some(1), ..Outgoing::default() });
            }
            self.1.received(channel, message);
        }

        fn sent(&self, channel: ChannelId, report: Report) {
            self.0.check_channel(channel);
            self.1.sent(channel, report);
        }
    }
    let end = Computer::new();
    let owner = Answering(&end.peer, Log::default());
    std::thread::scope(|scope| {
        scope.spawn(|| end.peer.listen(&owner));
        scope.spawn(|| end.peer.send_all(&owner));
        for it in 0..20_000 {
            let flags = if it % 3 == 0 { flags::VIM } else { flags::INSTANT };
            end.give(address(it % 5), packet(flags, it / 5 + 1, 1, [0; 2], b"?"));
            end.wire.now.fetch_add(100, Ordering::Relaxed);
        }
        while !lock(&end.wire.incoming).is_empty() {
            std::thread::yield_now();
        }
        end.peer.close(&owner);
    });
    assert!(lock(&owner.1.received).len() > 10_000);
}
