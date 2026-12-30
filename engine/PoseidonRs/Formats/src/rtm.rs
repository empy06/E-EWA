//! RTM bone animations: `engine/Poseidon/Asset/Formats/RTM/RTMReader.hpp`.
//!
//! The C++ reader is a template used with two kinds of stream, which leave different values
//! behind when the input ends early. [`Input`] keeps that difference; on complete input there
//! is none.
//!
//! Left out: `readRTMFromFile` (use `std::fs::read`) and the unused `setIdentity`.

use poseidon_core::{text, InStream};

const NAME_LEN: usize = 32;
const MAX_PHASES: i32 = 100_000;
const MAX_BONES: i32 = 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Version {
    #[default]
    Unknown,
    /// `RTM_0100`: the step has only a z component.
    V100,
    /// `RTM_0101`
    V101,
}

/// Aside, up, direction and position of a bone.
pub type BoneTransform = [f32; 12];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Phase {
    pub time: f32,
    /// One per bone. Empty until the phases are read.
    pub transforms: Vec<BoneTransform>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Animation {
    pub version: Version,
    pub step: [f32; 3],
    /// Lowercase.
    pub bone_names: Vec<Vec<u8>>,
    pub phases: Vec<Phase>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RtmError {
    BadMagic,
    BadCount,
    Truncated,
}

impl std::fmt::Display for RtmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BadMagic => "not an RTM animation",
            Self::BadCount => "invalid number of phases or bones",
            Self::Truncated => "unexpected end of data",
        })
    }
}

impl std::error::Error for RtmError {}

/// A stream the reader can work on.
pub trait Input {
    /// Fill `dst`. On a short read, report the error and do what the C++ stream does to `dst`.
    fn read(&mut self, dst: &mut [u8]) -> Result<(), RtmError>;
}

impl<T: Input + ?Sized> Input for &mut T {
    fn read(&mut self, dst: &mut [u8]) -> Result<(), RtmError> {
        (**self).read(dst)
    }
}

/// `QIStream`: a short read leaves `dst` alone.
impl Input for InStream<'_> {
    fn read(&mut self, dst: &mut [u8]) -> Result<(), RtmError> {
        InStream::read(self, dst);
        if self.fail() {
            Err(RtmError::Truncated)
        } else {
            Ok(())
        }
    }
}

/// `std::istream`: a short read stores the bytes there are, and later reads do nothing.
#[derive(Clone, Debug)]
pub struct StdStream<'a> {
    rest: &'a [u8],
    fail: bool,
}

impl<'a> StdStream<'a> {
    pub const fn new(data: &'a [u8]) -> Self {
        Self { rest: data, fail: false }
    }

    /// Number of bytes not read yet.
    pub const fn rest(&self) -> usize {
        self.rest.len()
    }
}

impl Input for StdStream<'_> {
    fn read(&mut self, dst: &mut [u8]) -> Result<(), RtmError> {
        if !self.fail {
            let n = dst.len().min(self.rest.len());
            let (bytes, rest) = self.rest.split_at(n);
            dst[..n].copy_from_slice(bytes);
            self.rest = rest;
            self.fail = n < dst.len();
        }
        if self.fail {
            Err(RtmError::Truncated)
        } else {
            Ok(())
        }
    }
}

/// One read for all of `values`. Those cut off by the end of the input keep their old bytes.
fn read_floats(input: &mut impl Input, values: &mut [f32]) -> Result<(), RtmError> {
    let mut bytes: Vec<u8> = values.iter().flat_map(|value| value.to_le_bytes()).collect();
    let result = input.read(&mut bytes);
    for (chunk, value) in bytes.chunks_exact(4).zip(values) {
        *value = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    result
}

fn read_i32(input: &mut impl Input) -> Result<i32, RtmError> {
    let mut bytes = [0; 4];
    input.read(&mut bytes)?;
    Ok(i32::from_le_bytes(bytes))
}

impl Animation {
    /// `readRTMFromMemory`.
    pub fn parse(data: &[u8]) -> Result<Self, RtmError> {
        let mut animation = Self::default();
        animation.read(&mut StdStream::new(data))?;
        Ok(animation)
    }

    /// Replace the contents with what `input` holds. After an error, what was read before it
    /// can still be seen, as in C++.
    pub fn read(&mut self, input: &mut impl Input) -> Result<(), RtmError> {
        self.read_header(input)?;
        self.read_phases(input)
    }

    /// Everything but the phase data: afterwards `phases` has the right length, but its
    /// elements are empty. Leaves `input` at the first phase.
    pub fn read_header(&mut self, input: &mut impl Input) -> Result<(), RtmError> {
        *self = Self::default();
        let mut magic = [0; 8];
        input.read(&mut magic)?;
        let stored_step = match &magic {
            b"RTM_0100" => {
                self.version = Version::V100;
                &mut self.step[2..]
            }
            b"RTM_0101" => {
                self.version = Version::V101;
                &mut self.step[..]
            }
            _ => return Err(RtmError::BadMagic),
        };
        for value in stored_step.chunks_mut(1) {
            read_floats(input, value)?;
        }
        let phase_count = read_i32(input)?;
        let bone_count = read_i32(input)?;
        if !(0..=MAX_PHASES).contains(&phase_count) || !(0..=MAX_BONES).contains(&bone_count) {
            return Err(RtmError::BadCount);
        }

        self.bone_names.resize(bone_count as usize, Vec::new());
        for bone in &mut self.bone_names {
            let mut name = [0; NAME_LEN];
            input.read(&mut name)?;
            *bone = text::to_lower(text::until_nul(&name));
        }
        self.phases.resize(phase_count as usize, Phase::default());
        Ok(())
    }

    /// The phase data. Call after [`Self::read_header`].
    pub fn read_phases(&mut self, input: &mut impl Input) -> Result<(), RtmError> {
        for phase in &mut self.phases {
            read_floats(input, std::slice::from_mut(&mut phase.time))?;
            phase.transforms.resize(self.bone_names.len(), BoneTransform::default());
            for transform in &mut phase.transforms {
                // The bone's name is repeated here and ignored.
                input.read(&mut [0; NAME_LEN])?;
                read_floats(input, transform)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/rtm/");
        std::fs::read(format!("{dir}marker_motion.rtm")).unwrap()
    }

    #[test]
    fn complete_file() {
        let animation = Animation::parse(&fixture()).unwrap();
        assert_eq!((animation.version, animation.step), (Version::V101, [0.0; 3]));
        assert_eq!(animation.bone_names, [b"pole", b"flag"]);
        assert_eq!(animation.phases.iter().map(|p| p.time).collect::<Vec<_>>(), [0.0, 1.0]);
        assert!(animation.phases.iter().all(|p| p.transforms.len() == 2));
        let pole = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
        assert_eq!(animation.phases[0].transforms[0], pole);
    }

    #[test]
    fn header_first() {
        let data = fixture();
        let mut input = InStream::new(&data);
        let mut animation = Animation::default();
        animation.read_header(&mut input).unwrap();
        assert_eq!((animation.bone_names.len(), animation.phases.len()), (2, 2));
        assert!(animation.phases.iter().all(|p| p.transforms.is_empty()));
        animation.read_phases(&mut input).unwrap();
        assert_eq!(animation, Animation::parse(&data).unwrap());
    }

    #[test]
    fn unterminated_bone_name() {
        let mut data = b"RTM_0100".to_vec();
        for value in [2.0f32.to_le_bytes(), 0i32.to_le_bytes(), 1i32.to_le_bytes()] {
            data.extend(value);
        }
        data.extend([b'A'; NAME_LEN]);
        let animation = Animation::parse(&data).unwrap();
        assert_eq!(animation.step, [0.0, 0.0, 2.0]);
        assert_eq!(animation.bone_names, [[b'a'; NAME_LEN]]);
    }

    #[test]
    fn bad_input_is_an_error() {
        let garbage = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        let mut animation = Animation::default();
        assert_eq!(animation.read(&mut InStream::new(&garbage)), Err(RtmError::BadMagic));
        assert_eq!(animation, Animation::default());
        assert_eq!(Animation::parse(b"RTM_"), Err(RtmError::Truncated));
        for (at, limit) in [(20, MAX_PHASES), (24, MAX_BONES)] {
            for bad in [-1, limit + 1] {
                let mut data = fixture();
                data[at..at + 4].copy_from_slice(&bad.to_le_bytes());
                assert_eq!(Animation::parse(&data), Err(RtmError::BadCount));
            }
        }
    }

    #[test]
    fn short_reads_depend_on_the_stream() {
        let mut data = fixture();
        // Two bytes into the second phase's time, which is 1.0.
        data.truncate(28 + 64 + 164 + 2);
        data[28 + 64 + 164] = 7;
        let mut standard = Animation::default();
        assert_eq!(standard.read(&mut StdStream::new(&data)), Err(RtmError::Truncated));
        assert_eq!(standard.phases[1].time.to_bits(), 7);
        let mut engine = Animation::default();
        assert_eq!(engine.read(&mut InStream::new(&data)), Err(RtmError::Truncated));
        assert_eq!(engine.phases[1].time.to_bits(), 0);
        assert_eq!(standard.phases[0], engine.phases[0]);
    }
}
