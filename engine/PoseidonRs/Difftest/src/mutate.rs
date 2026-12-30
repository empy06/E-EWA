//! Deterministic damage to input files.

pub struct Rng(u64);

impl Rng {
    pub const fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const INTERESTING: [i32; 12] = [0, 1, -1, 2, 7, 127, 255, 1023, 1024, 65536, i32::MAX, i32::MIN];

/// One to three random edits: flipped bytes, overwritten integers, cuts, repeats.
///
/// Half the edits land in the first 256 bytes, where headers live.
pub fn mutate(data: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut data = data.to_vec();
    for _ in 0..=rng.below(3) {
        if data.is_empty() {
            data.push(rng.next() as u8);
            continue;
        }
        let range = if rng.below(2) == 0 { data.len().min(256) } else { data.len() };
        let at = rng.below(range);
        match rng.below(8) {
            0..=2 => data[at] = rng.next() as u8,
            3 => data[at] ^= 1 << rng.below(8),
            4 | 5 => {
                let value = if rng.below(2) == 0 {
                    INTERESTING[rng.below(INTERESTING.len())]
                } else {
                    rng.below(4096) as i32
                };
                let end = (at + 4).min(data.len());
                data[at..end].copy_from_slice(&value.to_le_bytes()[..end - at]);
            }
            6 => data.truncate(at),
            _ => {
                let end = (at + 1 + rng.below(32)).min(data.len());
                let piece = data[at..end].to_vec();
                data.splice(at..at, piece);
            }
        }
    }
    data
}
