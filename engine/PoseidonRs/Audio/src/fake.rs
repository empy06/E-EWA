//! An OpenAL without sound, for tests. It writes down every call and does what the test says.
//! Its twin for the C++ code is `Difftest/oracle/ops/audio_openal.hpp`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};

use crate::openal::{self, Al, Handle};

const OUT_OF_MEMORY: i32 = 0xa005;

struct Source {
    state: i32,
    queue: VecDeque<u32>,
    processed: usize,
    byte_offset: i32,
    seconds: f32,
    pitch: f32,
}

impl Default for Source {
    fn default() -> Self {
        Self {
            state: openal::INITIAL,
            queue: VecDeque::new(),
            processed: 0,
            byte_offset: 0,
            seconds: 0.0,
            pitch: 1.0,
        }
    }
}

pub struct FakeAl {
    log: RefCell<Vec<String>>,
    error: Cell<i32>,
    /// This many calls from now, one fails.
    pub fail_in: Cell<i32>,
    /// Whether that may also be one that asks for something or stops a source.
    pub queries_fail: Cell<bool>,
    last_id: Cell<u32>,
    last_device: Cell<Handle>,
    sources: RefCell<BTreeMap<u32, Source>>,
    /// How many there are.
    pub devices: Cell<i32>,
    /// Whether they are only in the older of the two lists.
    pub old_list_only: Cell<bool>,
    pub efx: Cell<bool>,
    /// Samples from the microphone that wait.
    pub captured: Cell<i32>,
    pub next_sample: Cell<i16>,
}

impl Default for FakeAl {
    fn default() -> Self {
        Self {
            log: RefCell::default(),
            error: Cell::new(openal::NO_ERROR),
            fail_in: Cell::new(0),
            queries_fail: Cell::new(true),
            last_id: Cell::new(0),
            last_device: Cell::new(0),
            sources: RefCell::default(),
            devices: Cell::new(2),
            old_list_only: Cell::new(false),
            efx: Cell::new(true),
            captured: Cell::new(0),
            next_sample: Cell::new(0),
        }
    }
}

impl FakeAl {
    pub fn log(&self, text: String) {
        self.log.borrow_mut().push(text);
    }

    /// The calls since the last time.
    pub fn take_log(&self) -> Vec<String> {
        self.log.take()
    }

    /// Every call except `get_error` comes here. Returns whether it works.
    fn call(&self, text: String) -> bool {
        self.log(text);
        let fail_in = self.fail_in.get();
        self.fail_in.set((fail_in - 1).max(0));
        if fail_in == 1 {
            self.error.set(OUT_OF_MEMORY);
        }
        fail_in != 1
    }

    fn query(&self, text: String) -> bool {
        if self.queries_fail.get() {
            self.call(text)
        } else {
            self.log(text);
            true
        }
    }

    fn new_id(&self) -> u32 {
        self.last_id.set(self.last_id.get() + 1);
        self.last_id.get()
    }

    fn generate(&self, name: &str) -> u32 {
        if self.call(format!("{name} 1")) {
            self.new_id()
        } else {
            0
        }
    }

    fn new_device(&self, call: String) -> Handle {
        if !self.call(call) {
            return 0;
        }
        self.last_device.set(self.last_device.get() + 1);
        self.last_device.get()
    }

    fn with<T>(&self, source: u32, change: impl FnOnce(&mut Source) -> T) -> T {
        change(self.sources.borrow_mut().entry(source).or_default())
    }

    /// Plays, for all sources: how many buffers end, and where in the next one it is.
    pub fn advance(&self, buffers: usize, byte_offset: i32, seconds: f32) {
        for source in self.sources.borrow_mut().values_mut() {
            if source.state != openal::PLAYING {
                continue;
            }
            source.processed = (source.processed + buffers).min(source.queue.len());
            source.byte_offset = byte_offset;
            source.seconds = seconds;
            if source.processed == source.queue.len() && buffers > 0 {
                source.state = openal::STOPPED;
            }
        }
    }
}

/// The bits of a number. Which NaN comes out of a calculation is up to the compiler.
pub fn hex(value: f32) -> String {
    let bits = if value.is_nan() { 0x7fc0_0000 } else { value.to_bits() };
    format!("{bits:08x}")
}

fn numbers(values: &[f32]) -> String {
    values.iter().map(|&value| hex(value)).collect::<Vec<_>>().join(" ")
}

fn name_of(name: Option<&[u8]>) -> String {
    name.map_or("default".into(), |name| String::from_utf8_lossy(name).into_owned())
}

fn hash(data: &[u8]) -> u64 {
    let step = |hash: u64, &byte: &u8| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    data.iter().fold(0xcbf2_9ce4_8422_2325, step)
}

impl Al for FakeAl {
    fn get_error(&self) -> i32 {
        let error = self.error.replace(openal::NO_ERROR);
        self.log(format!("get_error {error}"));
        error
    }

    fn gen_buffers(&self, ids: &mut [u32]) {
        if self.call(format!("gen_buffers {}", ids.len())) {
            ids.fill_with(|| self.new_id());
        }
    }
    fn delete_buffers(&self, ids: &[u32]) {
        let ids: Vec<_> = ids.iter().map(u32::to_string).collect();
        self.call(format!("delete_buffers {}", ids.join(" ")));
    }
    fn buffer_data(&self, buffer: u32, format: i32, data: &[u8], frequency: i32) {
        let (size, hash) = (data.len(), hash(data));
        self.call(format!("buffer_data {buffer} {format} {size} {frequency} {hash:016x}"));
    }

    fn gen_source(&self) -> u32 {
        self.generate("gen_source")
    }
    fn delete_source(&self, source: u32) {
        self.call(format!("delete_source {source}"));
        self.sources.borrow_mut().remove(&source);
    }
    fn source_i(&self, source: u32, what: i32, value: i32) {
        self.call(format!("source_i {source} {what} {value}"));
    }
    fn source_3i(&self, source: u32, what: i32, [x, y, z]: [i32; 3]) {
        self.call(format!("source_3i {source} {what} {x} {y} {z}"));
    }
    fn source_f(&self, source: u32, what: i32, value: f32) {
        let works = self.call(format!("source_f {source} {what} {}", hex(value)));
        if works && what == openal::PITCH {
            self.with(source, |source| source.pitch = value);
        }
    }
    fn source_3f(&self, source: u32, what: i32, value: [f32; 3]) {
        self.call(format!("source_3f {source} {what} {}", numbers(&value)));
    }
    fn get_source_i(&self, source: u32, what: i32, value: i32) -> i32 {
        if !self.query(format!("get_source_i {source} {what}")) {
            return value;
        }
        self.with(source, |source| match what {
            openal::SOURCE_STATE => source.state,
            openal::BUFFERS_QUEUED => source.queue.len() as i32,
            openal::BUFFERS_PROCESSED => source.processed as i32,
            _ => source.byte_offset,
        })
    }
    fn get_source_f(&self, source: u32, what: i32, value: f32) -> f32 {
        if !self.query(format!("get_source_f {source} {what}")) {
            return value;
        }
        let pitch = what == openal::PITCH;
        self.with(source, |source| if pitch { source.pitch } else { source.seconds })
    }
    fn source_play(&self, source: u32) {
        if self.call(format!("source_play {source}")) {
            self.with(source, |source| source.state = openal::PLAYING);
        }
    }
    fn source_pause(&self, source: u32) {
        let works = self.call(format!("source_pause {source}"));
        self.with(source, |source| {
            if works && source.state == openal::PLAYING {
                source.state = openal::PAUSED;
            }
        });
    }
    fn source_stop(&self, source: u32) {
        if self.query(format!("source_stop {source}")) {
            self.with(source, |source| {
                source.state = openal::STOPPED;
                source.processed = source.queue.len();
            });
        }
    }
    fn source_rewind(&self, source: u32) {
        if self.call(format!("source_rewind {source}")) {
            self.with(source, |source| source.state = openal::INITIAL);
        }
    }
    fn source_queue_buffer(&self, source: u32, buffer: u32) {
        if self.call(format!("source_queue_buffer {source} {buffer}")) {
            self.with(source, |source| source.queue.push_back(buffer));
        }
    }
    fn source_unqueue_buffer(&self, source: u32) -> u32 {
        let works = self.query(format!("source_unqueue_buffer {source}"));
        self.with(source, |source| {
            if !works || source.processed == 0 {
                return 0;
            }
            source.processed -= 1;
            source.queue.pop_front().unwrap_or(0)
        })
    }

    fn distance_model(&self, model: i32) {
        self.call(format!("distance_model {model}"));
    }
    fn doppler_factor(&self, factor: f32) {
        self.call(format!("doppler_factor {}", hex(factor)));
    }
    fn listener_f(&self, what: i32, value: f32) {
        self.call(format!("listener_f {what} {}", hex(value)));
    }
    fn listener_3f(&self, what: i32, value: [f32; 3]) {
        self.call(format!("listener_3f {what} {}", numbers(&value)));
    }
    fn listener_orientation(&self, forward_and_up: &[f32; 6]) {
        self.call(format!("listener_orientation {}", numbers(forward_and_up)));
    }

    fn gen_effect_slot(&self) -> u32 {
        self.generate("gen_effect_slot")
    }
    fn delete_effect_slot(&self, slot: u32) {
        self.call(format!("delete_effect_slot {slot}"));
    }
    fn effect_slot_i(&self, slot: u32, what: i32, value: i32) {
        self.call(format!("effect_slot_i {slot} {what} {value}"));
    }
    fn gen_effect(&self) -> u32 {
        self.generate("gen_effect")
    }
    fn delete_effect(&self, effect: u32) {
        self.call(format!("delete_effect {effect}"));
    }
    fn effect_i(&self, effect: u32, what: i32, value: i32) {
        self.call(format!("effect_i {effect} {what} {value}"));
    }
    fn effect_f(&self, effect: u32, what: i32, value: f32) {
        self.call(format!("effect_f {effect} {what} {}", hex(value)));
    }
    fn effect_3f(&self, effect: u32, what: i32, value: [f32; 3]) {
        self.call(format!("effect_3f {effect} {what} {}", numbers(&value)));
    }

    fn open_device(&self, name: Option<&[u8]>) -> Handle {
        self.new_device(format!("open_device {}", name_of(name)))
    }
    fn close_device(&self, device: Handle) {
        self.call(format!("close_device {device}"));
    }
    fn create_context(&self, device: Handle) -> Handle {
        self.new_device(format!("create_context {device}"))
    }
    fn destroy_context(&self, context: Handle) {
        self.call(format!("destroy_context {context}"));
    }
    fn make_context_current(&self, context: Handle) -> bool {
        self.call(format!("make_context_current {context}"))
    }
    fn process_context(&self, context: Handle) {
        self.call(format!("process_context {context}"));
    }
    fn suspend_context(&self, context: Handle) {
        self.call(format!("suspend_context {context}"));
    }
    fn has_efx(&self, device: Handle) -> bool {
        self.call(format!("has_efx {device}")) && self.efx.get()
    }
    fn device_name(&self, device: Handle) -> Option<Vec<u8>> {
        let what = openal::DEVICE_SPECIFIER;
        let works = self.call(format!("get_string {device} {what}"));
        works.then(|| format!("device {what}").into_bytes())
    }
    fn device_names(&self, what: i32) -> Option<Vec<Vec<u8>>> {
        if !self.call(format!("get_string 0 {what}")) {
            return None;
        }
        let hidden = what == openal::ALL_DEVICES_SPECIFIER && self.old_list_only.get();
        let count = if hidden { 0 } else { self.devices.get() };
        Some((0..count).map(|i| format!("device {i}").into_bytes()).collect())
    }

    fn capture_open_device(
        &self,
        name: Option<&[u8]>,
        frequency: u32,
        format: i32,
        samples: i32,
    ) -> Handle {
        let name = name_of(name);
        self.new_device(format!("capture_open_device {frequency} {format} {samples} {name}"))
    }
    fn capture_close_device(&self, device: Handle) {
        self.call(format!("capture_close_device {device}"));
    }
    fn capture_start(&self, device: Handle) {
        self.call(format!("capture_start {device}"));
    }
    fn capture_stop(&self, device: Handle) {
        self.call(format!("capture_stop {device}"));
    }
    fn captured_samples(&self, device: Handle) -> i32 {
        let works = self.query(format!("get_integer {device} {}", openal::CAPTURE_SAMPLES));
        if works {
            self.captured.get()
        } else {
            0
        }
    }
    fn capture_samples(&self, device: Handle, samples: &mut [i16]) {
        self.call(format!("capture_samples {device} {}", samples.len()));
        for sample in &mut *samples {
            *sample = self.next_sample.get();
            self.next_sample.set(sample.wrapping_mul(13).wrapping_add(7));
        }
        self.captured.set(self.captured.get() - samples.len() as i32);
    }
}

/// A sound file in which every byte is the end of its offset.
pub struct Counting(pub i32);

impl crate::stream::Samples for Counting {
    fn read(&mut self, offset: i32, to: &mut [u8]) -> i32 {
        let count = (to.len() as i32).min(self.0 - offset);
        (offset..offset + count.max(0)).zip(to).for_each(|(i, byte)| *byte = i as u8);
        count
    }
}
