//! Puts the packets of a speaker in order: `Poseidon/Audio/Voice/VonBuffer.cpp`.

/// `VoNJitterPush`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Push {
    Accepted,
    /// It is not as long as a frame has to be.
    BadSize,
    Duplicate,
    /// The buffer is not long enough to go back there.
    TooOld,
    /// It is so far ahead that everything before it was dropped.
    Resync,
    Full,
}

/// What came of [`JitterBuffer::pull`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Pull {
    /// There is none, or no room for it.
    Nothing,
    Frame,
    /// The next frame did not come, but there are some behind it.
    Silence,
}

#[derive(Clone, Default)]
struct Frame {
    origin: u64,
    valid: bool,
    pcm: Vec<i16>,
}

/// `VoNJitterBuffer`. A frame says where it belongs with its origin, the number of samples
/// before it.
pub struct JitterBuffer {
    frames: Vec<Frame>,
    frame_samples: i32,
    /// Of the frame to pull next.
    next_origin: u64,
    started: bool,
    gaps: i32,
}

impl JitterBuffer {
    /// For so many frames of so many samples.
    pub fn new(capacity: i32, frame_samples: i32) -> Self {
        // DIVERGENCE: C++ throws an exception if one of the two is below 0.
        let size = |count: i32| usize::try_from(count).unwrap_or(0);
        let frame = Frame { pcm: vec![0; size(frame_samples)], ..Frame::default() };
        Self {
            frames: vec![frame; size(capacity)],
            frame_samples,
            next_origin: 0,
            started: false,
            gaps: 0,
        }
    }

    pub fn push(&mut self, origin: u64, pcm: &[i16]) -> Push {
        // DIVERGENCE: C++ divides by 0 if frames have no samples.
        if self.frame_samples <= 0 || pcm.len() != self.frame_samples as usize {
            return Push::BadSize;
        }
        let frame_samples = self.frame_samples as u64;
        let distance = |from: u64, to: u64| (to - from) / frame_samples;
        let capacity = self.frames.len() as u64;

        if !self.started {
            self.next_origin = origin;
            self.started = true;
        }
        if origin < self.next_origin {
            if distance(origin, self.next_origin) >= capacity {
                return Push::TooOld;
            }
            self.next_origin = origin;
        }
        // What is missing before it will never come.
        let resync = distance(self.next_origin, origin) >= capacity;
        if resync {
            self.frames.iter_mut().for_each(|frame| frame.valid = false);
            self.next_origin = origin;
        }

        if self.frames.iter().any(|frame| frame.valid && frame.origin == origin) {
            return Push::Duplicate;
        }
        let Some(free) = self.frames.iter_mut().find(|frame| !frame.valid) else {
            return Push::Full;
        };
        free.origin = origin;
        free.valid = true;
        free.pcm.copy_from_slice(pcm);
        if resync {
            Push::Resync
        } else {
            Push::Accepted
        }
    }

    /// Writes the next frame to the beginning of `out`.
    ///
    /// A frame whose origin is not a whole number of frames away from the others never has its
    /// turn. It is dropped once it is behind, or there would be silence without end.
    pub fn pull(&mut self, out: &mut [i16]) -> Pull {
        let Some(out) = out.get_mut(..self.frame_size()).filter(|_| self.started) else {
            return Pull::Nothing;
        };
        let next = self.next_origin;
        for frame in &mut self.frames {
            frame.valid &= (frame.origin.wrapping_sub(next) as i64) >= 0;
        }
        if self.buffered() == 0 {
            return Pull::Nothing;
        }
        self.next_origin = next.wrapping_add(self.frame_samples as u64);
        // There is only one of them.
        let frame = self.frames.iter_mut().find(|frame| frame.valid && frame.origin == next);
        if let Some(frame) = frame {
            out.copy_from_slice(&frame.pcm);
            frame.valid = false;
            Pull::Frame
        } else {
            out.fill(0);
            self.gaps = self.gaps.wrapping_add(1);
            Pull::Silence
        }
    }

    pub fn reset(&mut self) {
        self.frames.iter_mut().for_each(|frame| frame.valid = false);
        self.next_origin = 0;
        self.started = false;
        self.gaps = 0;
    }

    /// How many frames wait.
    pub fn buffered(&self) -> usize {
        self.frames.iter().filter(|frame| frame.valid).count()
    }

    /// In samples.
    pub fn frame_size(&self) -> usize {
        self.frame_samples.max(0) as usize
    }

    pub fn started(&self) -> bool {
        self.started
    }
    pub fn next_origin(&self) -> u64 {
        self.next_origin
    }
    /// How many frames were silence because they did not come.
    pub fn gaps(&self) -> i32 {
        self.gaps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: [i16; 2] = [-1; 2];

    fn buffer(origins: &[u64]) -> JitterBuffer {
        let mut buffer = JitterBuffer::new(4, 2);
        for &origin in origins {
            assert_eq!(buffer.push(origin, &[origin as i16; 2]), Push::Accepted);
        }
        buffer
    }

    fn pull(buffer: &mut JitterBuffer) -> (Pull, i16) {
        let mut out = EMPTY;
        (buffer.pull(&mut out), out[1])
    }

    #[test]
    fn frames_come_out_in_order() {
        let mut buffer = buffer(&[6, 4, 10]);
        assert_eq!(pull(&mut buffer), (Pull::Frame, 4));
        assert_eq!(pull(&mut buffer), (Pull::Frame, 6));
        assert_eq!(pull(&mut buffer), (Pull::Silence, 0));
        assert_eq!(pull(&mut buffer), (Pull::Frame, 10));
        assert_eq!(pull(&mut buffer), (Pull::Nothing, -1));
        assert_eq!((buffer.gaps(), buffer.next_origin()), (1, 12));
        buffer.reset();
        assert!(!buffer.started() && buffer.gaps() == 0);
    }

    #[test]
    fn what_is_not_accepted() {
        let mut buffer = buffer(&[10, 12]);
        assert_eq!(buffer.push(12, &[0; 2]), Push::Duplicate);
        assert_eq!(buffer.push(14, &[0; 3]), Push::BadSize);
        assert_eq!(buffer.push(2, &[0; 2]), Push::TooOld);
        // Between two others.
        assert_eq!(buffer.push(11, &[0; 2]), Push::Accepted);
        assert_eq!(buffer.push(13, &[0; 2]), Push::Accepted);
        assert_eq!(buffer.push(14, &[0; 2]), Push::Full);
        assert_eq!(buffer.push(18, &[7; 2]), Push::Resync);
        assert_eq!((buffer.buffered(), pull(&mut buffer)), (1, (Pull::Frame, 7)));
    }

    #[test]
    fn frames_that_never_have_their_turn() {
        // Between two others, alone, and around the last origin there is.
        let last = u64::MAX;
        for (origins, pulls) in [(vec![4, 5, 6], 2), (vec![4, 7], 2), (vec![last - 1, last], 1)] {
            let mut buffer = buffer(&origins);
            for _ in 0..pulls {
                assert_ne!(pull(&mut buffer).0, Pull::Nothing);
            }
            assert_eq!(pull(&mut buffer).0, Pull::Nothing, "{origins:?}");
            assert_eq!(buffer.buffered(), 0);
        }
    }

    #[test]
    fn far_away_is_far_away() {
        // The lower 32 bits of the distance say that it is close.
        let far = 2 * (1 << 32);
        let mut buffer = buffer(&[4]);
        assert_eq!(buffer.push(4 + far, &[7; 2]), Push::Resync);
        assert_eq!(buffer.push(4, &[0; 2]), Push::TooOld);
        assert_eq!(pull(&mut buffer), (Pull::Frame, 7));
    }

    #[test]
    fn needs_room_for_a_frame() {
        let mut buffer = buffer(&[0]);
        assert_eq!(buffer.pull(&mut [0; 1]), Pull::Nothing);
        assert_eq!(buffer.pull(&mut [0; 3]), Pull::Frame);
    }

    #[test]
    fn sizes_that_make_no_sense() {
        assert_eq!(JitterBuffer::new(4, 0).push(0, &[]), Push::BadSize);
        assert_eq!(JitterBuffer::new(4, -1).push(0, &[]), Push::BadSize);
        let mut none = JitterBuffer::new(-1, 2);
        assert_eq!(none.push(0, &[0; 2]), Push::Full);
        assert_eq!(none.pull(&mut [0; 2]), Pull::Nothing);
    }
}
