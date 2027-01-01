//! Comparisons of `poseidon_audio::voice::net`; the C++ side is in `oracle/ops/voice_net.cpp`.

use std::fmt::Write;
use std::path::Path;

use poseidon_audio::voice::net::{
    is_control_packet, is_data_packet, read_data_packet, Client, Codec, DataHeader, Microphone,
    Notes, Replayer, Server, CONTROL_MAGIC, DATA_MAGIC, HEADER_SIZE,
};

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

const FRAME: i32 = 8;
const RATE: i32 = 16000;

struct Script<'a> {
    data: &'a [u8],
}

impl<'a> Script<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data }
    }
    fn done(&self) -> bool {
        self.data.is_empty()
    }
    fn byte(&mut self) -> i32 {
        let Some((&first, rest)) = self.data.split_first() else { return 0 };
        self.data = rest;
        first.into()
    }
    fn flag(&mut self) -> bool {
        self.byte() % 2 != 0
    }
    fn below(&mut self, limit: i32) -> i32 {
        self.byte() % limit
    }
    fn bits(&mut self) -> u32 {
        (0..4).fold(0, |bits, i| bits | (self.byte() as u32) << (8 * i))
    }
}

fn random_scripts(lengths: &[usize]) -> Vec<Vec<u8>> {
    lengths
        .iter()
        .enumerate()
        .map(|(i, &length)| {
            let mut rng = Rng::new((i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let narrow = i % 3 == 1;
            (0..length)
                .map(|_| if narrow { rng.below(64) as u8 } else { rng.next() as u8 })
                .collect()
        })
        .collect()
}

fn text(out: &mut Dump, key: &str, value: &str) {
    out.text(key, value.as_bytes());
}

struct TestCodec;

impl Codec for TestCodec {
    fn encode(&mut self, pcm: &[i16], out: &mut [u8]) -> i32 {
        if pcm.len() != FRAME as usize || out.len() < (FRAME * 2) as usize {
            return 0;
        }
        if !pcm.is_empty() && pcm[0] == -32768 {
            return 0;
        }
        for (i, &s) in pcm.iter().enumerate() {
            let v = s as u16;
            out[i * 2] = (v & 0xff) as u8;
            out[i * 2 + 1] = (v >> 8) as u8;
        }
        FRAME * 2
    }

    fn decode(&mut self, data: &[u8], pcm: &mut [i16]) -> i32 {
        if pcm.len() < FRAME as usize {
            return 0;
        }
        if data.len() == 1 && data[0] == 0xee {
            return 0;
        }
        if data.len() >= (FRAME * 2) as usize {
            for (i, slot) in pcm.iter_mut().take(FRAME as usize).enumerate() {
                let v = u16::from(data[i * 2]) | (u16::from(data[i * 2 + 1]) << 8);
                *slot = v as i16;
            }
        } else {
            pcm[..FRAME as usize].fill(0);
        }
        FRAME
    }

    fn frame_size(&self) -> i32 {
        FRAME
    }
    fn sample_rate(&self) -> i32 {
        RATE
    }
    fn max_encoded_size(&self) -> i32 {
        FRAME * 2
    }
}

struct NoopMic;

impl Microphone for NoopMic {
    fn open(&mut self, _device: Option<&[u8]>, _sample_rate: i32, _buffer_samples: i32) -> bool {
        false
    }
    fn close(&mut self) {}
    fn start(&mut self) {}
    fn is_open(&self) -> bool {
        false
    }
    fn is_capturing(&self) -> bool {
        false
    }
    fn available(&self) -> i32 {
        0
    }
    fn read(&mut self, _out: &mut [i16]) -> i32 {
        0
    }
}

fn hex_bytes(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len() * 2);
    for &b in data {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn samples(pcm: &[i16]) -> String {
    pcm.iter().map(i16::to_string).collect::<Vec<_>>().join(" ")
}

fn make_packet(sender: u32, chat: u8, origin: u64, frame: u16, payload: &[u8]) -> Vec<u8> {
    let hdr = DataHeader::new(sender, chat, origin, frame, payload.len() as u16);
    let mut raw = Vec::with_capacity(HEADER_SIZE + payload.len());
    raw.extend_from_slice(&hdr.to_bytes());
    raw.extend_from_slice(payload);
    raw
}

fn dump_header(hdr: &DataHeader) -> String {
    format!(
        "{} {} {} {} {} {}",
        hdr.magic, hdr.channel, hdr.chat, hdr.origin, hdr.samples, hdr.size
    )
}

fn dump_client_channels(out: &mut Dump, client: &Client) {
    let chs: Vec<String> = client.channels().map(|c| c.to_string()).collect();
    text(out, "ch", &chs.join(","));
}

fn b(v: bool) -> u8 {
    u8::from(v)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script::new(data);

    let mut server = Server::default();
    server.set_forwarder(true);

    let mut client = Client::default();
    let mut mic = NoopMic;
    let mut last_rx_ch = 0u32;

    let mut replayer = Replayer::new(Box::new(TestCodec), 4);
    let mut notes = Notes::default();

    let mut next_origin = 0u64;
    let mut next_flood_ch = 1u32;
    let mut muted_mask = 0u32;

    while !script.done() {
        let op = script.below(25);
        match op {
            0 => {
                let kind = script.below(5);
                let len = script.below(42) as usize;
                let mut raw: Vec<u8> = (0..len).map(|_| script.byte() as u8).collect();
                if kind == 1 && len >= 4 {
                    raw[..4].copy_from_slice(&DATA_MAGIC.to_le_bytes());
                } else if kind == 2 && len >= 4 {
                    raw[..4].copy_from_slice(&CONTROL_MAGIC.to_le_bytes());
                } else if kind == 3 && len >= HEADER_SIZE {
                    let sz = script.below(32) as usize;
                    let sender = script.below(8) as u32;
                    let chat = script.below(7) as u8;
                    let orig = u64::from(script.bits());
                    raw = make_packet(sender, chat, orig, FRAME as u16, &vec![0x5a; sz]);
                }
                let hdr = read_data_packet(&raw);
                let mut line = format!(
                    "{} {} {}",
                    b(is_data_packet(&raw)),
                    b(is_control_packet(&raw)),
                    b(hdr.is_some())
                );
                if let Some(h) = hdr {
                    let _ = write!(line, " {}", dump_header(&h));
                }
                text(out, "pkt", &line);
            }
            1 => {
                let has_forwarder = script.flag();
                server.set_forwarder(has_forwarder);
                out.int("sfwd_on", i64::from(has_forwarder));
            }
            2 => {
                let sender = script.below(6) as u32;
                let chat = script.below(5) as u8;
                let n = script.below(5);
                let targets: Vec<u32> = (0..n).map(|_| script.below(6) as u32).collect();
                let flush = server.set_routing(sender, chat, &targets);
                out.int("sroute_n", (flush.packets.len() * flush.targets.len()) as i64);
                for p in &flush.packets {
                    let hex = hex_bytes(p);
                    for &t in &flush.targets {
                        text(out, "sfwd", &format!("{t} {hex}"));
                    }
                }
            }
            3 | 4 => {
                let sender = script.below(6) as u32;
                let chat = script.below(5) as u8;
                let sz = (1 + script.below(16)) as usize;
                let payload: Vec<u8> = (0..sz).map(|_| script.byte() as u8).collect();
                let raw = make_packet(sender, chat, next_origin, FRAME as u16, &payload);
                next_origin += FRAME as u64;
                let targets = server.data_packet(&raw);
                out.int("sdata_n", targets.len() as i64);
                let hex = hex_bytes(&raw);
                for t in targets {
                    text(out, "sfwd", &format!("{t} {hex}"));
                }
            }
            5 => {
                let len = script.below(28) as usize;
                let raw: Vec<u8> = (0..len).map(|_| script.byte() as u8).collect();
                let targets = server.data_packet(&raw);
                out.int("sbad_n", targets.len() as i64);
            }
            6 => {
                let sender = script.below(4) as u32;
                let chat = script.below(5) as u8;
                for i in 0..55u64 {
                    let raw = make_packet(sender, chat, i * FRAME as u64, FRAME as u16, &[i as u8]);
                    let _ = server.data_packet(&raw);
                }
                out.int("spend_burst", 55);
            }
            7 => {
                let sender = script.below(6) as u32;
                server.remove_player(sender);
                out.int("srem", i64::from(sender));
            }
            8 => {
                let has_factory = script.flag();
                if has_factory {
                    client.set_factory(Some(Box::new(|| Some(Box::new(TestCodec)))));
                } else {
                    client.set_factory(None);
                }
                out.int("cfac", i64::from(has_factory));
            }
            9 => {
                let sid = script.below(5) as u32;
                let chat = script.below(5) as u8;
                let has_sink = script.flag();
                client.set_sender(sid);
                client.set_chat(chat);
                client.set_sink(has_sink);
                text(out, "ccfg", &format!("{sid} {chat} {}", b(has_sink)));
            }
            10 | 11 => {
                let ch = script.below(6) as u32;
                let chat = script.below(5) as u8;
                let fail_dec = script.below(10) == 0;
                let payload = if fail_dec {
                    vec![0xee]
                } else {
                    vec![script.byte() as u8; (FRAME * 2) as usize]
                };
                let orig = if script.below(6) == 0 { 0 } else { next_origin };
                next_origin += FRAME as u64;
                let hdr = DataHeader::new(ch, chat, orig, FRAME as u16, payload.len() as u16);
                let muted = (muted_mask & (1u32 << ch)) != 0;
                let ok = client.data_packet(&hdr, &payload, muted);
                let rx_callbacks = i32::from(ok);
                if ok {
                    last_rx_ch = ch;
                }
                text(out, "crx", &format!("{rx_callbacks} {last_rx_ch}"));
                dump_client_channels(out, &client);
            }
            12 => {
                let ch = script.below(6) as u32;
                let mut pcm = [0i16; (FRAME + 2) as usize];
                let max = script.below(FRAME + 3) as usize;
                let got = client.pull(ch, &mut pcm[..max]);
                text(out, "cpull", &format!("{got} {}", samples(&pcm[..FRAME as usize])));
            }
            13 => {
                let ch = script.below(6) as u32;
                client.create_channel(ch);
                out.int("chas", i64::from(client.has_channel(ch)));
                dump_client_channels(out, &client);
            }
            14 => {
                let ch = script.below(6) as u32;
                client.remove_channel(ch);
                out.int("chas", i64::from(client.has_channel(ch)));
                dump_client_channels(out, &client);
            }
            15 => {
                for _ in 0..30 {
                    client.create_channel(next_flood_ch);
                    next_flood_ch += 1;
                }
                out.int("ccount", client.channels().count() as i64);
            }
            16 => {
                let frames = script.below(5) - 1;
                let amp = script.byte() * 200;
                let sent = client.send_test_tone(frames, amp);
                out.int("ctone", sent.len() as i64);
                for p in &sent {
                    text(out, "csent", &hex_bytes(p));
                }
            }
            17 => {
                let on = script.flag();
                client.set_transmit(&mut mic, on, 0);
                let delta_ms = if script.below(3) == 0 {
                    0
                } else if script.below(2) == 0 {
                    400
                } else {
                    700
                };
                let health = client.transmit_health(&mic, delta_ms * 1_000_000);
                text(out, "ctx", &format!("{} {}", b(client.is_transmitting()), health as u8));
            }
            18 | 19 => {
                let ch = script.below(4) as u32;
                let fail_dec = script.below(8) == 0;
                let payload = if fail_dec {
                    vec![0xee]
                } else {
                    let v = script.byte();
                    let mut p = vec![0u8; (FRAME * 2) as usize];
                    for i in 0..FRAME as usize {
                        let s = (v * 10 + i as i32) as u16;
                        p[i * 2] = (s & 0xff) as u8;
                        p[i * 2 + 1] = (s >> 8) as u8;
                    }
                    p
                };
                let orig = if script.below(5) == 0 { 0 } else { next_origin };
                next_origin += if script.below(4) == 0 { 2 } else { 1 } * FRAME as u64;
                let hdr = DataHeader::new(ch, 0, orig, FRAME as u16, payload.len() as u16);
                let ok = replayer.push_packet(&hdr, &payload, &mut notes);
                text(
                    out,
                    "rpush",
                    &format!("{} {} {}", b(ok), b(replayer.is_playing()), replayer.buffered()),
                );
            }
            20 | 21 => {
                let mut pcm = [0i16; (FRAME + 2) as usize];
                let max = script.below(FRAME + 3) as usize;
                let got = replayer.pull(&mut pcm[..max], &mut notes);
                text(
                    out,
                    "rpull",
                    &format!(
                        "{got} {} {} {}",
                        b(replayer.is_playing()),
                        replayer.buffered(),
                        samples(&pcm[..FRAME as usize])
                    ),
                );
            }
            22 => {
                replayer.reset();
                text(
                    out,
                    "rreset",
                    &format!("{} {}", b(replayer.is_playing()), replayer.buffered()),
                );
            }
            23 => {
                let ch = script.below(6) as u32;
                let muted = script.flag();
                if muted {
                    muted_mask |= 1u32 << ch;
                } else {
                    muted_mask &= !(1u32 << ch);
                }
                text(out, "cmute", &format!("{ch} {}", b(muted)));
            }
            _ => {
                if next_flood_ch > 1 {
                    next_flood_ch -= 1;
                    client.remove_channel(next_flood_ch);
                }
                out.int("ccount", client.channels().count() as i64);
            }
        }
    }
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut s = random_scripts(&[120, 240, 400, 600]);
    // Dedicated seed exercising MAX_CHANNELS (>256) and pending overflow + removePlayer.
    let mut edge = Vec::new();
    // Enable factory (op 8)
    edge.extend_from_slice(&[8, 1]);
    // 10 flood bursts of 30 channels each (300 > MAX_CHANNELS=256)
    edge.resize(edge.len() + 10, 15);
    // Remove a few channels and create again
    edge.extend_from_slice(&[24, 24, 15]);
    // Mute channel 2, receive on 2 (dropped), unmute 2, receive on 2 (accepted)
    edge.extend_from_slice(&[23, 2, 1, 10, 2, 0, 0, 42, 0, 23, 2, 0, 10, 2, 0, 0, 42, 0]);
    // Pending overflow for sender 1, then removePlayer(1), then setRouting(1)
    edge.extend_from_slice(&[6, 1, 0, 7, 1, 2, 1, 0, 2, 2, 3]);
    // Pending overflow for sender 2, then setRouting(2) to flush
    edge.extend_from_slice(&[6, 2, 1, 2, 2, 1, 3, 2, 3, 4]);
    // sendTestTone with sender=1, sink=1
    edge.extend_from_slice(&[9, 1, 2, 1, 16, 4, 120]);
    s.push(edge);
    Ok(s)
}

pub const VOICE_NET: Op = Op { name: "voice_net", extension: "bin", seeds, prepare: no_setup, run };

pub const OPS: &[Op] = &[VOICE_NET];
