use poseidon_core::{InStream, SeekDir, Wire};

use super::{WaveError, WaveFormat, FORMAT_PCM};

const OLD_FORMAT_SIZE: u32 = 14;
const MAX_FORMAT_SIZE: u32 = 65536;

/// `WaveFile`: a RIFF/WAVE file whose `fmt ` chunk has been read.
#[derive(Clone, Debug)]
pub struct WavFile<'a> {
    /// Just after the format.
    stream: InStream<'a>,
    format: WaveFormat,
}

/// The `data` chunk of a [`WavFile`].
#[derive(Clone, Debug)]
pub struct WavData<'a> {
    stream: InStream<'a>,
    offset: usize,
    size: u32,
    samples: u32,
    rest: u32,
}

fn chunk_header(stream: &mut InStream<'_>) -> Option<([u8; 4], u32)> {
    let header: [u8; 8] = stream.take_array()?;
    let [a, b, c, d, len @ ..] = header;
    (!stream.fail()).then_some(([a, b, c, d], u32::from_le_bytes(len)))
}

impl<'a> WavFile<'a> {
    /// Find and read the format. Any chunk may come before it, but not an empty one: C++ takes
    /// that for a loop.
    pub fn open(data: &'a [u8]) -> Result<Self, WaveError> {
        let mut stream = InStream::new(data);
        let (riff, _) = chunk_header(&mut stream).ok_or(WaveError::NotWave)?;
        if &riff != b"RIFF" || stream.take_array() != Some(*b"WAVE") {
            return Err(WaveError::NotWave);
        }
        loop {
            let (id, len) = chunk_header(&mut stream).ok_or(WaveError::NoFormat)?;
            if &id == b"fmt " {
                let format = read_format(&mut stream, len)?;
                return Ok(Self { stream, format });
            }
            let before = stream.tell();
            stream.seek(len as i32, SeekDir::Cur);
            if stream.fail() || stream.tell() <= before {
                return Err(WaveError::NoFormat);
            }
        }
    }

    pub const fn format(&self) -> &WaveFormat {
        &self.format
    }

    /// `StartDataRead`: find the data after the format. Empty chunks are fine here.
    pub fn data(&self) -> Result<WavData<'a>, WaveError> {
        let mut stream = self.stream.clone();
        let mut samples = 0;
        let mut last = None;
        loop {
            // A length above 2 GiB seeks backwards.
            if last.is_some_and(|last| stream.tell() <= last) {
                return Err(WaveError::NoData);
            }
            last = Some(stream.tell());
            let (id, len) = chunk_header(&mut stream).ok_or(WaveError::NoData)?;
            match &id {
                b"data" => {
                    let offset = stream.tell();
                    return Ok(WavData { stream, offset, size: len, samples, rest: len });
                }
                b"fact" => {
                    // If this is cut short, so is the next chunk header.
                    samples = stream.take_array().map_or(0, u32::from_le_bytes);
                    stream.seek(len.wrapping_sub(4) as i32, SeekDir::Cur);
                }
                _ => stream.seek(len as i32, SeekDir::Cur),
            }
        }
    }
}

fn read_format(stream: &mut InStream<'_>, len: u32) -> Result<WaveFormat, WaveError> {
    if len > MAX_FORMAT_SIZE {
        return Err(WaveError::NoFormat);
    }
    if len >= WaveFormat::SIZE as u32 {
        let bytes = stream.take(len as usize).ok_or(WaveError::NoFormat)?;
        let mut format = WaveFormat::from_wire(&bytes[..WaveFormat::SIZE]);
        if format.tag == FORMAT_PCM {
            format.extra_size = 0;
        }
        return Ok(format);
    }
    if len < OLD_FORMAT_SIZE {
        return Err(WaveError::NoFormat);
    }
    // The usual 16-byte form also ends up here. Its sample size is skipped and worked out from
    // the block size instead, so it is rounded down to whole bytes.
    let mut bytes = [0; WaveFormat::SIZE];
    let old = stream.take(OLD_FORMAT_SIZE as usize).ok_or(WaveError::NoFormat)?;
    bytes[..old.len()].copy_from_slice(old);
    // Unchecked, as in C++: running past the end only shows when looking for the data.
    stream.seek((len - OLD_FORMAT_SIZE) as i32, SeekDir::Cur);
    let mut format = WaveFormat::from_wire(&bytes);
    if format.tag != FORMAT_PCM {
        return Err(WaveError::NotPcm);
    }
    let block = u32::from(format.block_align);
    format.bits_per_sample =
        block.checked_div(format.channels.into()).map_or(0, |bytes| (bytes * 8) as u16);
    Ok(format)
}

impl<'a> WavData<'a> {
    /// Position of the samples in the file.
    pub const fn offset(&self) -> usize {
        self.offset
    }

    /// Size the chunk claims to have, which can be more than the file holds.
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// Sample count from the `fact` chunk, or 0 if there is none.
    pub const fn samples(&self) -> u32 {
        self.samples
    }

    /// `WaveFile::Read`: the next `n` bytes, fewer at the end of the chunk. If the file ends
    /// first this fails, and so does every later call.
    ///
    /// DIVERGENCE: reads of 2 GiB and more fail; C++ moves backwards in its buffer and reports
    /// success without copying anything.
    pub fn read(&mut self, n: usize) -> Result<&'a [u8], WaveError> {
        let n = self.rest.min(u32::try_from(n).unwrap_or(u32::MAX));
        self.rest -= n;
        match self.stream.take(n as usize) {
            Some(bytes) if !self.stream.fail() && i32::try_from(n).is_ok() => Ok(bytes),
            _ => Err(WaveError::NoData),
        }
    }
}
