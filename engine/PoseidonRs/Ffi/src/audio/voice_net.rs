//! Voice on the network (`VonApp`): sender, receiver and the distribution by the server.
//! C interface of `poseidon_audio::voice::net`; declared in `include/PoseidonRs/VoiceNet.h`.
//!
//! The codec and the microphone stay C++ objects, which Rust calls through the functions that
//! C++ passes. Nothing here calls C++ for anything else: packets to send or forward, and the
//! lines for the log, wait here until C++ takes them.

use std::ffi::{c_char, c_void, CString};
use std::ptr::null;
use std::slice::{from_raw_parts, from_raw_parts_mut};

use poseidon_audio::voice::net::{
    self, Client, Codec, DataHeader, Factory, Microphone, Notes, Recorder, Replayer, Server,
    HEADER_SIZE,
};

/// What C++ passed, as a slice; empty for null or no size.
///
/// # Safety
/// Unless null, `data` must point to `size` bytes that live as long as the slice.
unsafe fn input<'a, T>(data: *const T, size: i32) -> &'a [T] {
    if data.is_null() || size <= 0 {
        return &[];
    }
    // SAFETY: promised by the caller.
    unsafe { from_raw_parts(data, size as usize) }
}

/// The functions of a `VoNCodec`, a static table in `VonApp.cpp`. They may be called with every
/// codec that C++ hands over with it, and do what `VoNCodec` says.
#[repr(C)]
pub struct CodecFns {
    encode: unsafe extern "C" fn(*mut c_void, *const i16, i32, *mut u8, i32) -> i32,
    decode: unsafe extern "C" fn(*mut c_void, *const u8, i32, *mut i16, i32) -> i32,
    frame_size: unsafe extern "C" fn(*mut c_void) -> i32,
    sample_rate: unsafe extern "C" fn(*mut c_void) -> i32,
    max_encoded_size: unsafe extern "C" fn(*mut c_void) -> i32,
    free: unsafe extern "C" fn(*mut c_void),
}

/// A C++ codec, deleted at the end if it is `owned`.
struct CppCodec {
    codec: *mut c_void,
    fns: &'static CodecFns,
    owned: bool,
}

impl Codec for CppCodec {
    fn encode(&mut self, pcm: &[i16], out: &mut [u8]) -> i32 {
        let (samples, room) = (pcm.len() as i32, out.len() as i32);
        // SAFETY: promised for `fns` by those who made this; the sizes are those of the slices.
        unsafe { (self.fns.encode)(self.codec, pcm.as_ptr(), samples, out.as_mut_ptr(), room) }
    }
    fn decode(&mut self, data: &[u8], pcm: &mut [i16]) -> i32 {
        let (bytes, room) = (data.len() as i32, pcm.len() as i32);
        // SAFETY: as in `encode`.
        unsafe { (self.fns.decode)(self.codec, data.as_ptr(), bytes, pcm.as_mut_ptr(), room) }
    }
    fn frame_size(&self) -> i32 {
        // SAFETY: as in `encode`.
        unsafe { (self.fns.frame_size)(self.codec) }
    }
    fn sample_rate(&self) -> i32 {
        // SAFETY: as in `encode`.
        unsafe { (self.fns.sample_rate)(self.codec) }
    }
    fn max_encoded_size(&self) -> i32 {
        // SAFETY: as in `encode`.
        unsafe { (self.fns.max_encoded_size)(self.codec) }
    }
}

impl Drop for CppCodec {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: as in `encode`; it is not used after this.
            unsafe { (self.fns.free)(self.codec) };
        }
    }
}

/// A `VoNCapture` and functions for it, which do what `VoNCapture` says.
#[repr(C)]
pub struct Mic {
    mic: *mut c_void,
    open: unsafe extern "C" fn(*mut c_void, *const c_char, i32, i32) -> bool,
    close: unsafe extern "C" fn(*mut c_void),
    start: unsafe extern "C" fn(*mut c_void),
    is_open: unsafe extern "C" fn(*mut c_void) -> bool,
    is_capturing: unsafe extern "C" fn(*mut c_void) -> bool,
    available: unsafe extern "C" fn(*mut c_void) -> i32,
    read: unsafe extern "C" fn(*mut c_void, *mut i16, i32) -> i32,
}

/// A [`Mic`] that the caller of a function here promised to be one.
struct CppMic<'a>(&'a Mic);

impl Microphone for CppMic<'_> {
    fn open(&mut self, device: Option<&[u8]>, sample_rate: i32, buffer_samples: i32) -> bool {
        // It came as a C string.
        let device = device.and_then(|name| CString::new(name).ok());
        let name = device.as_ref().map_or(null(), |name| name.as_ptr());
        // SAFETY: promised by those who made this.
        unsafe { (self.0.open)(self.0.mic, name, sample_rate, buffer_samples) }
    }
    fn close(&mut self) {
        // SAFETY: as in `open`.
        unsafe { (self.0.close)(self.0.mic) }
    }
    fn start(&mut self) {
        // SAFETY: as in `open`.
        unsafe { (self.0.start)(self.0.mic) }
    }
    fn is_open(&self) -> bool {
        // SAFETY: as in `open`.
        unsafe { (self.0.is_open)(self.0.mic) }
    }
    fn is_capturing(&self) -> bool {
        // SAFETY: as in `open`.
        unsafe { (self.0.is_capturing)(self.0.mic) }
    }
    fn available(&self) -> i32 {
        // SAFETY: as in `open`.
        unsafe { (self.0.available)(self.0.mic) }
    }
    fn read(&mut self, out: &mut [i16]) -> i32 {
        // SAFETY: as in `open`, with room for so many.
        unsafe { (self.0.read)(self.0.mic, out.as_mut_ptr(), out.len() as i32) }
    }
}

/// Returns the next line of the log, which stays valid until the next call; null if there is none.
#[no_mangle]
pub extern "C" fn prs_von_notes_next(
    notes: &mut Notes,
    level: &mut u8,
    size: &mut usize,
) -> *const u8 {
    match notes.next_kept() {
        Some((line_level, line)) => {
            (*level, *size) = (line_level as u8, line.len());
            line.as_ptr()
        }
        None => null(),
    }
}

/// The lowest level of spdlog that is still written: lines below it are not even made.
#[no_mangle]
pub extern "C" fn prs_von_notes_set_level(notes: &mut Notes, lowest: u8) {
    notes.set_lowest(lowest);
}

/// Copies the header of a data packet to `header` if there are bytes enough, and returns whether
/// it is one with all its data, as `vonReadDataPacket`.
///
/// # Safety
/// `packet` must have `size` bytes, `header` room for 21.
#[no_mangle]
pub unsafe extern "C" fn prs_von_read_data(packet: *const u8, size: i32, header: *mut u8) -> bool {
    // SAFETY: promised by the caller.
    let packet = unsafe { input(packet, size) };
    if packet.len() >= HEADER_SIZE {
        // SAFETY: promised by the caller.
        unsafe { from_raw_parts_mut(header, HEADER_SIZE) }.copy_from_slice(&packet[..HEADER_SIZE]);
    }
    net::read_data_packet(packet).is_some()
}

/// `vonIsDataPacket`
///
/// # Safety
/// `packet` must have `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_von_is_data(packet: *const u8, size: i32) -> bool {
    // SAFETY: promised by the caller.
    net::is_data_packet(unsafe { input(packet, size) })
}

/// `vonIsControlPacket`
///
/// # Safety
/// `packet` must have `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_von_is_control(packet: *const u8, size: i32) -> bool {
    // SAFETY: promised by the caller.
    net::is_control_packet(unsafe { input(packet, size) })
}

/// # Safety
/// `header` must have 21 bytes, and `data` as many as it says.
unsafe fn header_and_data<'a>(header: *const u8, data: *const u8) -> (DataHeader, &'a [u8]) {
    // SAFETY: promised by the caller.
    let header = DataHeader::parse(unsafe { from_raw_parts(header, HEADER_SIZE) });
    let header = header.expect("21 bytes");
    // SAFETY: promised by the caller.
    (header, unsafe { input(data, header.size.into()) })
}

pub struct VoiceRecorder {
    recorder: Recorder,
    codec: CppCodec,
    packet: Vec<u8>,
    notes: Notes,
}

/// # Safety
/// `codec` must be one for `fns`, and live as long as the recorder.
#[no_mangle]
pub unsafe extern "C" fn prs_von_recorder_new(
    codec: *mut c_void,
    fns: &'static CodecFns,
) -> Box<VoiceRecorder> {
    let codec = CppCodec { codec, fns, owned: false };
    let recorder = Recorder::new(&codec);
    Box::new(VoiceRecorder { recorder, codec, packet: Vec::new(), notes: Notes::default() })
}

#[no_mangle]
pub extern "C" fn prs_von_recorder_free(recorder: Box<VoiceRecorder>) {
    drop(recorder);
}

/// Makes a packet of the next frame, which stays valid until the next call.
///
/// # Safety
/// `mic` must be one, as [`Mic`] says.
#[no_mangle]
pub unsafe extern "C" fn prs_von_recorder_update(
    recorder: &mut VoiceRecorder,
    mic: &Mic,
    sender: u32,
    chat: u8,
    packet: &mut *const u8,
    size: &mut usize,
) -> bool {
    let VoiceRecorder { recorder, codec, packet: made, notes } = recorder;
    if !recorder.update(codec, &mut CppMic(mic), sender, chat, made, notes) {
        return false;
    }
    (*packet, *size) = (made.as_ptr(), made.len());
    true
}

#[no_mangle]
pub extern "C" fn prs_von_recorder_set_recording(recorder: &mut VoiceRecorder, on: bool) {
    recorder.recorder.set_recording(on);
}

#[no_mangle]
pub extern "C" fn prs_von_recorder_is_recording(recorder: &VoiceRecorder) -> bool {
    recorder.recorder.is_recording()
}

#[no_mangle]
pub extern "C" fn prs_von_recorder_total(recorder: &VoiceRecorder) -> u64 {
    recorder.recorder.total_samples()
}

#[no_mangle]
pub extern "C" fn prs_von_recorder_notes(recorder: &mut VoiceRecorder) -> &mut Notes {
    &mut recorder.notes
}

pub struct VoiceReplayer {
    replayer: Replayer,
    notes: Notes,
}

/// Takes `codec`, which it deletes with `fns.free`.
///
/// # Safety
/// `codec` must be one for `fns`.
#[no_mangle]
pub unsafe extern "C" fn prs_von_replayer_new(
    codec: *mut c_void,
    fns: &'static CodecFns,
    capacity: i32,
) -> Box<VoiceReplayer> {
    let codec = Box::new(CppCodec { codec, fns, owned: true });
    Box::new(VoiceReplayer { replayer: Replayer::new(codec, capacity), notes: Notes::default() })
}

#[no_mangle]
pub extern "C" fn prs_von_replayer_free(replayer: Box<VoiceReplayer>) {
    drop(replayer);
}

/// # Safety
/// `header` must have 21 bytes, and `data` as many as it says.
#[no_mangle]
pub unsafe extern "C" fn prs_von_replayer_push(
    replayer: &mut VoiceReplayer,
    header: *const u8,
    data: *const u8,
) -> bool {
    // SAFETY: promised by the caller.
    let (header, data) = unsafe { header_and_data(header, data) };
    replayer.replayer.push_packet(&header, data, &mut replayer.notes)
}

/// # Safety
/// `out` must have room for `max_samples`.
#[no_mangle]
pub unsafe extern "C" fn prs_von_replayer_pull(
    replayer: &mut VoiceReplayer,
    out: *mut i16,
    max_samples: i32,
) -> i32 {
    // SAFETY: promised by the caller; they are only written to.
    let out = unsafe { output(out, max_samples) };
    replayer.replayer.pull(out, &mut replayer.notes)
}

/// # Safety
/// `out` must have room for `max_samples`, unless that is not positive.
unsafe fn output<'a>(out: *mut i16, max_samples: i32) -> &'a mut [i16] {
    if out.is_null() || max_samples <= 0 {
        return &mut [];
    }
    // SAFETY: promised by the caller.
    unsafe { from_raw_parts_mut(out, max_samples as usize) }
}

#[no_mangle]
pub extern "C" fn prs_von_replayer_is_playing(replayer: &VoiceReplayer) -> bool {
    replayer.replayer.is_playing()
}

#[no_mangle]
pub extern "C" fn prs_von_replayer_buffered(replayer: &VoiceReplayer) -> i32 {
    replayer.replayer.buffered() as i32
}

#[no_mangle]
pub extern "C" fn prs_von_replayer_reset(replayer: &mut VoiceReplayer) {
    replayer.replayer.reset();
}

#[no_mangle]
pub extern "C" fn prs_von_replayer_notes(replayer: &mut VoiceReplayer) -> &mut Notes {
    &mut replayer.notes
}

#[derive(Default)]
pub struct VoiceClient {
    client: Client,
    /// Packets of the last call, for the sink.
    sent: Vec<Vec<u8>>,
}

#[no_mangle]
pub extern "C" fn prs_von_client_new() -> Box<VoiceClient> {
    Box::default()
}

#[no_mangle]
pub extern "C" fn prs_von_client_free(client: Box<VoiceClient>) {
    drop(client);
}

/// `make` returns a new codec for `fns`, or null; a null `make` takes the factory away.
///
/// # Safety
/// `make` must be callable with `context` as long as the client lives or until the next call.
#[no_mangle]
pub unsafe extern "C" fn prs_von_client_set_factory(
    client: &mut VoiceClient,
    make: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    context: *mut c_void,
    fns: &'static CodecFns,
) {
    let factory = make.map(|make| -> Factory {
        Box::new(move || {
            // SAFETY: promised by the caller of `prs_von_client_set_factory`.
            let codec = unsafe { make(context) };
            let codec = CppCodec { codec, fns, owned: true };
            (!codec.codec.is_null()).then(|| Box::new(codec) as Box<dyn Codec>)
        })
    });
    client.client.set_factory(factory);
}

#[no_mangle]
pub extern "C" fn prs_von_client_set_sender(client: &mut VoiceClient, sender: u32) {
    client.client.set_sender(sender);
}

#[no_mangle]
pub extern "C" fn prs_von_client_set_chat(client: &mut VoiceClient, chat: u8) {
    client.client.set_chat(chat);
}

#[no_mangle]
pub extern "C" fn prs_von_client_set_sink(client: &mut VoiceClient, has_sink: bool) {
    client.client.set_sink(has_sink);
}

/// # Safety
/// `mic` must be one, as [`Mic`] says; `device` null or a C string.
#[no_mangle]
pub unsafe extern "C" fn prs_von_client_open_capture(
    client: &mut VoiceClient,
    mic: &Mic,
    device: *const c_char,
    sample_rate: i32,
    buffer_samples: i32,
) -> bool {
    // SAFETY: promised by the caller.
    let device =
        (!device.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(device) }.to_bytes());
    client.client.open_capture(&mut CppMic(mic), device, sample_rate, buffer_samples)
}

/// # Safety
/// `mic` must be one, as [`Mic`] says.
#[no_mangle]
pub unsafe extern "C" fn prs_von_client_close_capture(client: &mut VoiceClient, mic: &Mic) {
    client.client.close_capture(&mut CppMic(mic));
}

/// `now`: of the steady clock, in nanoseconds.
///
/// # Safety
/// `mic` must be one, as [`Mic`] says.
#[no_mangle]
pub unsafe extern "C" fn prs_von_client_set_transmit(
    client: &mut VoiceClient,
    mic: &Mic,
    on: bool,
    now: i64,
) {
    client.client.set_transmit(&mut CppMic(mic), on, now);
}

#[no_mangle]
pub extern "C" fn prs_von_client_is_transmitting(client: &VoiceClient) -> bool {
    client.client.is_transmitting()
}

/// A `VoNTransmitHealth`.
///
/// # Safety
/// `mic` must be one, as [`Mic`] says.
#[no_mangle]
pub unsafe extern "C" fn prs_von_client_health(client: &VoiceClient, mic: &Mic, now: i64) -> u8 {
    client.client.transmit_health(&CppMic(mic), now) as u8
}

/// True if the packet was taken.
///
/// # Safety
/// `header` must have 21 bytes, and `data` as many as it says.
#[no_mangle]
pub unsafe extern "C" fn prs_von_client_data(
    client: &mut VoiceClient,
    header: *const u8,
    data: *const u8,
    muted: bool,
) -> bool {
    // SAFETY: promised by the caller.
    let (header, data) = unsafe { header_and_data(header, data) };
    client.client.data_packet(&header, data, muted)
}

/// Returns how many packets there are to send; see [`prs_von_client_sent`].
///
/// # Safety
/// `mic` must be one, as [`Mic`] says.
#[no_mangle]
pub unsafe extern "C" fn prs_von_client_update(
    client: &mut VoiceClient,
    mic: &Mic,
    now: i64,
) -> usize {
    client.sent = client.client.update(&mut CppMic(mic), now);
    client.sent.len()
}

/// Returns how many packets there are to send.
#[no_mangle]
pub extern "C" fn prs_von_client_test_tone(
    client: &mut VoiceClient,
    frames: i32,
    amplitude: i32,
) -> usize {
    client.sent = client.client.send_test_tone(frames, amplitude);
    client.sent.len()
}

/// A packet of the last call that made some; valid until the next such call.
/// Returns null with `*size = 0` if `index` is out of range.
#[no_mangle]
pub extern "C" fn prs_von_client_sent(
    client: &VoiceClient,
    index: usize,
    size: &mut usize,
) -> *const u8 {
    let Some(packet) = client.sent.get(index) else {
        *size = 0;
        return null();
    };
    *size = packet.len();
    packet.as_ptr()
}

/// # Safety
/// `out` must have room for `max_samples`.
#[no_mangle]
pub unsafe extern "C" fn prs_von_client_pull(
    client: &mut VoiceClient,
    channel: u32,
    out: *mut i16,
    max_samples: i32,
) -> i32 {
    // SAFETY: promised by the caller; they are only written to.
    let out = unsafe { output(out, max_samples) };
    client.client.pull(channel, out)
}

#[no_mangle]
pub extern "C" fn prs_von_client_create_channel(client: &mut VoiceClient, channel: u32) {
    client.client.create_channel(channel);
}

#[no_mangle]
pub extern "C" fn prs_von_client_remove_channel(client: &mut VoiceClient, channel: u32) {
    client.client.remove_channel(channel);
}

#[no_mangle]
pub extern "C" fn prs_von_client_has_channel(client: &VoiceClient, channel: u32) -> bool {
    client.client.has_channel(channel)
}

/// Writes up to `room` channels to `out`, and returns how many there are.
///
/// # Safety
/// `out` must have room for `room`.
#[no_mangle]
pub unsafe extern "C" fn prs_von_client_channels(
    client: &VoiceClient,
    out: *mut u32,
    room: usize,
) -> usize {
    if room > 0 {
        // SAFETY: promised by the caller.
        let out = unsafe { from_raw_parts_mut(out, room) };
        out.iter_mut().zip(client.client.channels()).for_each(|(to, channel)| *to = channel);
    }
    client.client.channels().count()
}

#[no_mangle]
pub extern "C" fn prs_von_client_notes(client: &mut VoiceClient) -> &mut Notes {
    client.client.notes()
}

#[derive(Default)]
pub struct VoiceServer {
    server: Server,
    /// Of the last call: to whom, and for a new route the packets that were kept.
    targets: Vec<u32>,
    packets: Vec<Vec<u8>>,
}

#[no_mangle]
pub extern "C" fn prs_von_server_new() -> Box<VoiceServer> {
    Box::default()
}

#[no_mangle]
pub extern "C" fn prs_von_server_free(server: Box<VoiceServer>) {
    drop(server);
}

#[no_mangle]
pub extern "C" fn prs_von_server_set_forwarder(server: &mut VoiceServer, has_forwarder: bool) {
    server.server.set_forwarder(has_forwarder);
}

/// Returns how many kept packets go to each of [`prs_von_server_targets`]; see
/// [`prs_von_server_packet`].
///
/// # Safety
/// `targets` must have `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn prs_von_server_set_routing(
    server: &mut VoiceServer,
    sender: u32,
    chat: u8,
    targets: *const u32,
    count: usize,
) -> usize {
    let targets = if count == 0 {
        &[][..]
    } else {
        // SAFETY: promised by the caller.
        unsafe { from_raw_parts(targets, count) }
    };
    let flush = server.server.set_routing(sender, chat, targets);
    (server.targets, server.packets) = (flush.targets, flush.packets);
    server.packets.len()
}

/// Returns to how many players of [`prs_von_server_targets`] the packet goes.
///
/// # Safety
/// `packet` must have `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_von_server_data(
    server: &mut VoiceServer,
    packet: *const u8,
    size: i32,
) -> usize {
    // A negative size, which C++ wrote to the log as it is, is 0 here.
    // SAFETY: promised by the caller.
    server.targets = server.server.data_packet(unsafe { input(packet, size) });
    server.packets.clear();
    server.targets.len()
}

/// The players of the last call; valid until the next.
#[no_mangle]
pub extern "C" fn prs_von_server_targets(server: &VoiceServer) -> *const u32 {
    server.targets.as_ptr()
}

/// A kept packet of the last call; valid until the next.
/// Returns null with `*size = 0` if `index` is out of range.
#[no_mangle]
pub extern "C" fn prs_von_server_packet(
    server: &VoiceServer,
    index: usize,
    size: &mut usize,
) -> *const u8 {
    let Some(packet) = server.packets.get(index) else {
        *size = 0;
        return null();
    };
    *size = packet.len();
    packet.as_ptr()
}

#[no_mangle]
pub extern "C" fn prs_von_server_remove_player(server: &mut VoiceServer, channel: u32) {
    server.server.remove_player(channel);
}

#[no_mangle]
pub extern "C" fn prs_von_server_notes(server: &mut VoiceServer) -> &mut Notes {
    server.server.notes()
}
