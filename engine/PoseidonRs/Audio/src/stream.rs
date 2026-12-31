//! Getting the samples of a wave: all at once, or for music and speech in chunks that go
//! through a few OpenAL buffers. The parts of `PoseidonOpenAL/WaveOAL.cpp` that run on other
//! threads, and `WaveStreamingBuffers.hpp`.
//!
//! Only one thread may use [`Shared::decode_chunk`] at a time. Who wants to sets
//! [`Shared::decoding`] first; the wave stays until it is off again.

use std::collections::VecDeque;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Release};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU8};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use poseidon_formats::wave::WaveFormat;

use crate::openal::{self, Al};
use crate::pcm_cache::{PcmCache, MAX_ENTRY_BYTES};

/// How many buffers a streamed wave has. A chunk goes into each.
pub const BUFFERS: usize = 4;
/// How long a chunk is.
const CHUNK_MS: i64 = 100;

/// Decodes a sound file; `WaveStream`.
pub trait Samples: Send {
    /// Reads from an offset, in bytes. Returns how many bytes there were, or an error if it is
    /// below 0.
    fn read(&mut self, offset: i32, to: &mut [u8]) -> i32;
}

/// `WaveOAL::LoadState`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LoadState {
    NotStarted,
    DecodePending,
    UploadPending,
    Resident,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Decoded {
    Nothing,
    FromCache,
    FromFile,
}

/// What [`Shared::pump`] leaves to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Pumped {
    Nothing,
    /// Call [`Shared::decode_queued_chunk`], without a lock.
    Decode,
    /// OpenAL did not take the samples; this wave is over.
    UploadFailed,
}

/// `DecodedChunk`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chunk {
    pub pcm: Vec<u8>,
    pub stream_offset: i64,
    pub is_last: bool,
}

/// How far a streamed wave is, for tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub decode_offset: i64,
    pub chunk_bytes: u32,
    /// How many buffers the source has.
    pub in_flight: i32,
    pub eof: bool,
}

/// The OpenAL buffers of a streamed wave.
#[derive(Default)]
pub(crate) struct Ring {
    /// All 0 while there are none.
    pub buffers: [u32; BUFFERS],
    /// Those not in the queue of the source.
    pub free: Vec<u32>,
    pub in_flight: i32,
}

/// The part of a wave that several threads use.
pub struct Shared {
    name: Vec<u8>,
    pub(crate) streamed: bool,
    pub(crate) format: WaveFormat,
    pub(crate) size: u32,
    samples: Mutex<Option<Box<dyn Samples>>>,
    cache: Arc<PcmCache>,
    pub(crate) pending: Mutex<Vec<u8>>,

    load_state: AtomicU8,
    pub(crate) load_error: AtomicBool,
    pub(crate) looping: AtomicBool,
    /// The OpenAL source, 0 if there is none.
    pub(crate) source: AtomicU32,

    pub(crate) ring: Mutex<Ring>,
    chunks: Mutex<VecDeque<Chunk>>,
    pub(crate) chunk_bytes: AtomicU32,
    pub(crate) decode_offset: AtomicI64,
    /// What has been played and taken off the queue.
    pub(crate) consumed: AtomicI64,
    pub(crate) eof: AtomicBool,
    decoding: AtomicBool,
    pub(crate) aborted: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn buffer_format(format: &WaveFormat) -> i32 {
    match (format.channels, format.bits_per_sample) {
        (1, 8) => openal::FORMAT_MONO8,
        (1, _) => openal::FORMAT_MONO16,
        (_, 8) => openal::FORMAT_STEREO8,
        _ => openal::FORMAT_STEREO16,
    }
}

/// Bytes per sample for all channels, and bytes per second.
pub(crate) fn byte_rate(format: &WaveFormat) -> (i32, i32) {
    let stride = i32::from(format.channels) * i32::from(format.bits_per_sample / 8);
    // DIVERGENCE: undefined in C++ if the rate does not fit.
    (stride, (format.samples_per_sec as i32).wrapping_mul(stride))
}

impl Shared {
    pub(crate) fn new(
        name: &[u8],
        streamed: bool,
        format: WaveFormat,
        size: u32,
        samples: Option<Box<dyn Samples>>,
        cache: Arc<PcmCache>,
    ) -> Self {
        Self {
            name: name.to_vec(),
            streamed,
            format,
            size,
            samples: Mutex::new(samples),
            cache,
            pending: Mutex::default(),
            load_state: AtomicU8::new(LoadState::NotStarted as u8),
            load_error: AtomicBool::new(false),
            looping: AtomicBool::new(true),
            source: AtomicU32::new(0),
            ring: Mutex::default(),
            chunks: Mutex::default(),
            chunk_bytes: AtomicU32::new(0),
            decode_offset: AtomicI64::new(0),
            consumed: AtomicI64::new(0),
            eof: AtomicBool::new(false),
            decoding: AtomicBool::new(false),
            aborted: AtomicBool::new(false),
        }
    }

    pub fn load_state(&self) -> LoadState {
        use LoadState::*;
        [NotStarted, DecodePending, UploadPending, Resident, Failed]
            [usize::from(self.load_state.load(Acquire))]
    }

    pub(crate) fn set_load_state(&self, state: LoadState) {
        self.load_state.store(state as u8, Release);
    }

    /// Whether the caller is the one who has to decode.
    pub(crate) fn begin_load(&self) -> bool {
        let (from, to) = (LoadState::NotStarted as u8, LoadState::DecodePending as u8);
        self.load_state.compare_exchange(from, to, AcqRel, Acquire).is_ok()
    }

    pub(crate) fn ring(&self) -> MutexGuard<'_, Ring> {
        lock(&self.ring)
    }

    /// `WaveOAL::DecodePcm`: gets all samples ready for OpenAL. Can run on any thread.
    pub fn decode_pcm(&self) -> Decoded {
        let mut samples = lock(&self.samples);
        let Some(samples) = samples.as_mut() else { return Decoded::Nothing };
        if self.load_error.load(Acquire) {
            return Decoded::Nothing;
        }
        self.set_load_state(LoadState::DecodePending);
        let size = self.size as usize;
        let hit = if self.streamed { None } else { self.cache.find(&self.name) };
        let result = if hit.is_some() { Decoded::FromCache } else { Decoded::FromFile };
        let pcm = if let Some(hit) = hit {
            // DIVERGENCE: sounds from memory all have the same name and get the samples of the
            // first one. If that was shorter, C++ gives OpenAL what is behind them in memory.
            let mut pcm = hit.to_vec();
            pcm.resize(size, 0);
            pcm
        } else {
            let mut pcm = vec![0; size];
            samples.read(0, &mut pcm);
            if !self.streamed && size <= MAX_ENTRY_BYTES {
                self.cache.insert(&self.name, &pcm);
            }
            pcm
        };
        *lock(&self.pending) = pcm;
        self.set_load_state(LoadState::UploadPending);
        result
    }

    /// `WaveOAL::DecodeOneChunk`: puts the next chunk into the queue.
    pub fn decode_chunk(&self) {
        let chunk_bytes = self.chunk_bytes.load(Acquire);
        if self.aborted.load(Acquire)
            || self.load_error.load(Acquire)
            || self.eof.load(Acquire)
            || chunk_bytes == 0
        {
            return;
        }
        let mut samples = lock(&self.samples);
        let Some(samples) = samples.as_mut() else { return };

        let mut offset = self.decode_offset.load(Acquire);
        let total = i64::from(self.size);
        let looping = self.looping.load(Acquire);
        if total > 0 && offset >= total {
            if !looping {
                self.eof.store(true, Release);
                return;
            }
            offset = 0;
            self.decode_offset.store(0, Release);
        }

        let mut want = i64::from(chunk_bytes);
        let mut is_last = false;
        if total > 0 && offset + want >= total {
            want = total - offset;
            is_last = !looping;
        }
        let mut pcm = vec![0; want as usize];
        let got = samples.read(offset as i32, &mut pcm);
        if got <= 0 {
            if looping {
                self.decode_offset.store(0, Release);
            } else {
                self.eof.store(true, Release);
            }
            return;
        }
        if i64::from(got) < want && !looping {
            pcm.truncate(got as usize);
            is_last = true;
        }
        self.decode_offset.store(offset + i64::from(got), Release);
        if is_last {
            self.eof.store(true, Release);
        }
        lock(&self.chunks).push_back(Chunk { pcm, stream_offset: offset, is_last });
    }

    /// `WaveOAL::DecodeQueuedChunk`: after [`Pumped::Decode`].
    pub fn decode_queued_chunk(&self) {
        self.decode_chunk();
        self.set_decoding(false);
    }

    pub fn queued_chunks(&self) -> usize {
        lock(&self.chunks).len()
    }

    pub fn progress(&self) -> Progress {
        Progress {
            decode_offset: self.decode_offset.load(Acquire),
            chunk_bytes: self.chunk_bytes.load(Acquire),
            in_flight: self.ring().in_flight,
            eof: self.eof.load(Acquire),
        }
    }

    pub fn next_chunk(&self) -> Option<Chunk> {
        lock(&self.chunks).pop_front()
    }

    pub(crate) fn clear_chunks(&self) {
        lock(&self.chunks).clear();
    }

    pub(crate) fn set_decoding(&self, decoding: bool) {
        self.decoding.store(decoding, Release);
    }

    pub fn is_decoding(&self) -> bool {
        self.decoding.load(Acquire)
    }

    /// Makes other threads leave this wave alone, and waits until they do. Not with a lock.
    pub fn abort(&self) {
        self.aborted.store(true, Release);
        while self.is_decoding() {
            std::thread::yield_now();
        }
    }

    /// `WaveOAL::PumpDrainUpload`: takes played buffers off the queue of the source and fills
    /// them again. Needs the lock that keeps the wave and its source alive.
    pub fn pump(&self, al: &dyn Al, decode: bool) -> Pumped {
        let source = self.source.load(Acquire);
        if !self.streamed
            || source == 0
            || self.load_error.load(Acquire)
            || self.aborted.load(Acquire)
        {
            return Pumped::Nothing;
        }
        let mut ring = self.ring();
        for _ in 0..al.get_source_i(source, openal::BUFFERS_PROCESSED, 0) {
            let buffer = al.source_unqueue_buffer(source);
            if buffer != 0 {
                ring.free.push(buffer);
                ring.in_flight = (ring.in_flight - 1).max(0);
                self.consumed.fetch_add(self.chunk_bytes.load(Acquire).into(), Release);
            }
        }

        while let Some(&buffer) = ring.free.last() {
            let Some(chunk) = self.next_chunk() else { break };
            al.get_error();
            let format = buffer_format(&self.format);
            al.buffer_data(buffer, format, &chunk.pcm, self.format.samples_per_sec as i32);
            if al.get_error() != openal::NO_ERROR {
                self.aborted.store(true, Release);
                return Pumped::UploadFailed;
            }
            ring.free.pop();
            al.source_queue_buffer(source, buffer);
            ring.in_flight += 1;
        }

        let filled = self.queued_chunks() as i32 + ring.in_flight;
        if decode && !self.eof.load(Acquire) && filled < BUFFERS as i32 {
            let start = self.decoding.compare_exchange(false, true, AcqRel, Acquire);
            if start.is_ok() {
                return Pumped::Decode;
            }
        }
        Pumped::Nothing
    }

    /// Back to the beginning, with nothing decoded.
    pub(crate) fn rewind(&self) {
        self.clear_chunks();
        self.decode_offset.store(0, Release);
        self.consumed.store(0, Release);
        self.eof.store(false, Release);
    }

    /// Bytes in a chunk of whole samples, or `None` if the format makes no sense.
    pub(crate) fn chunk_size(&self) -> Option<u32> {
        let (stride, bytes_per_second) = byte_rate(&self.format);
        if stride <= 0 || self.format.samples_per_sec == 0 {
            return None;
        }
        let bytes = (i64::from(bytes_per_second) * CHUNK_MS / 1000) as i32;
        let bytes = bytes - bytes % stride;
        Some(if bytes <= 0 { stride } else { bytes } as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Counting, FakeAl};

    /// 100 ms are 20 bytes.
    const FORMAT: WaveFormat = WaveFormat {
        tag: 1,
        channels: 1,
        samples_per_sec: 100,
        avg_bytes_per_sec: 200,
        block_align: 2,
        bits_per_sample: 16,
        extra_size: 0,
    };

    fn shared(streamed: bool, size: u32, real: i32) -> Shared {
        let samples = Some(Box::new(Counting(real)) as Box<dyn Samples>);
        let shared = Shared::new(b"a.ogg", streamed, FORMAT, size, samples, Arc::default());
        shared.chunk_bytes.store(shared.chunk_size().unwrap(), Release);
        shared
    }

    fn chunks(shared: &Shared, count: usize) -> Vec<(i64, usize, bool)> {
        (0..count).for_each(|_| shared.decode_chunk());
        let next = || shared.next_chunk();
        std::iter::from_fn(next).map(|c| (c.stream_offset, c.pcm.len(), c.is_last)).collect()
    }

    #[test]
    fn chunks_go_round_or_end() {
        let looped = [(0, 20, false), (20, 20, false), (40, 5, false), (0, 20, false)];
        assert_eq!(chunks(&shared(true, 45, 45), 4), looped);

        let once = shared(true, 45, 45);
        once.looping.store(false, Release);
        assert_eq!(chunks(&once, 4), [(0, 20, false), (20, 20, false), (40, 5, true)]);
        assert!(once.progress().eof);
        once.rewind();
        assert_eq!(chunks(&once, 1), [(0, 20, false)]);
    }

    #[test]
    fn a_file_shorter_than_it_says() {
        let once = shared(true, 45, 30);
        once.looping.store(false, Release);
        assert_eq!(chunks(&once, 4), [(0, 20, false), (20, 10, true)]);
        // Going round, the end is only found by reading there; the rest of a chunk is silence.
        let looped = [(0, 20, false), (20, 20, false), (0, 20, false)];
        assert_eq!(chunks(&shared(true, 45, 30), 4), looped);
        assert_eq!(chunks(&shared(true, 45, 0), 4), []);
    }

    #[test]
    fn a_format_without_samples_has_no_chunks() {
        let mut format = FORMAT;
        format.bits_per_sample = 0;
        assert_eq!(Shared::new(b"", true, format, 1, None, Arc::default()).chunk_size(), None);
        format = WaveFormat { samples_per_sec: 1, ..FORMAT };
        assert_eq!(Shared::new(b"", true, format, 1, None, Arc::default()).chunk_size(), Some(2));
    }

    #[test]
    fn the_cache_has_what_was_decoded() {
        let first = shared(false, 30, 30);
        assert_eq!(first.decode_pcm(), Decoded::FromFile);
        assert_eq!(first.load_state(), LoadState::UploadPending);
        // The same name but longer; it is filled up.
        let samples = Some(Box::new(Counting(0)) as Box<dyn Samples>);
        let second = Shared::new(b"A.OGG", false, FORMAT, 40, samples, first.cache.clone());
        assert_eq!(second.decode_pcm(), Decoded::FromCache);
        let expected: Vec<u8> = (0..30).chain([0; 10]).collect();
        assert_eq!(*lock(&second.pending), expected);
        second.load_error.store(true, Release);
        assert_eq!(second.decode_pcm(), Decoded::Nothing);
    }

    #[test]
    fn played_buffers_are_filled_again() {
        let (al, wave) = (FakeAl::default(), shared(true, 100, 100));
        assert_eq!(wave.pump(&al, true), Pumped::Nothing);
        assert!(al.take_log().is_empty());
        let source = al.gen_source();
        wave.source.store(source, Release);
        wave.ring().free = vec![11, 12];
        for _ in 0..3 {
            assert_eq!(wave.pump(&al, true), Pumped::Decode);
            // Somebody is at it already.
            assert_eq!(wave.pump(&al, true), Pumped::Nothing);
            wave.decode_queued_chunk();
        }
        assert_eq!((wave.queued_chunks(), wave.progress().in_flight), (1, 2));
        al.source_play(source);
        al.advance(1, 0, 0.0);
        wave.pump(&al, false);
        assert_eq!((wave.queued_chunks(), wave.progress().in_flight), (0, 2));
        assert_eq!(wave.consumed.load(Acquire), 20);
    }

    #[test]
    fn a_failed_upload_ends_it() {
        let (al, wave) = (FakeAl::default(), shared(true, 100, 100));
        wave.source.store(al.gen_source(), Release);
        wave.ring().free = vec![11];
        wave.decode_chunk();
        al.fail_in.set(2);
        assert_eq!(wave.pump(&al, true), Pumped::UploadFailed);
        assert_eq!(wave.pump(&al, true), Pumped::Nothing);
    }

    #[test]
    fn abort_waits_for_the_decoder() {
        let wave = shared(true, 100, 100);
        wave.set_decoding(true);
        std::thread::scope(|scope| {
            scope.spawn(|| wave.decode_queued_chunk());
            wave.abort();
            assert!(!wave.is_decoding());
        });
        wave.clear_chunks();
        wave.decode_chunk();
        assert_eq!(wave.queued_chunks(), 0);
    }
}
