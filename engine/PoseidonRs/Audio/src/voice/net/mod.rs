//! Voice on the network: `Poseidon/Audio/Voice/VonApp.cpp` and `VonNet.hpp`. What is said is
//! cut into frames, coded and sent ([`Recorder`], [`Client`]); packets of others go into a jitter
//! buffer per speaker ([`Replayer`]); and the server hands each packet on to those who hear its
//! sender ([`Server`]).
//!
//! The codec (Opus in the game) and the microphone stay in C++; they are the traits [`Codec`]
//! and [`Microphone`]. Rust calls them while it works, as it calls OpenAL: the codec has a state
//! of its own for every speaker, so a replayer and its codec belong together. What C++ did with
//! callbacks (sending a packet, forwarding one to a player, logging) is returned instead, and the
//! caller does it.
//!
//! Left out: `VoNSystem`, which only makes and drops a client and a server;
//! `VoNControlPacket`, which only `VonTransport` uses, and that has no users; and the layout of
//! the packets as C++ structs, which C++ keeps for those who build them.

use std::collections::VecDeque;
use std::fmt;
use std::io::Write;

macro_rules! note {
    ($notes:expr, $level:ident, $($text:tt)*) => {
        $notes.note($crate::voice::net::Level::$level, format_args!($($text)*))
    };
}

mod client;
mod server;

pub use client::{Client, Factory, Health, Recorder, Replayer, MAX_CHANNELS};
pub use server::{Flush, Server};

/// `VON_MAGIC_DATA`
pub const DATA_MAGIC: u32 = 0xdada_8fc1;
/// `VON_MAGIC_CTRL`
pub const CONTROL_MAGIC: u32 = 0xc1c1_a027;
/// `VoNDataPacket::HEADER_SIZE`
pub const HEADER_SIZE: usize = 21;

/// `VoNDataPacket` without its data: 21 bytes, little-endian and without padding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DataHeader {
    pub magic: u32,
    /// The player who speaks.
    pub channel: u32,
    /// `VoNChatChannel`, which can be any byte in a packet.
    pub chat: u8,
    /// Number of samples before this frame.
    pub origin: u64,
    /// Decoded.
    pub samples: u16,
    /// Of the coded data that follows.
    pub size: u16,
}

impl DataHeader {
    /// `VoNDataPacket::init`
    pub fn new(sender: u32, chat: u8, origin: u64, samples: u16, size: u16) -> Self {
        Self { magic: DATA_MAGIC, channel: sender, chat, origin, samples, size }
    }

    /// The first [`HEADER_SIZE`] bytes, whatever they are.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; HEADER_SIZE] = bytes.get(..HEADER_SIZE)?.try_into().ok()?;
        let take = |at: usize, size: usize| {
            bytes[at..at + size]
                .iter()
                .rev()
                .fold(0u64, |value, &byte| value << 8 | u64::from(byte))
        };
        Some(Self {
            magic: take(0, 4) as u32,
            channel: take(4, 4) as u32,
            chat: bytes[8],
            origin: take(9, 8),
            samples: take(17, 2) as u16,
            size: take(19, 2) as u16,
        })
    }

    pub fn to_bytes(&self) -> [u8; HEADER_SIZE] {
        let mut bytes = [0; HEADER_SIZE];
        bytes[..4].copy_from_slice(&self.magic.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.channel.to_le_bytes());
        bytes[8] = self.chat;
        bytes[9..17].copy_from_slice(&self.origin.to_le_bytes());
        bytes[17..19].copy_from_slice(&self.samples.to_le_bytes());
        bytes[19..].copy_from_slice(&self.size.to_le_bytes());
        bytes
    }

    /// `VoNDataPacket::isValid`
    pub fn is_valid(&self) -> bool {
        self.magic == DATA_MAGIC && self.size > 0
    }
}

fn magic(packet: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(packet.get(..4)?.try_into().ok()?))
}

/// `vonIsDataPacket`
pub fn is_data_packet(packet: &[u8]) -> bool {
    magic(packet) == Some(DATA_MAGIC)
}

/// `vonIsControlPacket`
pub fn is_control_packet(packet: &[u8]) -> bool {
    magic(packet) == Some(CONTROL_MAGIC)
}

/// `vonReadDataPacket`: the header of a data packet from the network, if it is one and all the
/// data it speaks of came with it.
pub fn read_data_packet(packet: &[u8]) -> Option<DataHeader> {
    let header = DataHeader::parse(packet)?;
    (header.is_valid() && usize::from(header.size) <= packet.len() - HEADER_SIZE).then_some(header)
}

/// The data packet that the sender sends.
fn data_packet(header: DataHeader, data: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(HEADER_SIZE + data.len());
    packet.extend_from_slice(&header.to_bytes());
    packet.extend_from_slice(data);
    packet
}

/// `VoNCodec`, of one stream: coders keep a state from frame to frame.
pub trait Codec {
    /// Codes the samples to `out`. Returns how many bytes, 0 if it failed.
    fn encode(&mut self, pcm: &[i16], out: &mut [u8]) -> i32;
    /// Decodes `data` to `pcm`. Returns how many samples, 0 if it failed.
    fn decode(&mut self, data: &[u8], pcm: &mut [i16]) -> i32;
    /// In samples.
    fn frame_size(&self) -> i32;
    fn sample_rate(&self) -> i32;
    /// Of a coded frame, in bytes.
    fn max_encoded_size(&self) -> i32;
}

/// `PCMCodec`: samples as they are, for tests.
pub struct Pcm {
    sample_rate: i32,
    frame: i32,
}

impl Pcm {
    pub fn new(sample_rate: i32) -> Self {
        Self { sample_rate, frame: sample_rate / 50 }
    }

    fn frame(&self) -> usize {
        self.frame.max(0) as usize
    }
}

impl Codec for Pcm {
    fn encode(&mut self, pcm: &[i16], out: &mut [u8]) -> i32 {
        if pcm.len() != self.frame() || pcm.len() * 2 > out.len() {
            return 0;
        }
        for (to, sample) in out.chunks_exact_mut(2).zip(pcm) {
            to.copy_from_slice(&sample.to_le_bytes());
        }
        (pcm.len() * 2) as i32
    }

    fn decode(&mut self, data: &[u8], pcm: &mut [i16]) -> i32 {
        let frame = self.frame();
        let Some(pcm) = pcm.get_mut(..frame) else { return 0 };
        if data.len() >= frame * 2 {
            for (sample, from) in pcm.iter_mut().zip(data.chunks_exact(2)) {
                *sample = i16::from_le_bytes([from[0], from[1]]);
            }
        } else {
            // Silence in place of what was lost.
            pcm.fill(0);
        }
        self.frame
    }

    fn frame_size(&self) -> i32 {
        self.frame
    }
    fn sample_rate(&self) -> i32 {
        self.sample_rate
    }
    fn max_encoded_size(&self) -> i32 {
        self.frame * 2
    }
}

/// `VoNCapture`, which C++ keeps.
pub trait Microphone {
    fn open(&mut self, device: Option<&[u8]>, sample_rate: i32, buffer_samples: i32) -> bool;
    fn close(&mut self);
    fn start(&mut self);
    fn is_open(&self) -> bool;
    fn is_capturing(&self) -> bool;
    /// Samples that can be read.
    fn available(&self) -> i32;
    /// Returns how many samples it wrote to the beginning of `out`.
    fn read(&mut self, out: &mut [i16]) -> i32;
}

/// The levels of spdlog that the C++ uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    /// As spdlog writes it.
    pub fn name(self) -> &'static str {
        ["trace", "debug", "info", "warning", "error"][self as usize]
    }
}

/// What C++ wrote to the log of `Audio`, until the caller takes it.
#[derive(Default)]
pub struct Notes {
    /// Lines below it are not written: spdlog's level.
    lowest: u8,
    lines: VecDeque<(Level, Vec<u8>)>,
    /// The last line of [`Notes::next_kept`].
    current: Vec<u8>,
}

impl Notes {
    /// The lowest level that is kept; 5 and more keep none.
    pub fn set_lowest(&mut self, lowest: u8) {
        self.lowest = lowest;
    }

    pub fn wants(&self, level: Level) -> bool {
        level as u8 >= self.lowest
    }

    fn note(&mut self, level: Level, text: fmt::Arguments) {
        if self.wants(level) {
            let mut line = Vec::new();
            // Writing to a Vec does not fail.
            let _ = line.write_fmt(text);
            self.push(level, line);
        }
    }

    fn push(&mut self, level: Level, line: Vec<u8>) {
        self.lines.push_back((level, line));
    }

    pub fn take(&mut self) -> Option<(Level, Vec<u8>)> {
        self.lines.pop_front()
    }

    /// As [`Notes::take`], but the line stays here until the next call.
    pub fn next_kept(&mut self) -> Option<(Level, &[u8])> {
        let (level, line) = self.lines.pop_front()?;
        self.current = line;
        Some((level, &self.current))
    }
}

/// `TrapSample`: of the lines about every packet, the first few of a stream and then every 50th.
fn sample(count: u32) -> bool {
    count <= 3 || count % 50 == 0
}

#[cfg(test)]
mod tests;
