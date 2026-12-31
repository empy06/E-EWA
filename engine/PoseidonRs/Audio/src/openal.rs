//! OpenAL as the sound engine sees it. The game loads the library itself and passes an
//! implementation to every call; see `PoseidonOpenAL/OpenALRuntime.hpp`.

/// A device or a context; 0 is none.
pub type Handle = usize;

pub const NO_ERROR: i32 = 0;

pub const SOURCE_RELATIVE: i32 = 0x202;
pub const PITCH: i32 = 0x1003;
pub const POSITION: i32 = 0x1004;
pub const VELOCITY: i32 = 0x1006;
pub const LOOPING: i32 = 0x1007;
pub const BUFFER: i32 = 0x1009;
pub const GAIN: i32 = 0x100a;
pub const ORIENTATION: i32 = 0x100f;
pub const SOURCE_STATE: i32 = 0x1010;
pub const INITIAL: i32 = 0x1011;
pub const PLAYING: i32 = 0x1012;
pub const PAUSED: i32 = 0x1013;
pub const STOPPED: i32 = 0x1014;
pub const BUFFERS_QUEUED: i32 = 0x1015;
pub const BUFFERS_PROCESSED: i32 = 0x1016;
pub const REFERENCE_DISTANCE: i32 = 0x1020;
pub const ROLLOFF_FACTOR: i32 = 0x1021;
pub const MAX_DISTANCE: i32 = 0x1023;
pub const SEC_OFFSET: i32 = 0x1024;
pub const BYTE_OFFSET: i32 = 0x1026;
pub const FORMAT_MONO8: i32 = 0x1100;
pub const FORMAT_MONO16: i32 = 0x1101;
pub const FORMAT_STEREO8: i32 = 0x1102;
pub const FORMAT_STEREO16: i32 = 0x1103;
pub const INVERSE_DISTANCE_CLAMPED: i32 = 0xd002;

pub const AUXILIARY_SEND_FILTER: i32 = 0x20006;
pub const FILTER_NULL: i32 = 0;
pub const EFFECTSLOT_NULL: i32 = 0;
pub const EFFECTSLOT_EFFECT: i32 = 1;
pub const EFFECT_NULL: i32 = 0;
pub const EFFECT_TYPE: i32 = 0x8001;
pub const EFFECT_EAXREVERB: i32 = 0x8000;

pub const DEVICE_SPECIFIER: i32 = 0x1005;
pub const ALL_DEVICES_SPECIFIER: i32 = 0x1013;
pub const CAPTURE_DEVICE_SPECIFIER: i32 = 0x310;
pub const CAPTURE_SAMPLES: i32 = 0x312;

/// One method per OpenAL function, named like it. What the functions for querying find is 0 if
/// there is an error, unless said otherwise.
pub trait Al {
    fn get_error(&self) -> i32;

    /// Leaves the ids alone if it fails.
    fn gen_buffers(&self, ids: &mut [u32]);
    fn delete_buffers(&self, ids: &[u32]);
    fn buffer_data(&self, buffer: u32, format: i32, data: &[u8], frequency: i32);

    fn gen_source(&self) -> u32;
    fn delete_source(&self, source: u32);
    fn source_i(&self, source: u32, what: i32, value: i32);
    fn source_3i(&self, source: u32, what: i32, value: [i32; 3]);
    fn source_f(&self, source: u32, what: i32, value: f32);
    fn source_3f(&self, source: u32, what: i32, value: [f32; 3]);
    /// `value` if there is an error.
    fn get_source_i(&self, source: u32, what: i32, value: i32) -> i32;
    /// `value` if there is an error.
    fn get_source_f(&self, source: u32, what: i32, value: f32) -> f32;
    fn source_play(&self, source: u32);
    fn source_pause(&self, source: u32);
    fn source_stop(&self, source: u32);
    fn source_rewind(&self, source: u32);
    fn source_queue_buffer(&self, source: u32, buffer: u32);
    fn source_unqueue_buffer(&self, source: u32) -> u32;

    fn distance_model(&self, model: i32);
    fn doppler_factor(&self, factor: f32);
    fn listener_f(&self, what: i32, value: f32);
    fn listener_3f(&self, what: i32, value: [f32; 3]);
    fn listener_orientation(&self, forward_and_up: &[f32; 6]);

    fn gen_effect_slot(&self) -> u32;
    fn delete_effect_slot(&self, slot: u32);
    fn effect_slot_i(&self, slot: u32, what: i32, value: i32);
    fn gen_effect(&self) -> u32;
    fn delete_effect(&self, effect: u32);
    fn effect_i(&self, effect: u32, what: i32, value: i32);
    fn effect_f(&self, effect: u32, what: i32, value: f32);
    fn effect_3f(&self, effect: u32, what: i32, value: [f32; 3]);

    /// `None` for the default device.
    fn open_device(&self, name: Option<&[u8]>) -> Handle;
    fn close_device(&self, device: Handle);
    fn create_context(&self, device: Handle) -> Handle;
    fn destroy_context(&self, context: Handle);
    fn make_context_current(&self, context: Handle) -> bool;
    fn process_context(&self, context: Handle);
    fn suspend_context(&self, context: Handle);
    fn has_efx(&self, device: Handle) -> bool;
    fn device_name(&self, device: Handle) -> Option<Vec<u8>>;
    /// The names of all devices, one of the `SPECIFIER`s.
    fn device_names(&self, what: i32) -> Option<Vec<Vec<u8>>>;

    fn capture_open_device(
        &self,
        name: Option<&[u8]>,
        frequency: u32,
        format: i32,
        samples: i32,
    ) -> Handle;
    fn capture_close_device(&self, device: Handle);
    fn capture_start(&self, device: Handle);
    fn capture_stop(&self, device: Handle);
    fn captured_samples(&self, device: Handle) -> i32;
    fn capture_samples(&self, device: Handle, samples: &mut [i16]);
}

/// Takes everything off the queue of a stopped source.
pub(crate) fn unqueue_all(al: &dyn Al, source: u32, mut done: impl FnMut(u32)) {
    for _ in 0..al.get_source_i(source, BUFFERS_QUEUED, 0) {
        done(al.source_unqueue_buffer(source));
    }
}
