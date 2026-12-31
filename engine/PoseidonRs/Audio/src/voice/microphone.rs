//! The microphone, and hearing oneself in the sound settings:
//! `PoseidonOpenAL/Voice/VoNCaptureOpenAL.cpp` and `MicLoopbackOpenAL.cpp`.

use crate::openal::{self, unqueue_all, Al, Handle};

/// `VoNCaptureOpenAL`
#[derive(Default)]
pub struct Capture {
    device: Handle,
    sample_rate: i32,
    capturing: bool,
    peak: f32,
}

impl Capture {
    /// Opens a device by name, or the default one. It closes the last one in any case.
    pub fn open(
        &mut self,
        al: &dyn Al,
        name: Option<&[u8]>,
        sample_rate: i32,
        buffer_samples: i32,
    ) -> bool {
        self.close(al);
        self.sample_rate = sample_rate;
        let format = openal::FORMAT_MONO16;
        self.device = al.capture_open_device(name, sample_rate as u32, format, buffer_samples);
        self.is_open()
    }

    pub fn close(&mut self, al: &dyn Al) {
        if !self.is_open() {
            return;
        }
        self.stop(al);
        al.capture_close_device(self.device);
        self.device = 0;
    }

    pub fn start(&mut self, al: &dyn Al) {
        if self.is_open() && !self.capturing {
            al.capture_start(self.device);
            self.capturing = true;
        }
    }

    pub fn stop(&mut self, al: &dyn Al) {
        if self.is_open() && self.capturing {
            al.capture_stop(self.device);
            self.capturing = false;
        }
    }

    /// How many samples wait.
    pub fn available(&self, al: &dyn Al) -> i32 {
        if self.is_open() {
            al.captured_samples(self.device)
        } else {
            0
        }
    }

    /// Returns how many samples there were.
    pub fn read(&mut self, al: &dyn Al, to: &mut [i16]) -> usize {
        let available = usize::try_from(self.available(al)).unwrap_or(0);
        let count = available.min(to.len());
        let to = &mut to[..count];
        if count > 0 {
            al.capture_samples(self.device, to);
            // The lowest value of all has no positive counterpart and does not count.
            let peak = to.iter().map(|sample| sample.wrapping_abs()).fold(0, i16::max);
            self.peak = f32::from(peak) / 32767.0;
        }
        count
    }

    pub fn is_open(&self) -> bool {
        self.device != 0
    }
    pub fn is_capturing(&self) -> bool {
        self.capturing
    }
    pub fn sample_rate(&self) -> i32 {
        self.sample_rate
    }
    /// How loud the last samples were at most, from 0 to 1.
    pub fn peak(&self) -> f32 {
        self.peak
    }
}

/// `VoNCaptureOpenAL::ListDevices`
pub fn capture_devices(al: &dyn Al) -> Vec<Vec<u8>> {
    al.device_names(openal::CAPTURE_DEVICE_SPECIFIER).unwrap_or_default()
}

const LOOPBACK_BUFFERS: usize = 4;
/// Samples in a buffer: 64 ms.
pub const LOOPBACK_SAMPLES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opened {
    Yes,
    NoSource,
    NoBuffers,
}

/// `MicLoopbackOpenAL`: plays what the microphone hears.
#[derive(Default)]
pub struct Loopback {
    source: u32,
    free: Vec<u32>,
    sample_rate: i32,
}

impl Loopback {
    pub fn open(&mut self, al: &dyn Al, sample_rate: i32) -> Opened {
        if self.is_open() {
            return Opened::Yes;
        }
        al.get_error();
        let source = al.gen_source();
        if al.get_error() != openal::NO_ERROR || source == 0 {
            return Opened::NoSource;
        }
        // At full volume, whatever the volume controls say.
        al.source_3f(source, openal::POSITION, [0.0; 3]);
        al.source_3f(source, openal::VELOCITY, [0.0; 3]);
        al.source_i(source, openal::LOOPING, false.into());
        al.source_i(source, openal::SOURCE_RELATIVE, true.into());
        al.source_f(source, openal::GAIN, 1.0);
        let mut buffers = [0; LOOPBACK_BUFFERS];
        al.gen_buffers(&mut buffers);
        if al.get_error() != openal::NO_ERROR {
            al.delete_source(source);
            return Opened::NoBuffers;
        }
        self.free = buffers.to_vec();
        self.source = source;
        self.sample_rate = sample_rate;
        Opened::Yes
    }

    pub fn close(&mut self, al: &dyn Al) {
        if !self.is_open() {
            return;
        }
        al.source_stop(self.source);
        unqueue_all(al, self.source, |buffer| self.free.extend((buffer != 0).then_some(buffer)));
        if !self.free.is_empty() {
            al.delete_buffers(&self.free);
            self.free.clear();
        }
        al.delete_source(self.source);
        self.source = 0;
        self.sample_rate = 0;
    }

    /// The first part of `MicLoopbackOpenAL::tick`, for when it is open and the microphone is
    /// on. Returns how many times [`Loopback::queue`] can be called.
    pub fn begin_tick(&mut self, al: &dyn Al) -> usize {
        for _ in 0..al.get_source_i(self.source, openal::BUFFERS_PROCESSED, 0) {
            let buffer = al.source_unqueue_buffer(self.source);
            self.free.extend((buffer != 0).then_some(buffer));
        }
        self.free.len()
    }

    pub fn queue(&mut self, al: &dyn Al, samples: &[i16]) {
        if let Some(buffer) = self.free.pop() {
            let pcm: Vec<u8> = samples.iter().flat_map(|sample| sample.to_ne_bytes()).collect();
            al.buffer_data(buffer, openal::FORMAT_MONO16, &pcm, self.sample_rate);
            al.source_queue_buffer(self.source, buffer);
        }
    }

    /// The last part: starts it, also if it ran dry.
    pub fn end_tick(&mut self, al: &dyn Al) {
        let state = al.get_source_i(self.source, openal::SOURCE_STATE, 0);
        let queued = al.get_source_i(self.source, openal::BUFFERS_QUEUED, 0);
        if state != openal::PLAYING && queued > 0 {
            al.source_play(self.source);
        }
    }

    pub fn is_open(&self) -> bool {
        self.source != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeAl;

    #[test]
    fn records_when_it_is_on() {
        let al = FakeAl::default();
        let mut capture = Capture::default();
        assert_eq!(capture.read(&al, &mut [0; 4]), 0);
        capture.start(&al);
        assert!(!capture.is_capturing());
        assert!(capture.open(&al, None, 16000, 100));
        capture.start(&al);
        al.captured.set(3);
        let mut samples = [0; 4];
        assert_eq!(capture.read(&al, &mut samples), 3);
        assert_eq!(samples, [0, 7, 98, 0]);
        assert_eq!(capture.peak(), 98.0 / 32767.0);
        assert_eq!(capture.read(&al, &mut samples), 0);
        assert_eq!(capture.peak(), 98.0 / 32767.0);

        // Opening closes the old one.
        al.take_log();
        al.fail_in.set(3);
        assert!(!capture.open(&al, Some(b"other"), 8000, 100));
        assert_eq!(al.take_log().len(), 3);
        assert!(!capture.is_capturing() && capture.sample_rate() == 8000);
    }

    #[test]
    fn devices() {
        let al = FakeAl::default();
        assert_eq!(capture_devices(&al).len(), 2);
        al.fail_in.set(1);
        assert!(capture_devices(&al).is_empty());
    }

    #[test]
    fn plays_what_it_hears() {
        let al = FakeAl::default();
        let mut loopback = Loopback::default();
        assert_eq!(loopback.open(&al, 16000), Opened::Yes);
        assert_eq!(loopback.begin_tick(&al), LOOPBACK_BUFFERS);
        al.take_log();
        loopback.end_tick(&al);
        assert_eq!(al.take_log().len(), 2);
        loopback.queue(&al, &[1; 100]);
        loopback.end_tick(&al);
        assert!(al.take_log().iter().any(|call| call.starts_with("source_play")));
        assert_eq!(loopback.begin_tick(&al), LOOPBACK_BUFFERS - 1);
        al.advance(1, 0, 0.0);
        assert_eq!(loopback.begin_tick(&al), LOOPBACK_BUFFERS);
        loopback.close(&al);
        assert!(!loopback.is_open());
    }

    #[test]
    fn needs_a_source_and_buffers() {
        for (fail, expected) in [(1, Opened::NoSource), (7, Opened::NoBuffers)] {
            let al = FakeAl::default();
            al.fail_in.set(fail);
            let mut loopback = Loopback::default();
            assert_eq!(loopback.open(&al, 16000), expected);
            assert!(!loopback.is_open());
        }
    }
}
