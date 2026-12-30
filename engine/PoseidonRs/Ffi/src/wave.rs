use poseidon_formats::wave::{self, WavFile, WaveBuffer};

use crate::bytes;

/// Start of the samples and their size in the file.
#[repr(C)]
#[derive(Default)]
pub struct WaveData {
    offset: u32,
    size: u32,
    /// From the `fact` chunk of a WAV file.
    samples: u32,
    /// 0, 4 or 8, or anything else a WSS file says.
    delta_pack: i32,
}

/// `WAVEFORMATEX`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WaveFormat {
    tag: u16,
    channels: u16,
    samples_per_sec: [u8; 4],
    avg_bytes_per_sec: [u8; 4],
    block_align: u16,
    bits_per_sample: u16,
    extra_size: u16,
}

const _: () = assert!(size_of::<WaveFormat>() == 18);

impl From<&wave::WaveFormat> for WaveFormat {
    fn from(format: &wave::WaveFormat) -> Self {
        Self {
            tag: format.tag,
            channels: format.channels,
            samples_per_sec: format.samples_per_sec.to_le_bytes(),
            avg_bytes_per_sec: format.avg_bytes_per_sec.to_le_bytes(),
            block_align: format.block_align,
            bits_per_sample: format.bits_per_sample,
            extra_size: format.extra_size,
        }
    }
}

/// # Safety
/// `data` must be readable for `size` bytes, and `format` writable, at any alignment.
#[no_mangle]
pub unsafe extern "C" fn prs_wav_format(
    data: *const u8,
    size: usize,
    format: *mut WaveFormat,
) -> bool {
    // SAFETY: promised by the caller.
    let Ok(file) = WavFile::open(unsafe { bytes(data, size) }) else { return false };
    // SAFETY: promised by the caller.
    unsafe { format.write_unaligned(file.format().into()) };
    true
}

/// # Safety
/// `data` must be readable for `size` bytes, and `found` writable.
#[no_mangle]
pub unsafe extern "C" fn prs_wav_data(data: *const u8, size: usize, found: *mut WaveData) -> bool {
    // SAFETY: promised by the caller.
    let Ok(file) = WavFile::open(unsafe { bytes(data, size) }) else { return false };
    let Ok(chunk) = file.data() else { return false };
    let result = WaveData {
        offset: chunk.offset() as u32,
        size: chunk.size(),
        samples: chunk.samples(),
        delta_pack: 0,
    };
    // SAFETY: promised by the caller.
    unsafe { found.write(result) };
    true
}

/// # Safety
/// `data` must be readable for `size` bytes, and `format` (at any alignment) and `found`
/// writable.
#[no_mangle]
pub unsafe extern "C" fn prs_wss_open(
    data: *const u8,
    size: usize,
    format: *mut WaveFormat,
    found: *mut WaveData,
) -> bool {
    // SAFETY: promised by the caller.
    let Ok(sound) = WaveBuffer::from_wss(unsafe { bytes(data, size) }) else { return false };
    let result = WaveData {
        offset: (size - sound.packed_size()) as u32,
        size: sound.packed_size() as u32,
        samples: 0,
        delta_pack: sound.delta_pack(),
    };
    // SAFETY: promised by the caller.
    unsafe {
        format.write_unaligned(sound.format().into());
        found.write(result);
    }
    true
}

/// # Safety
/// `src` must be readable for `size` bytes, and `dst` null or writable for the 2 or 4 bytes that
/// each of them unpacks to, at any alignment.
#[no_mangle]
pub unsafe extern "C" fn prs_delta_unpack(
    bits: i32,
    src: *const u8,
    size: usize,
    mut dst: *mut i16,
    total: i32,
) -> i32 {
    let put = |sample: i16| {
        if !dst.is_null() {
            // SAFETY: promised by the caller; `put` is called once for each sample.
            unsafe {
                dst.write_unaligned(sample);
                dst = dst.add(1);
            }
        }
    };
    // SAFETY: promised by the caller.
    let src = unsafe { bytes(src, size) };
    if bits == 8 {
        wave::unpack_8(src, total, put)
    } else {
        wave::unpack_4(src, total, put)
    }
}
