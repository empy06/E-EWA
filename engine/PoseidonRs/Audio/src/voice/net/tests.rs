//! From `tests/unit/engine/Poseidon/Audio/Voice/test_von_{app,net,capture}.cpp` and
//! `Audio/test_von_integration.cpp`.

use super::*;

const FRAME: usize = 320;
const RATE: i32 = 16000;

fn pcm() -> Option<Box<dyn Codec>> {
    Some(Box::new(Pcm::new(RATE)))
}

fn tone(amplitude: i16) -> Vec<u8> {
    (0..FRAME)
        .flat_map(|i| if i % 40 < 20 { amplitude } else { -amplitude }.to_le_bytes())
        .collect()
}

fn packet(sender: u32, chat: u8, origin: u64, data: &[u8]) -> Vec<u8> {
    data_packet(DataHeader::new(sender, chat, origin, FRAME as u16, data.len() as u16), data)
}

/// The microphone of the tests: so many samples are there, each the number of the last.
#[derive(Default)]
struct Mic {
    open: bool,
    capturing: bool,
    available: i32,
    read: i32,
    starts: i32,
}

impl Microphone for Mic {
    fn open(&mut self, _: Option<&[u8]>, _: i32, _: i32) -> bool {
        self.open = true;
        true
    }
    fn close(&mut self) {
        self.open = false;
        self.capturing = false;
    }
    fn start(&mut self) {
        self.capturing = true;
        self.starts += 1;
    }
    fn is_open(&self) -> bool {
        self.open
    }
    fn is_capturing(&self) -> bool {
        self.capturing
    }
    fn available(&self) -> i32 {
        self.available
    }
    fn read(&mut self, out: &mut [i16]) -> i32 {
        let count = (out.len() as i32).min(self.available);
        for sample in &mut out[..count as usize] {
            self.read += 1;
            *sample = self.read as i16;
        }
        self.available -= count;
        count
    }
}

#[test]
fn headers() {
    let header = DataHeader::new(42, 2, 1000, 320, 40);
    let bytes = header.to_bytes();
    assert_eq!(bytes[..4], DATA_MAGIC.to_le_bytes());
    assert_eq!(DataHeader::parse(&bytes), Some(header));
    assert!(header.is_valid() && is_data_packet(&bytes) && !is_control_packet(&bytes));
    assert!(is_control_packet(&CONTROL_MAGIC.to_le_bytes()));
    assert!(!is_data_packet(b"ab"));
}

#[test]
fn a_voice_packet_has_to_have_the_data_it_says_it_has() {
    let read = |says: u16, length: usize| {
        let mut bytes = DataHeader::new(7, 3, 320, 320, says).to_bytes().to_vec();
        bytes.resize(HEADER_SIZE + 10, 0);
        read_data_packet(&bytes[..length]).is_some_and(|h| h.channel == 7 && h.size == says)
    };
    let all = HEADER_SIZE + 10;
    assert!(read(10, all) && read(9, all));
    assert!(!read(11, all) && !read(u16::MAX, all) && !read(0, all));
    assert!(!read(10, all - 1) && !read(10, HEADER_SIZE - 1) && !read(10, 0));
}

#[test]
fn replayer_decodes_and_pulls() {
    let mut notes = Notes::default();
    let mut replayer = Replayer::new(pcm().unwrap(), 8);
    let first = tone(1000);
    let header = DataHeader::new(1, 0, 0, FRAME as u16, (FRAME * 2) as u16);
    assert!(replayer.push_packet(&header, &first, &mut notes));
    assert!(replayer.is_playing() && replayer.buffered() == 1);
    // A new burst before the last frame was pulled.
    let second = tone(4000);
    assert!(replayer.push_packet(&header, &second, &mut notes));
    let mut out = [0; FRAME];
    assert_eq!(replayer.pull(&mut out, &mut notes), FRAME as i32);
    assert_eq!(out[0], 4000);
    assert_eq!(replayer.pull(&mut out, &mut notes), 0);
    assert!(!replayer.is_playing());
    replayer.push_packet(&header, &first, &mut notes);
    replayer.reset();
    assert!(replayer.buffered() == 0 && !replayer.is_playing());
    let lines: Vec<_> = std::iter::from_fn(|| notes.take()).collect();
    assert_eq!(lines[1], (Level::Trace, b"VoN# rx pkt ch=1 n=1 origin=0 dec=320 jb=1".to_vec()));
    assert_eq!(lines[2].1, b"VoN# rx jb origin-reset ch=1");
}

#[test]
fn client_channels() {
    let mut client = Client::default();
    // Without codecs there are none.
    client.create_channel(9);
    let data = tone(1000);
    let header = DataHeader::new(99, 0, 0, FRAME as u16, data.len() as u16);
    assert!(!client.data_packet(&header, &data, false));
    assert_eq!(client.pull(99, &mut [0; FRAME]), 0);
    client.set_factory(Some(Box::new(pcm)));
    client.create_channel(42);
    assert!(client.has_channel(42) && !client.has_channel(9));
    assert_eq!(client.channels().collect::<Vec<_>>(), [42]);
    client.remove_channel(42);
    assert!(!client.has_channel(42));
    // Made by the first packet, unless the player is muted.
    assert!(!client.data_packet(&header, &data, true));
    assert!(!client.has_channel(99));
    assert!(client.data_packet(&header, &data, false));
    let mut out = [0; FRAME];
    assert_eq!(client.pull(99, &mut out), FRAME as i32);
    assert_eq!(out[0], 1000);
    // Up to so many senders.
    for channel in 0..300 {
        client.create_channel(channel);
    }
    let header = DataHeader { channel: 1000, ..header };
    assert!(!client.data_packet(&header, &data, false));
    assert_eq!(client.channels().count(), MAX_CHANNELS);
    assert!(client.has_channel(99) && !client.has_channel(299));
}

#[test]
fn client_sends_what_comes_after_the_press() {
    let mut mic = Mic::default();
    let mut client = Client::default();
    client.set_factory(Some(Box::new(pcm)));
    client.set_sender(77);
    client.set_sink(true);
    assert!(client.open_capture(&mut mic, None, RATE, RATE));
    mic.available = 640;
    client.set_transmit(&mut mic, true, 0);
    assert_eq!((mic.starts, mic.available), (1, 0));
    mic.available = 330;
    let sent = client.update(&mut mic, 1);
    assert_eq!(sent.len(), 1);
    let header = read_data_packet(&sent[0]).unwrap();
    assert_eq!((header.channel, header.origin, header.size), (77, 0, 640));
    // The first sample after the 640 that were dropped.
    assert_eq!(sent[0][HEADER_SIZE..HEADER_SIZE + 2], 641i16.to_le_bytes());
    client.set_transmit(&mut mic, false, 2);
    mic.available = 640;
    client.set_transmit(&mut mic, true, 3);
    assert_eq!((mic.starts, mic.available), (1, 0));
    mic.available = 320;
    let sent = client.update(&mut mic, 4);
    assert_eq!(read_data_packet(&sent[0]).unwrap().origin, 320);
}

#[test]
fn transmit_health() {
    let ms = 1_000_000;
    let mut mic = Mic::default();
    let mut client = Client::default();
    client.set_factory(Some(Box::new(pcm)));
    assert_eq!(client.transmit_health(&mic, 0), Health::Off);
    client.set_transmit(&mut mic, true, 0);
    assert_eq!(client.transmit_health(&mic, 0), Health::NoCapture);
    client.open_capture(&mut mic, None, RATE, RATE);
    client.set_transmit(&mut mic, true, 0);
    mic.available = 640;
    assert!(client.update(&mut mic, 0).is_empty());
    assert_eq!(client.transmit_health(&mic, 0), Health::NotConnected);
    client.set_sender(77);
    client.set_sink(true);
    let start = 1000 * ms;
    client.set_transmit(&mut mic, false, 0);
    client.set_transmit(&mut mic, true, start);
    assert_eq!(client.transmit_health(&mic, start + 100 * ms), Health::Transmitting);
    assert_eq!(client.transmit_health(&mic, start + 900 * ms), Health::Stalled);
    mic.available = 320;
    assert_eq!(client.update(&mut mic, start + 800 * ms).len(), 1);
    assert_eq!(client.transmit_health(&mic, start + 1300 * ms), Health::Transmitting);
    assert_eq!(client.transmit_health(&mic, start + 1301 * ms), Health::Stalled);
    client.set_transmit(&mut mic, false, 0);
    assert_eq!(client.transmit_health(&mic, 0), Health::Off);
}

#[test]
fn test_tone() {
    let mut client = Client::default();
    assert!(client.send_test_tone(2, 100).is_empty());
    client.set_factory(Some(Box::new(pcm)));
    client.set_sender(5);
    client.set_sink(true);
    let sent = client.send_test_tone(2, 100_000);
    assert_eq!(sent.len(), 2);
    assert_eq!(read_data_packet(&sent[1]).unwrap().origin, 320);
    let sample = |i: usize| i16::from_le_bytes([sent[0][HEADER_SIZE + 2 * i], sent[0][22 + 2 * i]]);
    // sin(2 pi 440 * 9 / 16000) * 30000
    assert_eq!(sample(9), 29996);
}

#[test]
fn server_routes() {
    let mut server = Server::default();
    server.set_forwarder(true);
    server.set_routing(1, 2, &[2, 3, 1]);
    assert_eq!(server.data_packet(&packet(1, 2, 0, &[0xab; 10])), [2, 3]);
    // Another chat channel, damaged, cut off.
    assert!(server.data_packet(&packet(1, 3, 0, &[0; 4])).is_empty());
    let mut bad = packet(1, 2, 0, &[0; 4]);
    bad[0] ^= 1;
    assert!(server.data_packet(&bad).is_empty());
    assert!(server.data_packet(&packet(1, 2, 0, &[0; 4])[..24]).is_empty());
    server.remove_player(1);
    assert!(server.data_packet(&packet(1, 2, 0, &[0; 4])).is_empty());
    let lines: Vec<_> = std::iter::from_fn(|| server.notes().take()).collect();
    assert_eq!(lines[0].1, b"VoN# srv route+ sender=1 ch=2 targets=[2,3,1]");
    assert_eq!(lines[4], (Level::Warn, b"VoN srv: invalid packet (24B)".to_vec()));
}

#[test]
fn server_keeps_packets_until_there_is_a_route() {
    let mut server = Server::default();
    server.set_forwarder(true);
    for i in 0..60 {
        assert!(server.data_packet(&packet(1, (i == 3).into(), i, &[1; 4])).is_empty());
    }
    let flush = server.set_routing(1, 0, &[2, 1, 3]);
    assert_eq!(flush.packets.len(), 49);
    assert_eq!(flush.targets, [2, 3]);
    assert_eq!(server.data_packet(&packet(1, 0, 60, &[1; 4])), [2, 3]);
    // A route without targets is none.
    let flush = server.set_routing(1, 0, &[]);
    assert!(flush.packets.is_empty());
    server.data_packet(&packet(1, 0, 61, &[1; 4]));
    assert_eq!(server.set_routing(1, 0, &[4]).packets.len(), 1);
    // Without a forwarder they go nowhere.
    server.set_forwarder(false);
    server.set_routing(1, 0, &[]);
    server.data_packet(&packet(1, 0, 62, &[1; 4]));
    assert_eq!(server.set_routing(1, 0, &[4]), Flush::default());
}

#[test]
fn notes_below_the_level_are_not_kept() {
    let mut server = Server::default();
    server.notes().set_lowest(Level::Info as u8);
    server.set_routing(1, 0, &[2]);
    server.data_packet(b"x");
    assert_eq!(server.notes().take().map(|line| line.0), Some(Level::Warn));
    assert_eq!(server.notes().take(), None);
}
