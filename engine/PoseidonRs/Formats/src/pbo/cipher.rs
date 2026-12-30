//! Bank encryption (`IFilebankEncryption`).

use poseidon_core::{InStream, OutStream};

pub trait Cipher {
    /// Decode `len` bytes, or `None` if the input cannot supply them.
    fn decode(&self, input: &mut InStream<'_>, len: usize) -> Option<Vec<u8>>;
    fn encode(&self, out: &mut OutStream, data: &[u8]);
}

/// Finds a cipher by the bank's `encryption` property. The engine keeps a global registry;
/// here the caller passes one in. Names compare case-insensitively.
pub type CipherLookup<'a> = &'a dyn Fn(&[u8]) -> Option<Box<dyn Cipher>>;

/// XOR with a running key, padded with zeros to a multiple of 1024 bytes.
#[derive(Clone, Copy, Debug)]
pub struct Xor1024 {
    key: u8,
}

impl Default for Xor1024 {
    fn default() -> Self {
        Self { key: b'a' }
    }
}

impl Xor1024 {
    const BLOCK: usize = 1024;

    fn apply(self, data: &[u8]) -> impl Iterator<Item = u8> + '_ {
        data.iter().enumerate().map(move |(i, &b)| b ^ self.key.wrapping_add(i as u8))
    }
}

impl Cipher for Xor1024 {
    /// Does not advance `input`, as in C++.
    ///
    /// DIVERGENCE: C++ copies `len` bytes without checking, reading past the buffer when the
    /// header lies about the size. Here that is a decode failure.
    fn decode(&self, input: &mut InStream<'_>, len: usize) -> Option<Vec<u8>> {
        input.remaining_bytes().get(..len).map(|data| self.apply(data).collect())
    }

    fn encode(&self, out: &mut OutStream, data: &[u8]) {
        let mut encoded: Vec<u8> = self.apply(data).collect();
        encoded.resize(data.len().next_multiple_of(Self::BLOCK), 0);
        out.write(&encoded);
    }
}
