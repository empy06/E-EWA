//! `SSCompress` (`engine/Poseidon/IO/Streams/SsCompress.cpp`): Okumura LZSS followed by a
//! 32-bit additive checksum of the plain bytes.
//!
//! `encode` is bit-exact with the engine: it keeps the original binary-tree match finder
//! because the choice between equally long matches is visible in the output.
//!
//! DIVERGENCE: C++ never initialises the last `F` window bytes, so a stream that refers to
//! them, or an input shorter than `F`, depends on stack contents there. Here they are zero.

use crate::out_stream::OutStream;
use crate::stream::InStream;

const N: usize = 4096;
const F: usize = 18;
const THRESHOLD: usize = 2;
const NIL: usize = N;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LzssError {
    /// The input ended early, or the stream had already failed.
    Truncated,
    Checksum,
}

impl std::fmt::Display for LzssError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Truncated => "LZSS: stream read failed",
            Self::Checksum => "LZSS: checksum mismatch",
        })
    }
}

impl std::error::Error for LzssError {}

fn next(input: &mut InStream<'_>) -> Result<u8, LzssError> {
    match input.get() {
        Some(byte) if !input.fail() => Ok(byte),
        _ => Err(LzssError::Truncated),
    }
}

/// How the checksum adds up bytes: as in `SSCompress`, or signed as in the textures' `DecodeLZW`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checksum {
    Unsigned,
    Signed,
}

/// Decode exactly `len` bytes and check the checksum, leaving `input` just after it.
///
/// A match that would run past `len` is cut short. `len == 0` reads nothing, not even a
/// checksum.
pub fn decode(input: &mut InStream<'_>, len: usize) -> Result<Vec<u8>, LzssError> {
    // Two input bytes give at most 18 output bytes, so a hostile `len` cannot force a huge
    // allocation up front.
    let mut out = Vec::with_capacity(len.min(input.rest().saturating_mul(9)));
    decode_to(input, len, Checksum::Unsigned, |byte| out.push(byte))?;
    Ok(out)
}

/// Like [`decode`], but gives each byte to `put` as soon as it is known, so also those before an
/// error.
pub fn decode_to(
    input: &mut InStream<'_>,
    len: usize,
    checksum: Checksum,
    mut put: impl FnMut(u8),
) -> Result<(), LzssError> {
    if len == 0 {
        return Ok(());
    }
    let mut window = [0u8; N];
    window[..N - F].fill(b' ');
    let mut r = N - F;
    let mut sum = 0u32;
    let mut flags = 0u32;
    let mut left = len;

    while left > 0 {
        flags >>= 1;
        if flags & 0x100 == 0 {
            flags = u32::from(next(input)?) | 0xff00;
        }
        // A literal is a one-byte copy whose source is the input instead of the window.
        let (literal, distance, count) = if flags & 1 != 0 {
            (Some(next(input)?), 0, 1)
        } else {
            let lo = usize::from(next(input)?);
            let hi = usize::from(next(input)?);
            (None, lo | ((hi & 0xf0) << 4), (hi & 0x0f) + THRESHOLD + 1)
        };
        let count = count.min(left);
        left -= count;
        for _ in 0..count {
            let byte = literal.unwrap_or(window[(r + N - distance) % N]);
            sum = sum.wrapping_add(match checksum {
                Checksum::Unsigned => u32::from(byte),
                Checksum::Signed => i32::from(byte as i8) as u32,
            });
            put(byte);
            window[r] = byte;
            r = (r + 1) % N;
        }
    }

    let stored = input.take_array().ok_or(LzssError::Truncated)?;
    if input.fail() {
        return Err(LzssError::Truncated);
    }
    if u32::from_le_bytes(stored) == sum {
        Ok(())
    } else {
        Err(LzssError::Checksum)
    }
}

/// Compress `data` and append the checksum. Empty input writes nothing at all.
pub fn encode(out: &mut OutStream, data: &[u8]) {
    if !data.is_empty() {
        Encoder::new().run(out, data);
    }
}

struct Encoder {
    /// The first `F - 1` bytes are mirrored past the end so matches never wrap.
    text: [u8; N + F - 1],
    match_position: usize,
    match_len: usize,
    left: [usize; N + 1],
    right: [usize; N + 257],
    parent: [usize; N + 1],
}

impl Encoder {
    fn new() -> Self {
        let mut text = [0; N + F - 1];
        text[..N - F].fill(b' ');
        Self {
            text,
            match_position: 0,
            match_len: 0,
            left: [NIL; N + 1],
            right: [NIL; N + 257],
            parent: [NIL; N + 1],
        }
    }

    /// Insert the string at `r` into its tree and record the longest match found on the way.
    fn insert(&mut self, r: usize) {
        let mut go_right = true;
        let mut p = N + 1 + usize::from(self.text[r]);
        self.right[r] = NIL;
        self.left[r] = NIL;
        self.match_len = 0;
        loop {
            let child = if go_right { &mut self.right[p] } else { &mut self.left[p] };
            if *child == NIL {
                *child = r;
                self.parent[r] = p;
                return;
            }
            p = *child;
            let same = (1..F).find(|&i| self.text[r + i] != self.text[p + i]).unwrap_or(F);
            if same < F {
                go_right = self.text[r + same] >= self.text[p + same];
            }
            if same > self.match_len {
                self.match_position = p;
                self.match_len = same;
                if same >= F {
                    break;
                }
            }
        }
        // Full-length match: `r` takes the place of the older `p`.
        self.parent[r] = self.parent[p];
        self.left[r] = self.left[p];
        self.right[r] = self.right[p];
        self.parent[self.left[p]] = r;
        self.parent[self.right[p]] = r;
        self.replace_child(self.parent[p], p, r);
        self.parent[p] = NIL;
    }

    fn replace_child(&mut self, parent: usize, old: usize, new: usize) {
        if self.right[parent] == old {
            self.right[parent] = new;
        } else {
            self.left[parent] = new;
        }
    }

    fn delete(&mut self, p: usize) {
        if self.parent[p] == NIL {
            return;
        }
        let q = if self.right[p] == NIL {
            self.left[p]
        } else if self.left[p] == NIL {
            self.right[p]
        } else {
            let mut q = self.left[p];
            if self.right[q] != NIL {
                while self.right[q] != NIL {
                    q = self.right[q];
                }
                self.right[self.parent[q]] = self.left[q];
                self.parent[self.left[q]] = self.parent[q];
                self.left[q] = self.left[p];
                self.parent[self.left[p]] = q;
            }
            self.right[q] = self.right[p];
            self.parent[self.right[p]] = q;
            q
        };
        self.parent[q] = self.parent[p];
        self.replace_child(self.parent[p], p, q);
        self.parent[p] = NIL;
    }

    fn run(mut self, out: &mut OutStream, data: &[u8]) {
        let mut input = data.iter().copied();
        let mut s = 0;
        let mut r = N - F;
        let mut len = 0;
        for byte in input.by_ref().take(F) {
            self.text[r + len] = byte;
            len += 1;
        }
        for i in 1..=F {
            self.insert(r - i);
        }
        self.insert(r);

        // One flag byte, then up to eight literals or matches.
        let mut group = vec![0u8];
        let mut mask = 1u8;
        while len > 0 {
            self.match_len = self.match_len.min(len);
            if self.match_len <= THRESHOLD {
                self.match_len = 1;
                group[0] |= mask;
                group.push(self.text[r]);
            } else {
                let distance = r.wrapping_sub(self.match_position) & (N - 1);
                group.push(distance as u8);
                group.push(((distance >> 4) as u8 & 0xf0) | (self.match_len - THRESHOLD - 1) as u8);
            }
            mask <<= 1;
            if mask == 0 {
                out.write(&group);
                group.clear();
                group.push(0);
                mask = 1;
            }
            for _ in 0..self.match_len {
                self.delete(s);
                if let Some(byte) = input.next() {
                    self.text[s] = byte;
                    if s < F - 1 {
                        self.text[s + N] = byte;
                    }
                } else {
                    len -= 1;
                }
                s = (s + 1) % N;
                r = (r + 1) % N;
                if len > 0 {
                    self.insert(r);
                }
            }
        }
        if group.len() > 1 {
            out.write(&group);
        }
        let sum = data.iter().fold(0u32, |sum, &b| sum.wrapping_add(u32::from(b)));
        out.write(&sum.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed(data: &[u8]) -> Vec<u8> {
        let mut out = OutStream::new();
        encode(&mut out, data);
        out.into_bytes()
    }

    fn round_trip(data: &[u8]) {
        let packed = packed(data);
        let mut input = InStream::new(&packed);
        assert_eq!(decode(&mut input, data.len()).as_deref(), Ok(data));
        assert_eq!(input.rest(), 0, "checksum consumed");
    }

    #[test]
    fn round_trips() {
        round_trip(b"");
        round_trip(b"x");
        round_trip(b"The quick brown fox jumps over the lazy dog.");
        round_trip(&(0..=255u8).cycle().take(1024).collect::<Vec<_>>());
        round_trip(&[b'A'; 5000]);
        // Pseudo-random data drawn from few symbols: many equal-length matches, window wraps.
        let mut x = 1u32;
        let noisy: Vec<u8> = (0..40_000)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                b'a' + (x % 5) as u8
            })
            .collect();
        round_trip(&noisy);
    }

    #[test]
    fn repetitive_data_shrinks() {
        assert!(packed(&b"ABCD".repeat(125)).len() < 250);
        assert!(packed(b"").is_empty());
    }

    #[test]
    fn match_past_the_requested_length_is_cut() {
        let packed = packed(&[b'A'; 40]);
        // Same bytes, shorter request: decoding stops at 30 and then misreads the checksum.
        assert!(decode(&mut InStream::new(&packed), 30).is_err());
        // One literal 'A', then an 18-byte match at distance 1 of which only 4 are wanted.
        let mut raw = vec![0b01, b'A', 1, 0x0f];
        raw.extend(&(5 * u32::from(b'A')).to_le_bytes());
        assert_eq!(decode(&mut InStream::new(&raw), 5), Ok(b"AAAAA".to_vec()));
    }

    #[test]
    fn bad_input_is_an_error() {
        let mut bytes = packed(b"hello hello hello");
        let last = bytes.len() - 1;
        assert_eq!(decode(&mut InStream::new(&bytes[..last]), 17), Err(LzssError::Truncated));
        bytes[last] ^= 1;
        assert_eq!(decode(&mut InStream::new(&bytes), 17), Err(LzssError::Checksum));
        assert_eq!(decode(&mut InStream::new(b"\xff"), usize::MAX), Err(LzssError::Truncated));
        assert_eq!(decode(&mut InStream::closed(), 0), Ok(Vec::new()));
    }
}
