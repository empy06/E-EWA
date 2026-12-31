//! OpenAL through the functions that C++ has loaded: `PoseidonOpenAL/OpenALRuntime.hpp`.

use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::ptr::null;

use poseidon_audio::openal::{Al, Handle};

type Id = c_uint;
type Device = *mut c_void;
type Context = *mut c_void;

type Generate = unsafe extern "C" fn(count: c_int, ids: *mut Id);
type Delete = unsafe extern "C" fn(count: c_int, ids: *const Id);
type OnId = unsafe extern "C" fn(id: Id);
type OnContext = unsafe extern "C" fn(context: Context);
type OnDevice = unsafe extern "C" fn(device: Device);
type SetInt = unsafe extern "C" fn(id: Id, what: c_int, value: c_int);
type SetFloat = unsafe extern "C" fn(id: Id, what: c_int, value: f32);

/// `OpenALRuntime::Api`, checked there. C++ promises that these can be called as OpenAL says.
/// They are null while OpenAL is not loaded; then nothing here has a source or a device, and
/// calls none of them.
#[repr(C)]
pub struct OpenAl {
    effect_slot_i: Option<SetInt>,
    buffer_data: Option<unsafe extern "C" fn(Id, c_int, *const c_void, c_int, c_int)>,
    delete_effect_slots: Option<Delete>,
    delete_buffers: Option<Delete>,
    delete_effects: Option<Delete>,
    delete_sources: Option<Delete>,
    distance_model: Option<unsafe extern "C" fn(model: c_int)>,
    doppler_factor: Option<unsafe extern "C" fn(factor: f32)>,
    effect_f: Option<SetFloat>,
    effect_fv: Option<unsafe extern "C" fn(id: Id, what: c_int, values: *const f32)>,
    effect_i: Option<SetInt>,
    gen_effect_slots: Option<Generate>,
    gen_buffers: Option<Generate>,
    gen_effects: Option<Generate>,
    gen_sources: Option<Generate>,
    get_error: Option<unsafe extern "C" fn() -> c_int>,
    get_source_f: Option<unsafe extern "C" fn(id: Id, what: c_int, value: *mut f32)>,
    get_source_3f: Option<unsafe extern "C" fn(Id, c_int, *mut f32, *mut f32, *mut f32)>,
    get_source_i: Option<unsafe extern "C" fn(id: Id, what: c_int, value: *mut c_int)>,
    listener_3f: Option<unsafe extern "C" fn(what: c_int, f32, f32, f32)>,
    listener_f: Option<unsafe extern "C" fn(what: c_int, value: f32)>,
    listener_fv: Option<unsafe extern "C" fn(what: c_int, values: *const f32)>,
    source_3f: Option<unsafe extern "C" fn(Id, c_int, f32, f32, f32)>,
    source_3i: Option<unsafe extern "C" fn(Id, c_int, c_int, c_int, c_int)>,
    source_pause: Option<OnId>,
    source_play: Option<OnId>,
    source_queue_buffers: Option<unsafe extern "C" fn(id: Id, count: c_int, buffers: *const Id)>,
    source_rewind: Option<OnId>,
    source_stop: Option<OnId>,
    source_unqueue_buffers: Option<unsafe extern "C" fn(id: Id, count: c_int, buffers: *mut Id)>,
    source_f: Option<SetFloat>,
    source_i: Option<SetInt>,
    capture_close_device: Option<unsafe extern "C" fn(device: Device) -> c_char>,
    capture_open_device:
        Option<unsafe extern "C" fn(*const c_char, c_uint, c_int, c_int) -> Device>,
    capture_samples:
        Option<unsafe extern "C" fn(device: Device, samples: *mut c_void, count: c_int)>,
    capture_start: Option<OnDevice>,
    capture_stop: Option<OnDevice>,
    close_device: Option<unsafe extern "C" fn(device: Device) -> c_char>,
    create_context:
        Option<unsafe extern "C" fn(device: Device, attributes: *const c_int) -> Context>,
    destroy_context: Option<OnContext>,
    get_integers: Option<unsafe extern "C" fn(Device, what: c_int, count: c_int, *mut c_int)>,
    get_string: Option<unsafe extern "C" fn(device: Device, what: c_int) -> *const c_char>,
    is_extension_present:
        Option<unsafe extern "C" fn(device: Device, name: *const c_char) -> c_char>,
    make_context_current: Option<unsafe extern "C" fn(context: Context) -> c_char>,
    open_device: Option<unsafe extern "C" fn(name: *const c_char) -> Device>,
    process_context: Option<OnContext>,
    suspend_context: Option<OnContext>,
}

/// A name from C++, so there is no 0 in it.
fn device_name(name: Option<&[u8]>) -> Option<CString> {
    name.map(|name| CString::new(name).unwrap_or_default())
}

fn pointer(name: &Option<CString>) -> *const c_char {
    name.as_ref().map_or(null(), |name| name.as_ptr())
}

const NOT_LOADED: &str = "OpenAL must be loaded";

/// Calls a function of the table that takes no pointers, or a pointer to an argument here.
macro_rules! call {
    ($self:ident.$name:ident($($argument:expr),*)) => {{
        // SAFETY: the table is promised to be good, and OpenAL checks ids and devices itself.
        // What a pointer leads to lives during the call and has the size given with it.
        unsafe { $self.$name.expect(NOT_LOADED)($($argument),*) }
    }};
}

impl OpenAl {
    fn generate(generate: Option<Generate>, ids: &mut [u32]) {
        // SAFETY: as in `call`.
        unsafe { generate.expect(NOT_LOADED)(ids.len() as c_int, ids.as_mut_ptr()) };
    }

    fn generate_one(generate: Option<Generate>) -> u32 {
        let mut id = [0];
        Self::generate(generate, &mut id);
        id[0]
    }
}

impl Al for OpenAl {
    fn get_error(&self) -> i32 {
        call!(self.get_error())
    }

    fn gen_buffers(&self, ids: &mut [u32]) {
        Self::generate(self.gen_buffers, ids);
    }
    fn delete_buffers(&self, ids: &[u32]) {
        call!(self.delete_buffers(ids.len() as c_int, ids.as_ptr()));
    }
    fn buffer_data(&self, buffer: u32, format: i32, data: &[u8], frequency: i32) {
        let size = data.len() as c_int;
        call!(self.buffer_data(buffer, format, data.as_ptr().cast(), size, frequency));
    }

    fn gen_source(&self) -> u32 {
        Self::generate_one(self.gen_sources)
    }
    fn delete_source(&self, source: u32) {
        call!(self.delete_sources(1, &source));
    }
    fn source_i(&self, source: u32, what: i32, value: i32) {
        call!(self.source_i(source, what, value));
    }
    fn source_3i(&self, source: u32, what: i32, [x, y, z]: [i32; 3]) {
        call!(self.source_3i(source, what, x, y, z));
    }
    fn source_f(&self, source: u32, what: i32, value: f32) {
        call!(self.source_f(source, what, value));
    }
    fn source_3f(&self, source: u32, what: i32, [x, y, z]: [f32; 3]) {
        call!(self.source_3f(source, what, x, y, z));
    }
    fn get_source_i(&self, source: u32, what: i32, mut value: i32) -> i32 {
        call!(self.get_source_i(source, what, &mut value));
        value
    }
    fn get_source_f(&self, source: u32, what: i32, mut value: f32) -> f32 {
        call!(self.get_source_f(source, what, &mut value));
        value
    }
    fn source_play(&self, source: u32) {
        call!(self.source_play(source));
    }
    fn source_pause(&self, source: u32) {
        call!(self.source_pause(source));
    }
    fn source_stop(&self, source: u32) {
        call!(self.source_stop(source));
    }
    fn source_rewind(&self, source: u32) {
        call!(self.source_rewind(source));
    }
    fn source_queue_buffer(&self, source: u32, buffer: u32) {
        call!(self.source_queue_buffers(source, 1, &buffer));
    }
    fn source_unqueue_buffer(&self, source: u32) -> u32 {
        let mut buffer = 0;
        call!(self.source_unqueue_buffers(source, 1, &mut buffer));
        buffer
    }

    fn distance_model(&self, model: i32) {
        call!(self.distance_model(model));
    }
    fn doppler_factor(&self, factor: f32) {
        call!(self.doppler_factor(factor));
    }
    fn listener_f(&self, what: i32, value: f32) {
        call!(self.listener_f(what, value));
    }
    fn listener_3f(&self, what: i32, [x, y, z]: [f32; 3]) {
        call!(self.listener_3f(what, x, y, z));
    }
    fn listener_orientation(&self, forward_and_up: &[f32; 6]) {
        call!(self.listener_fv(poseidon_audio::openal::ORIENTATION, forward_and_up.as_ptr()));
    }

    fn gen_effect_slot(&self) -> u32 {
        Self::generate_one(self.gen_effect_slots)
    }
    fn delete_effect_slot(&self, slot: u32) {
        call!(self.delete_effect_slots(1, &slot));
    }
    fn effect_slot_i(&self, slot: u32, what: i32, value: i32) {
        call!(self.effect_slot_i(slot, what, value));
    }
    fn gen_effect(&self) -> u32 {
        Self::generate_one(self.gen_effects)
    }
    fn delete_effect(&self, effect: u32) {
        call!(self.delete_effects(1, &effect));
    }
    fn effect_i(&self, effect: u32, what: i32, value: i32) {
        call!(self.effect_i(effect, what, value));
    }
    fn effect_f(&self, effect: u32, what: i32, value: f32) {
        call!(self.effect_f(effect, what, value));
    }
    fn effect_3f(&self, effect: u32, what: i32, value: [f32; 3]) {
        call!(self.effect_fv(effect, what, value.as_ptr()));
    }

    fn open_device(&self, name: Option<&[u8]>) -> Handle {
        let name = device_name(name);
        call!(self.open_device(pointer(&name))) as Handle
    }
    fn close_device(&self, device: Handle) {
        call!(self.close_device(device as Device));
    }
    fn create_context(&self, device: Handle) -> Handle {
        call!(self.create_context(device as Device, null())) as Handle
    }
    fn destroy_context(&self, context: Handle) {
        call!(self.destroy_context(context as Context));
    }
    fn make_context_current(&self, context: Handle) -> bool {
        call!(self.make_context_current(context as Context)) == 1
    }
    fn process_context(&self, context: Handle) {
        call!(self.process_context(context as Context));
    }
    fn suspend_context(&self, context: Handle) {
        call!(self.suspend_context(context as Context));
    }
    fn has_efx(&self, device: Handle) -> bool {
        call!(self.is_extension_present(device as Device, c"ALC_EXT_EFX".as_ptr())) == 1
    }

    fn device_name(&self, device: Handle) -> Option<Vec<u8>> {
        let what = poseidon_audio::openal::DEVICE_SPECIFIER;
        let name = call!(self.get_string(device as Device, what));
        // SAFETY: OpenAL returns a string that stays for now, or null.
        (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) }.to_bytes().to_vec())
    }

    fn device_names(&self, what: i32) -> Option<Vec<Vec<u8>>> {
        let mut list = call!(self.get_string(null::<c_void>().cast_mut(), what));
        if list.is_null() {
            return None;
        }
        let mut names = Vec::new();
        loop {
            // SAFETY: OpenAL returns strings one behind the other; the last is empty.
            let name = unsafe { CStr::from_ptr(list) }.to_bytes();
            if name.is_empty() {
                return Some(names);
            }
            names.push(name.to_vec());
            // SAFETY: as above, so there is another string.
            list = unsafe { list.add(name.len() + 1) };
        }
    }

    fn capture_open_device(
        &self,
        name: Option<&[u8]>,
        frequency: u32,
        format: i32,
        samples: i32,
    ) -> Handle {
        let name = device_name(name);
        call!(self.capture_open_device(pointer(&name), frequency, format, samples)) as Handle
    }
    fn capture_close_device(&self, device: Handle) {
        call!(self.capture_close_device(device as Device));
    }
    fn capture_start(&self, device: Handle) {
        call!(self.capture_start(device as Device));
    }
    fn capture_stop(&self, device: Handle) {
        call!(self.capture_stop(device as Device));
    }
    fn captured_samples(&self, device: Handle) -> i32 {
        let mut count = 0;
        let what = poseidon_audio::openal::CAPTURE_SAMPLES;
        call!(self.get_integers(device as Device, what, 1, &mut count));
        count
    }
    fn capture_samples(&self, device: Handle, samples: &mut [i16]) {
        let count = samples.len() as c_int;
        call!(self.capture_samples(device as Device, samples.as_mut_ptr().cast(), count));
    }
}
