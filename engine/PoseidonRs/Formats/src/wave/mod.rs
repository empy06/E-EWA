//! Sound files, WAV and WSS: `DeltaPack`, `RiffFile`, `WaveBuffer` and `WaveFile` in
//! `engine/Poseidon/Audio/Core/Format`, the WSS header from `Audio/Streaming/WaveLoaders.cpp`
//! and `Audio/Streaming/WaveStreamPlain.cpp`.
//!
//! Both kinds load into a [`WaveBuffer`], which hands out 16-bit samples (or whatever a plain
//! file contains). WSS is an optional `WSS0` header naming the delta packing, a bare
//! `WAVEFORMATEX` and the samples up to the end of the file.
//!
//! Left out: OGG, which C++ decodes with libvorbis; `GetDataClipped` and `GetDataLooped`,
//! which belong to playback and have no callers; and `IsFromBank`, which concerns the file
//! server.

mod delta;
mod wav;

use poseidon_core::{InStream, SeekDir, Wire};

pub use delta::{unpack_4, unpack_8};
pub use wav::{WavData, WavFile};

/// `WaveFormat::tag` of uncompressed samples, the only kind WAV files may have.
pub const FORMAT_PCM: u16 = 1;

const WSS_MAGIC: [u8; 4] = *b"WSS0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveError {
    NotWave,
    /// The format is missing, cut short or of an absurd size.
    NoFormat,
    NotPcm,
    /// The samples are missing or cut short.
    NoData,
}

impl std::fmt::Display for WaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotWave => "not a RIFF wave file",
            Self::NoFormat => "sound format is missing or damaged",
            Self::NotPcm => "sound is not in PCM format",
            Self::NoData => "sound data is missing or damaged",
        })
    }
}

impl std::error::Error for WaveError {}

/// `WAVEFORMATEX`. WSS files are not checked at all, so any field can have any value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaveFormat {
    pub tag: u16,
    pub channels: u16,
    pub samples_per_sec: u32,
    pub avg_bytes_per_sec: u32,
    /// Bytes per sample for all channels together.
    pub block_align: u16,
    pub bits_per_sample: u16,
    pub extra_size: u16,
}

impl Wire for WaveFormat {
    const SIZE: usize = 18;
    fn from_wire(bytes: &[u8]) -> Self {
        let short = |at| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let long = |at| u32::from(short(at)) | u32::from(short(at + 2)) << 16;
        Self {
            tag: short(0),
            channels: short(2),
            samples_per_sec: long(4),
            avg_bytes_per_sec: long(8),
            block_align: short(12),
            bits_per_sample: short(14),
            extra_size: short(16),
        }
    }
}

/// Samples within a file, unpacked on reading.
#[derive(Clone, Debug)]
pub struct WaveBuffer<D> {
    data: D,
    start: usize,
    /// Packed size in bytes.
    size: usize,
    delta_pack: i32,
    format: WaveFormat,
    /// Where the last read ended and the running total there.
    resume: (usize, i32),
}

impl<D: AsRef<[u8]>> WaveBuffer<D> {
    /// Samples at `start` in `data`; both numbers are cut to what `data` holds. A negative
    /// `size`, which is what a WAV chunk above 2 GiB gives, means no samples.
    ///
    /// `delta_pack` is 0 for plain data, 8 or 4 for that many bits per sample. Anything else
    /// is accepted and reads as silence.
    pub fn new(data: D, format: WaveFormat, start: i32, size: i32, delta_pack: i32) -> Self {
        let len = data.as_ref().len();
        let start = usize::try_from(start).unwrap_or(0).min(len);
        let size = usize::try_from(size).unwrap_or(0).min(len - start);
        Self { data, start, size, delta_pack, format, resume: (0, 0) }
    }

    /// `WaveLoadFile`: a PCM WAV file.
    pub fn from_wav(data: D) -> Result<Self, WaveError> {
        let file = WavFile::open(data.as_ref())?;
        if file.format().tag != FORMAT_PCM {
            return Err(WaveError::NotPcm);
        }
        let chunk = file.data()?;
        let (start, size) = (chunk.offset() as i32, chunk.size() as i32);
        let format = file.format().clone();
        Ok(Self::new(data, format, start, size, 0))
    }

    /// `WSSLoadFile`. Without the `WSS0` header the file is taken as an unpacked sound, so a
    /// WAV file passed here loads too, as noise in a nonsensical format.
    pub fn from_wss(data: D) -> Result<Self, WaveError> {
        let mut stream = InStream::new(data.as_ref());
        // Magic, packing, three unused bytes.
        let delta_pack = match stream.take_array::<8>() {
            Some([m0, m1, m2, m3, pack, ..]) if [m0, m1, m2, m3] == WSS_MAGIC => pack as i8,
            _ => {
                stream.seek(-8, SeekDir::Cur);
                0
            }
        };
        let header = stream.take(WaveFormat::SIZE).filter(|_| !stream.fail());
        let mut format = WaveFormat::from_wire(header.ok_or(WaveError::NoFormat)?);
        format.extra_size = 0;
        let (start, size) = (stream.tell() as i32, stream.rest() as i32);
        if size <= 0 {
            return Err(WaveError::NoData);
        }
        Ok(Self::new(data, format, start, size, delta_pack.into()))
    }

    pub const fn format(&self) -> &WaveFormat {
        &self.format
    }

    pub const fn delta_pack(&self) -> i32 {
        self.delta_pack
    }

    pub const fn packed_size(&self) -> usize {
        self.size
    }

    /// Size in bytes after unpacking.
    ///
    /// DIVERGENCE: C++ overflows an `int`, which is undefined, from 512 MiB of 4-bit or 1 GiB
    /// of 8-bit data on. Here the size is right.
    pub const fn unpacked_size(&self) -> usize {
        match self.delta_pack {
            8 => self.size * 2,
            4 => self.size * 4,
            _ => self.size,
        }
    }

    pub fn packed(&self) -> &[u8] {
        &self.data.as_ref()[self.start..self.start + self.size]
    }

    /// `Unpack`: all samples. Zeros for an unknown packing, where C++ writes nothing.
    pub fn unpack(&self) -> Vec<u8> {
        let mut samples = vec![0; self.unpacked_size()];
        self.unpack_at(&mut samples, 0, 0);
        samples
    }

    /// `WaveStreamPlain::GetData`: fill `dest` with unpacked bytes from `offset` on and return
    /// how many there were. The rest of `dest` is left alone.
    ///
    /// Packed data should be read in whole packed bytes: 2 unpacked bytes for 8-bit packing, 4
    /// for 4-bit. C++ rounds other offsets and sizes down, without correcting the return value,
    /// and a read continuing from such a one is off by the missed step. Both are kept.
    pub fn read(&mut self, dest: &mut [u8], offset: usize) -> usize {
        let rest = self.unpacked_size().saturating_sub(offset);
        if rest == 0 {
            return 0;
        }
        let size = dest.len().min(rest);
        let total = match self.resume {
            (end, total) if end == offset => total,
            _ => match self.delta_pack {
                8 => delta::unpack_8(&self.packed()[..offset / 2], 0, |_| ()),
                4 => delta::unpack_4(&self.packed()[..offset / 4], 0, |_| ()),
                _ => 0,
            },
        };
        self.resume = (offset + size, self.unpack_at(&mut dest[..size], offset, total));
        size
    }

    /// Continue unpacking with the running total `total`; returns the new one.
    fn unpack_at(&self, dest: &mut [u8], offset: usize, total: i32) -> i32 {
        let size = dest.len();
        let packed = self.packed();
        let mut samples = dest.chunks_exact_mut(2);
        let put = |sample: i16| {
            if let Some(bytes) = samples.next() {
                bytes.copy_from_slice(&sample.to_le_bytes());
            }
        };
        match self.delta_pack {
            8 => delta::unpack_8(&packed[offset / 2..][..size / 2], total, put),
            4 => delta::unpack_4(&packed[offset / 4..][..size / 4], total, put),
            0 => {
                dest.copy_from_slice(&packed[offset..][..size]);
                total
            }
            _ => {
                dest.fill(0);
                total
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/audio/");
        std::fs::read(format!("{dir}{name}")).unwrap()
    }

    fn format() -> [u8; 18] {
        let mut format = [0; 18];
        format[0] = 1;
        format
    }

    fn wss(delta_pack: u8, samples: &[u8]) -> WaveBuffer<Vec<u8>> {
        let header = [WSS_MAGIC, [delta_pack, 0, 0, 0]].concat();
        WaveBuffer::from_wss([&header, &format()[..], samples].concat()).unwrap()
    }

    fn wav(chunks: &[(&[u8; 4], u32, &[u8])]) -> Vec<u8> {
        let mut data = b"RIFF\0\0\0\0WAVE".to_vec();
        for (id, len, content) in chunks {
            data.extend([*id, &len.to_le_bytes(), *content].concat());
        }
        data
    }

    #[test]
    fn tone_wav() {
        let bytes = fixture("tone.wav");
        let file = WavFile::open(&bytes).unwrap();
        let want = WaveFormat {
            tag: FORMAT_PCM,
            channels: 1,
            samples_per_sec: 22050,
            avg_bytes_per_sec: 44100,
            block_align: 2,
            bits_per_sample: 16,
            extra_size: 0,
        };
        assert_eq!(file.format(), &want);
        let mut data = file.data().unwrap();
        assert_eq!((data.size(), data.samples()), (5292, 0));
        let start = data.read(256).unwrap();
        assert!(start.len() == 256 && start.iter().any(|&b| b != 0));
        assert_eq!(data.read(100_000).unwrap().len(), 5292 - 256);
        assert_eq!(data.read(1), Ok(&[][..]));

        let mut sound = WaveBuffer::from_wav(&bytes[..]).unwrap();
        assert_eq!((sound.format(), sound.unpacked_size()), (&want, 5292));
        let mut all = vec![0; 5292];
        assert_eq!(sound.read(&mut all, 0), 5292);
        assert_eq!(all, sound.unpack());
        assert!(all.starts_with(start));
    }

    #[test]
    fn wss_loader_accepts_a_wav_container() {
        let bytes = fixture("click.wss");
        let mut sound = WaveBuffer::from_wss(&bytes[..]).unwrap();
        assert_eq!((sound.delta_pack(), sound.packed_size()), (0, bytes.len() - 18));
        assert_eq!(sound.read(&mut vec![0; bytes.len()], 0), bytes.len() - 18);
    }

    #[test]
    fn huge_chunk_lengths_end_the_search() {
        let junk = (b"JUNK", u32::MAX, &[][..]);
        assert_eq!(WavFile::open(&wav(&[junk])).unwrap_err(), WaveError::NoFormat);
        let bytes = wav(&[(b"fmt ", 18, &format()), junk]);
        assert_eq!(WavFile::open(&bytes).unwrap().data().unwrap_err(), WaveError::NoData);
        // As a data chunk it is accepted, but nothing can be read.
        let bytes = wav(&[(b"fmt ", 18, &format()), (b"data", u32::MAX, b"abcd")]);
        assert_eq!(WaveBuffer::from_wav(&bytes[..]).unwrap().unpacked_size(), 0);
    }

    #[test]
    fn empty_chunks_are_only_allowed_after_the_format() {
        let empty = (b"none", 0, &[][..]);
        let fmt = (b"fmt ", 18, &format()[..]);
        let data = (b"data", 9, &b"abcd"[..]);
        assert_eq!(WavFile::open(&wav(&[empty, fmt, data])).unwrap_err(), WaveError::NoFormat);
        let bytes = wav(&[fmt, empty, (b"fact", 4, &[7, 0, 0, 0]), data]);
        let mut data = WavFile::open(&bytes).unwrap().data().unwrap();
        assert_eq!((data.samples(), data.size()), (7, 9));
        assert_eq!(data.read(4), Ok(&b"abcd"[..]));
        assert_eq!(data.read(5), Err(WaveError::NoData));
        assert_eq!(data.read(0), Err(WaveError::NoData), "failure is permanent");
    }

    #[test]
    fn other_encodings_are_refused() {
        let mut adpcm = format();
        adpcm[0] = 2;
        let bytes = wav(&[(b"fmt ", 18, &adpcm), (b"data", 2, b"ab")]);
        assert_eq!(WavFile::open(&bytes).unwrap().format().tag, 2);
        assert_eq!(WaveBuffer::from_wav(&bytes[..]).unwrap_err(), WaveError::NotPcm);
    }

    #[test]
    fn packed_sounds_read_the_same_in_pieces() {
        let packed: Vec<u8> = (0..200u8).map(|i| i.wrapping_mul(73)).collect();
        for (delta_pack, factor) in [(4, 4), (8, 2), (0, 1), (5, 1)] {
            let mut sound = wss(delta_pack, &packed);
            assert_eq!(sound.unpacked_size(), 200 * factor);
            let all = sound.unpack();
            assert_eq!(all.iter().any(|&b| b != 0), delta_pack != 5);
            for offset in [0, 20, 40, 8] {
                let mut piece = [0xee; 20];
                assert_eq!(sound.read(&mut piece, offset), 20);
                assert_eq!(piece, all[offset..offset + 20]);
            }
            let mut end = [0xee; 20];
            assert_eq!(sound.read(&mut end, all.len() - 4), 4);
            assert_eq!(end[4..], [0xee; 16]);
            assert_eq!(sound.read(&mut end, all.len()), 0);
        }
    }

    #[test]
    fn wss_needs_a_sample() {
        assert_eq!(WaveBuffer::from_wss(&b""[..]).unwrap_err(), WaveError::NoFormat);
        assert_eq!(WaveBuffer::from_wss(&format()[..]).unwrap_err(), WaveError::NoData);
    }
}
