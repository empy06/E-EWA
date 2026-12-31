//! The file `gl33_shaders.bin`, which keeps the linked programs, because linking takes long. C++ reads
//! and writes the same file. All numbers are little endian with 32 bits:
//!
//! - `SHCH`, version 1, a hash (64 bits) of the shaders that the programs are made of, how many
//!   programs;
//! - for each program its key, the format, which only the driver understands, the size in bytes, and
//!   the bytes.

use std::collections::BTreeMap;
use std::io::{self, Read};

const MAGIC: u32 = 0x5348_4348;
const VERSION: u32 = 1;
/// A program is never larger.
const MAX_SIZE: u32 = 16 << 20;

#[derive(Debug, PartialEq, Eq)]
pub struct StoredProgram {
    pub format: u32,
    pub data: Vec<u8>,
}

pub type StoredPrograms = BTreeMap<u32, StoredProgram>;

/// FNV-1a of all texts together.
pub fn hash<'a>(texts: impl IntoIterator<Item = &'a str>) -> u64 {
    texts
        .into_iter()
        .flat_map(str::bytes)
        .fold(0xcbf2_9ce4_8422_2325, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

fn number(from: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    from.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

/// Whether the file is good and made of the shaders with this hash. Programs before damage are in
/// `programs` nevertheless, and are written again with the next file.
pub fn read(from: &mut impl Read, hash: u64, programs: &mut StoredPrograms) -> bool {
    let result = (|| {
        let (magic, version) = (number(from)?, number(from)?);
        let made_of = u64::from(number(from)?) | u64::from(number(from)?) << 32;
        let count = number(from)?;
        if (magic, version, made_of) != (MAGIC, VERSION, hash) {
            return Ok(false);
        }
        for _ in 0..count {
            let (key, format, size) = (number(from)?, number(from)?, number(from)?);
            if size > MAX_SIZE {
                return Ok(false);
            }
            let mut data = Vec::new();
            from.take(size.into()).read_to_end(&mut data)?;
            if data.len() < size as usize {
                return Ok(false);
            }
            programs.insert(key, StoredProgram { format, data });
        }
        io::Result::Ok(true)
    })();
    result.unwrap_or(false)
}

pub fn write(hash: u64, programs: &StoredPrograms) -> Vec<u8> {
    let mut file = [MAGIC.to_le_bytes(), VERSION.to_le_bytes()].concat();
    file.extend(hash.to_le_bytes());
    file.extend((programs.len() as u32).to_le_bytes());
    for (key, StoredProgram { format, data }) in programs {
        for number in [*key, *format, data.len() as u32] {
            file.extend(number.to_le_bytes());
        }
        file.extend(data);
    }
    file
}
