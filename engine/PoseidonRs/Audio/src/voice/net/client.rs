//! `VoNRecorder`, `VoNReplayer` and `VoNClient`.

use std::collections::BTreeMap;

use super::{data_packet, sample, Codec, DataHeader, Level, Microphone, Notes};
use crate::voice::jitter::{JitterBuffer, Pull, Push};

/// Makes a codec for each stream: `VoNClient::setCodecFactory`.
pub type Factory = Box<dyn FnMut() -> Option<Box<dyn Codec>>>;

/// `VoNClient::MAX_CHANNELS`: senders heard at once, far more than players in a game.
pub const MAX_CHANNELS: usize = 256;

/// Samples are counted with the steady clock of C++, in nanoseconds.
const STALL_WINDOW: i64 = 500_000_000;

fn size(count: i32) -> usize {
    usize::try_from(count).unwrap_or(0)
}

/// `VoNRecorder`: takes frames from the microphone and makes packets of them.
pub struct Recorder {
    captured: Vec<i16>,
    encoded: Vec<u8>,
    origin: u64,
    recording: bool,
}

impl Recorder {
    pub fn new(codec: &dyn Codec) -> Self {
        Self {
            captured: vec![0; size(codec.frame_size())],
            encoded: vec![0; size(codec.max_encoded_size())],
            origin: 0,
            recording: false,
        }
    }

    /// Makes `packet` of the next frame. False, and `packet` as it was, if there is none.
    pub fn update(
        &mut self,
        codec: &mut dyn Codec,
        mic: &mut dyn Microphone,
        sender: u32,
        chat: u8,
        packet: &mut Vec<u8>,
        notes: &mut Notes,
    ) -> bool {
        if !self.recording || !mic.is_capturing() {
            return false;
        }
        let frame = codec.frame_size();
        if mic.available() < frame {
            return false;
        }
        // DIVERGENCE: C++ lets a codec whose frames grew since read behind the buffer, and passes
        // a negative size on to the microphone. Codecs keep their size, and it is positive.
        let room = size(frame).min(self.captured.len());
        let got = mic.read(&mut self.captured[..room]);
        if got != frame || size(got) > room {
            return false;
        }
        let pcm = &self.captured[..size(got)];
        let encoded = codec.encode(pcm, &mut self.encoded);
        if encoded <= 0 {
            note!(notes, Warn, "VoN: encode failed (got={got} samples)");
            return false;
        }
        // DIVERGENCE: C++ reads behind its buffer if a codec says it wrote more than fits.
        let data = &self.encoded[..size(encoded).min(self.encoded.len())];
        let header = DataHeader::new(sender, chat, self.origin, got as u16, encoded as u16);
        *packet = data_packet(header, data);
        self.origin = self.origin.wrapping_add(got as u64);
        let origin = header.origin;
        note!(notes, Trace, "VoN: encoded frame origin={origin} samples={got} bytes={encoded}");
        true
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }
    pub fn set_recording(&mut self, on: bool) {
        self.recording = on;
    }
    /// That were sent.
    pub fn total_samples(&self) -> u64 {
        self.origin
    }
}

/// `VoNReplayer`: decodes the packets of one speaker into a jitter buffer.
pub struct Replayer {
    codec: Box<dyn Codec>,
    jitter: JitterBuffer,
    decoded: Vec<i16>,
    playing: bool,
    /// For the log: the stream, how many packets came since it began, and how many were dropped.
    channel: u32,
    received: u32,
    drops: u32,
}

impl Replayer {
    /// `capacity` frames; the client takes 8.
    pub fn new(codec: Box<dyn Codec>, capacity: i32) -> Self {
        let frame = codec.frame_size();
        Self {
            jitter: JitterBuffer::new(capacity, frame),
            decoded: vec![0; size(frame)],
            codec,
            playing: false,
            channel: 0,
            received: 0,
            drops: 0,
        }
    }

    /// `data` is what follows the header, as long as it says. False if it cannot be decoded.
    pub fn push_packet(&mut self, header: &DataHeader, data: &[u8], notes: &mut Notes) -> bool {
        let (channel, origin) = (header.channel, header.origin);
        self.channel = channel;
        let decoded = self.codec.decode(data, &mut self.decoded);
        if decoded <= 0 {
            note!(notes, Warn, "VoN# rx decode-fail ch={channel} bytes={}", header.size);
            return false;
        }
        if origin == 0 && self.jitter.started() {
            self.jitter.reset();
            note!(notes, Debug, "VoN# rx jb origin-reset ch={channel}");
        }
        // DIVERGENCE: C++ reads behind its buffer if a codec says it decoded more than fits. That
        // many samples are never a frame.
        let result = match self.decoded.get(..size(decoded)) {
            Some(pcm) => self.jitter.push(origin, pcm),
            None => Push::BadSize,
        };
        if result == Push::Resync {
            note!(notes, Debug, "VoN# rx jb RESYNC ch={channel} origin={origin} cursor-was-behind");
        } else if result != Push::Accepted {
            self.drops = self.drops.wrapping_add(1);
            if sample(self.drops) {
                let (cursor, buffered) = (self.jitter.next_origin(), self.jitter.buffered());
                note!(
                    notes,
                    Warn,
                    "VoN# rx jb DROP({}) ch={channel} origin={origin} cursor={cursor} \
                     buffered={buffered} drops={}",
                    result as u8,
                    self.drops
                );
            }
        }
        if !self.playing {
            let buffered = self.jitter.buffered();
            note!(notes, Trace, "VoN# rx stream-start ch={channel} origin={origin} jb={buffered}");
        }
        self.playing = true;
        self.received = self.received.wrapping_add(1);
        if sample(self.received) {
            let (count, buffered) = (self.received, self.jitter.buffered());
            note!(
                notes,
                Trace,
                "VoN# rx pkt ch={channel} n={count} origin={origin} dec={decoded} jb={buffered}"
            );
        }
        true
    }

    /// Writes the next frame to the beginning of `out`. Returns how many samples, 0 if there is
    /// none or no room for it.
    pub fn pull(&mut self, out: &mut [i16], notes: &mut Notes) -> i32 {
        let count = match self.jitter.pull(out) {
            Pull::Nothing => 0,
            Pull::Frame | Pull::Silence => self.jitter.frame_size() as i32,
        };
        if count == 0 && self.jitter.buffered() == 0 && self.playing {
            self.playing = false;
            let (channel, received, gaps) = (self.channel, self.received, self.jitter.gaps());
            note!(
                notes,
                Trace,
                "VoN# rx stream-dry ch={channel} rxPkts={received} underruns={gaps}"
            );
            self.received = 0;
        }
        count
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }
    /// Frames that wait.
    pub fn buffered(&self) -> usize {
        self.jitter.buffered()
    }
    pub fn reset(&mut self) {
        self.jitter.reset();
        self.playing = false;
    }
}

/// `VoNTransmitHealth`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Health {
    /// Push-to-talk is released.
    Off,
    Transmitting,
    /// No microphone or no recorder.
    NoCapture,
    /// No player number, or nowhere to send to.
    NotConnected,
    /// Nothing was sent for a while.
    Stalled,
}

/// `VoNClient`: one recorder, and a replayer for each player who speaks.
///
/// Times are of the steady clock in nanoseconds. Packets to send are returned; C++ called its
/// sink for each, and noted the time after each.
#[derive(Default)]
pub struct Client {
    factory: Option<Factory>,
    has_sink: bool,
    recorder: Option<(Recorder, Box<dyn Codec>)>,
    /// C++ lists them in the order of its hash table.
    replayers: BTreeMap<u32, Replayer>,
    sender: u32,
    chat: u8,
    test_tone_origin: u64,
    transmit_requested: bool,
    transmit_start: i64,
    last_packet: i64,
    /// For the log.
    burst_packets: u32,
    blocked_logged: bool,
    mute_drops: u32,
    notes: Notes,
}

impl Client {
    pub fn set_factory(&mut self, factory: Option<Factory>) {
        self.factory = factory;
    }
    /// The player number.
    pub fn set_sender(&mut self, sender: u32) {
        self.sender = sender;
    }
    pub fn set_chat(&mut self, chat: u8) {
        self.chat = chat;
    }
    /// Whether the packets that are returned go anywhere.
    pub fn set_sink(&mut self, has_sink: bool) {
        self.has_sink = has_sink;
    }

    pub fn notes(&mut self) -> &mut Notes {
        &mut self.notes
    }

    fn make_codec(&mut self) -> Option<Box<dyn Codec>> {
        self.factory.as_mut().and_then(|factory| factory())
    }

    /// `openCapture`
    pub fn open_capture(
        &mut self,
        mic: &mut dyn Microphone,
        device: Option<&[u8]>,
        sample_rate: i32,
        buffer_samples: i32,
    ) -> bool {
        if !mic.open(device, sample_rate, buffer_samples) {
            if self.notes.wants(Level::Error) {
                // The name as it is, in the code page of the system.
                let mut line = b"VoN: capture open failed (device=".to_vec();
                line.extend_from_slice(device.unwrap_or(b"default"));
                line.extend(format!(" rate={sample_rate} buf={buffer_samples})").bytes());
                self.notes.push(Level::Error, line);
            }
            return false;
        }
        if self.factory.is_some() {
            // DIVERGENCE: C++ crashes if the factory makes no codec.
            self.recorder = self.make_codec().map(|codec| (Recorder::new(codec.as_ref()), codec));
        }
        let recorder = self.recorder.is_some();
        note!(
            self.notes,
            Debug,
            "VoN: capture opened (rate={sample_rate} buf={buffer_samples}) recorder={recorder}"
        );
        true
    }

    pub fn close_capture(&mut self, mic: &mut dyn Microphone) {
        self.recorder = None;
        mic.close();
    }

    fn origin(&self) -> u64 {
        self.recorder.as_ref().map_or(0, |(recorder, _)| recorder.total_samples())
    }

    /// Push-to-talk.
    pub fn set_transmit(&mut self, mic: &mut dyn Microphone, on: bool, now: i64) {
        if on && !mic.is_capturing() {
            mic.start();
        }
        // The microphone keeps going between presses. What it has is from before this one.
        let drained = if on { drain(mic) } else { 0 };
        if on && !self.transmit_requested {
            self.transmit_start = now;
            self.burst_packets = 0;
            self.blocked_logged = false;
        }
        self.transmit_requested = on;
        if let Some((recorder, _)) = &mut self.recorder {
            recorder.set_recording(on);
        }
        let (sender, origin) = (self.sender, self.origin());
        if on {
            let (open, capturing) = (mic.is_open(), mic.is_capturing());
            let (sink, recorder) = (self.has_sink, self.recorder.is_some());
            note!(
                self.notes,
                Debug,
                "VoN# tx ON sender={sender} capOpen={open} capturing={capturing} \
                 drained={drained} origin={origin} sink={sink} rec={recorder}"
            );
        } else {
            let burst = self.burst_packets;
            note!(
                self.notes,
                Debug,
                "VoN# tx OFF sender={sender} burstPkts={burst} origin={origin}"
            );
        }
    }

    pub fn is_transmitting(&self) -> bool {
        self.recorder.as_ref().is_some_and(|(recorder, _)| recorder.is_recording())
    }

    /// `transmitHealthAt`
    pub fn transmit_health(&self, mic: &dyn Microphone, now: i64) -> Health {
        if !self.transmit_requested {
            return Health::Off;
        }
        if self.recorder.is_none() || !mic.is_open() {
            return Health::NoCapture;
        }
        if self.sender == 0 || !self.has_sink {
            return Health::NotConnected;
        }
        // Some time from the press, then a packet must have gone recently.
        let newest = self.last_packet.max(self.transmit_start);
        if now.wrapping_sub(newest) > STALL_WINDOW {
            return Health::Stalled;
        }
        Health::Transmitting
    }

    /// `onDataPacket`: a packet of another player, with the data that follows its header. True
    /// if it was taken, for `gVonReceiveCallback`.
    pub fn data_packet(&mut self, header: &DataHeader, data: &[u8], muted: bool) -> bool {
        let channel = header.channel;
        // Before it is decoded, so that it neither plays nor counts.
        if muted {
            self.mute_drops = self.mute_drops.wrapping_add(1);
            if sample(self.mute_drops) {
                let drops = self.mute_drops;
                note!(self.notes, Debug, "VoN# rx MUTED ch={channel} drops={drops}");
            }
            return false;
        }
        if !self.replayers.contains_key(&channel) {
            if self.replayers.len() >= MAX_CHANNELS {
                return false;
            }
            if self.factory.is_none() {
                note!(self.notes, Warn, "VoN# rx NO-CODEC-FACTORY ch={channel}");
                return false;
            }
            // DIVERGENCE: C++ crashes if the factory makes no codec.
            let Some(codec) = self.make_codec() else { return false };
            self.replayers.insert(channel, Replayer::new(codec, 8));
            note!(self.notes, Debug, "VoN# rx replayer-created ch={channel}");
        }
        let replayer = self.replayers.get_mut(&channel).expect("made above");
        replayer.push_packet(header, data, &mut self.notes)
    }

    /// Once a frame: what the microphone has, as packets to send.
    pub fn update(&mut self, mic: &mut dyn Microphone, now: i64) -> Vec<Vec<u8>> {
        let mut sent = Vec::new();
        let Some((recorder, codec)) = &mut self.recorder else { return sent };
        if !recorder.is_recording() {
            return sent;
        }
        // Packets of player 0 could never be routed.
        if self.sender == 0 || !self.has_sink {
            if !self.blocked_logged {
                let (sender, sink) = (self.sender, self.has_sink);
                note!(self.notes, Warn, "VoN# tx BLOCKED sender={sender} sink={sink}");
                self.blocked_logged = true;
            }
            return sent;
        }
        let mut packet = Vec::new();
        while recorder.update(
            codec.as_mut(),
            mic,
            self.sender,
            self.chat,
            &mut packet,
            &mut self.notes,
        ) {
            self.last_packet = now;
            self.burst_packets = self.burst_packets.wrapping_add(1);
            if sample(self.burst_packets) {
                let header = DataHeader::parse(&packet).expect("a whole header");
                let (sender, count, origin) = (self.sender, self.burst_packets, header.origin);
                note!(
                    self.notes,
                    Trace,
                    "VoN# tx pkt sender={sender} n={count} origin={origin} bytes={} ch={}",
                    header.size,
                    header.chat
                );
            }
            sent.push(packet.clone());
        }
        sent
    }

    /// `sendTestTone`: so many frames of a tone of 440 Hz, coded by a codec of their own.
    pub fn send_test_tone(&mut self, frames: i32, amplitude: i32) -> Vec<Vec<u8>> {
        let mut sent = Vec::new();
        if self.factory.is_none() || !self.has_sink || self.sender == 0 || frames <= 0 {
            return sent;
        }
        let Some(mut codec) = self.make_codec() else { return sent };
        let frame = codec.frame_size();
        let mut pcm = vec![0i16; size(frame)];
        let mut encoded = vec![0u8; size(codec.max_encoded_size())];
        let amplitude = amplitude.clamp(1, 30000);
        for _ in 0..frames {
            for (i, sample) in pcm.iter_mut().enumerate() {
                let phase = self.test_tone_origin.wrapping_add(i as u64) as f64
                    * 2.0
                    * std::f64::consts::PI
                    * 440.0
                    / f64::from(codec.sample_rate());
                *sample = (phase.sin() * f64::from(amplitude)) as i16;
            }
            let bytes = codec.encode(&pcm, &mut encoded);
            if bytes <= 0 {
                break;
            }
            let header = DataHeader::new(
                self.sender,
                self.chat,
                self.test_tone_origin,
                frame as u16,
                bytes as u16,
            );
            // DIVERGENCE: as in `Recorder::update`.
            sent.push(data_packet(header, &encoded[..size(bytes).min(encoded.len())]));
            self.test_tone_origin = self.test_tone_origin.wrapping_add(frame as u64);
        }
        let (count, sender) = (sent.len(), self.sender);
        note!(self.notes, Debug, "VoN: sent {count} synthetic test frames (player={sender})");
        sent
    }

    /// `pullSpeaker`: the next frame of a player, as [`Replayer::pull`].
    pub fn pull(&mut self, channel: u32, out: &mut [i16]) -> i32 {
        match self.replayers.get_mut(&channel) {
            Some(replayer) => replayer.pull(out, &mut self.notes),
            None => 0,
        }
    }

    /// Expects someone to speak.
    pub fn create_channel(&mut self, channel: u32) {
        if self.replayers.contains_key(&channel)
            || self.factory.is_none()
            || self.replayers.len() >= MAX_CHANNELS
        {
            return;
        }
        // DIVERGENCE: C++ crashes if the factory makes no codec.
        let Some(codec) = self.make_codec() else { return };
        self.replayers.insert(channel, Replayer::new(codec, 8));
        note!(self.notes, Debug, "VoN: channel {channel} created");
    }

    pub fn remove_channel(&mut self, channel: u32) {
        self.replayers.remove(&channel);
        note!(self.notes, Debug, "VoN: channel {channel} removed");
    }

    pub fn has_channel(&self, channel: u32) -> bool {
        self.replayers.contains_key(&channel)
    }

    /// In order of number.
    pub fn channels(&self) -> impl Iterator<Item = u32> + '_ {
        self.replayers.keys().copied()
    }
}

/// `DrainCapture`: drops what the microphone has. Returns how many samples.
fn drain(mic: &mut dyn Microphone) -> i32 {
    if !mic.is_capturing() {
        return 0;
    }
    let mut drained = 0i32;
    let mut discard = [0; 1024];
    while mic.available() > 0 {
        let got = mic.read(&mut discard);
        if got <= 0 {
            break;
        }
        drained = drained.wrapping_add(got);
    }
    drained
}
