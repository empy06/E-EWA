//! C interface of `poseidon_net::channel`; declared in `include/PoseidonRs/NetChannel.h`.
//!
//! [`NetUdp`] is how Rust reaches sockets, clock and threads. The functions for peers are for the
//! comparison with C++; the sessions use [`Peer`] directly.

use std::ffi::c_void;
use std::sync::{Arc, LazyLock};

use poseidon_net::channel::{
    Address, Bandwidth, ChannelId, Clock, Latency, Outgoing, Owner, Params, Peer, Progress, Queue,
    Received, Report, Shared, Statistics, Udp,
};

use crate::bytes;

type Run = unsafe extern "C" fn(peer: *mut c_void);

/// C++ promises that these can be called with `port` from any thread until `finish` is over, and
/// `now` and `sleep` always.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NetUdp {
    port: *mut c_void,
    receive: unsafe extern "C" fn(
        port: *mut c_void,
        buffer: *mut u8,
        capacity: usize,
        size: &mut usize,
        from: &mut Address,
    ) -> bool,
    send: unsafe extern "C" fn(*mut c_void, to: Address, packet: *const u8, size: usize) -> bool,
    start: unsafe extern "C" fn(*mut c_void, listen: Run, send_all: Run, peer: *mut c_void),
    finish: unsafe extern "C" fn(*mut c_void),
    now: unsafe extern "C" fn() -> u64,
    sleep: unsafe extern "C" fn(milliseconds: u32),
}

// SAFETY: see there.
unsafe impl Send for NetUdp {}
// SAFETY: see there.
unsafe impl Sync for NetUdp {}

impl Udp for NetUdp {
    fn receive(&self, buffer: &mut [u8]) -> Option<(usize, Address)> {
        let (mut size, mut from) = (0, Address::default());
        let (start, capacity) = (buffer.as_mut_ptr(), buffer.len());
        // SAFETY: promised by C++. The buffer is that large.
        let any = unsafe { (self.receive)(self.port, start, capacity, &mut size, &mut from) };
        any.then_some((size, from))
    }

    fn send(&self, to: Address, packet: &[u8]) -> bool {
        // SAFETY: promised by C++. The packet is that large.
        unsafe { (self.send)(self.port, to, packet.as_ptr(), packet.len()) }
    }

    fn finish(&self) {
        // SAFETY: promised by C++.
        unsafe { (self.finish)(self.port) };
    }
}

impl Clock for NetUdp {
    fn now(&self) -> u64 {
        // SAFETY: promised by C++.
        unsafe { (self.now)() }
    }

    fn sleep(&self, milliseconds: u32) {
        // SAFETY: promised by C++.
        unsafe { (self.sleep)(milliseconds) };
    }
}

/// For all peers in the process.
static SHARED: LazyLock<Arc<Shared>> = LazyLock::new(Arc::default);

const _: () = assert!(size_of::<Params>() == 49 * 4);

#[no_mangle]
pub extern "C" fn prs_net_params(params: &mut Params) {
    *params = SHARED.params();
}

#[no_mangle]
pub extern "C" fn prs_net_set_params(params: &Params) {
    SHARED.set_params(*params);
}

#[repr(C)]
pub struct NetMessage {
    from: Address,
    serial: u32,
    flags: u16,
    time: u64,
    data: *const u8,
    size: usize,
}

/// C++ promises that these can be called with `context` from any thread while the peer exists.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NetOwner {
    context: *mut c_void,
    received: unsafe extern "C" fn(*mut c_void, channel: ChannelId, message: &NetMessage),
    sent: unsafe extern "C" fn(
        *mut c_void,
        channel: ChannelId,
        tag: u64,
        status: i32,
        progress: Box<Arc<Progress>>,
    ),
}

// SAFETY: see there.
unsafe impl Send for NetOwner {}
// SAFETY: see there.
unsafe impl Sync for NetOwner {}

impl Owner for NetOwner {
    fn received(&self, channel: ChannelId, message: Received) {
        let message = NetMessage {
            from: message.from,
            serial: message.serial,
            flags: message.flags,
            time: message.time,
            data: message.data.as_ptr(),
            size: message.data.len(),
        };
        // SAFETY: promised by C++. The data live until the end of the call.
        unsafe { (self.received)(self.context, channel, &message) };
    }

    fn sent(&self, channel: ChannelId, report: Report) {
        let (status, progress) = (report.status as i32, Box::new(report.progress));
        // SAFETY: promised by C++.
        unsafe { (self.sent)(self.context, channel, report.tag, status, progress) };
    }
}

#[no_mangle]
pub extern "C" fn prs_net_progress_status(progress: &Arc<Progress>) -> i32 {
    progress.status() as i32
}

#[no_mangle]
pub extern "C" fn prs_net_progress_was_sent(progress: &Arc<Progress>) -> bool {
    progress.was_sent()
}

#[no_mangle]
pub extern "C" fn prs_net_progress_serial(progress: &Arc<Progress>) -> u32 {
    progress.serial()
}

#[no_mangle]
pub extern "C" fn prs_net_progress_free(progress: Box<Arc<Progress>>) {
    drop(progress);
}

pub struct NetPeer {
    peer: Peer,
    udp: NetUdp,
    owner: NetOwner,
}

/// # Safety
/// `peer` must be a [`NetPeer`] that exists until this returns.
unsafe extern "C" fn listen(peer: *mut c_void) {
    // SAFETY: promised by the caller.
    let peer = unsafe { &*peer.cast::<NetPeer>() };
    peer.peer.listen(&peer.owner);
}

/// # Safety
/// As for [`listen`].
unsafe extern "C" fn send_all(peer: *mut c_void) {
    // SAFETY: promised by the caller.
    let peer = unsafe { &*peer.cast::<NetPeer>() };
    peer.peer.send_all(&peer.owner);
}

/// # Safety
/// The functions of `udp` and `owner` must do as said there.
#[no_mangle]
pub unsafe extern "C" fn prs_net_peer_open(udp: &NetUdp, owner: &NetOwner) -> *mut NetPeer {
    let peer = Peer::new(SHARED.clone(), Box::new(*udp), Box::new(*udp));
    Box::into_raw(Box::new(NetPeer { peer, udp: *udp, owner: *owner }))
}

/// # Safety
/// `peer` must come from `prs_net_peer_open`. Only once.
#[no_mangle]
pub unsafe extern "C" fn prs_net_peer_start(peer: *mut NetPeer) {
    // SAFETY: promised by the caller.
    let udp = unsafe { (*peer).udp };
    // SAFETY: promised by the caller. Whoever frees the peer closes it, which ends the threads.
    unsafe { (udp.start)(udp.port, listen, send_all, peer.cast()) };
}

#[no_mangle]
pub extern "C" fn prs_net_peer_close(peer: &NetPeer) {
    peer.peer.close(&peer.owner);
}

/// # Safety
/// `peer` must come from `prs_net_peer_open`, and not be used any more.
#[no_mangle]
pub unsafe extern "C" fn prs_net_peer_free(peer: *mut NetPeer) {
    // SAFETY: promised by the caller.
    let open = unsafe { &*peer };
    open.peer.close(&open.owner);
    open.peer.close_rest(&open.owner);
    // SAFETY: promised by the caller. The threads that also had it are over.
    drop(unsafe { Box::from_raw(peer) });
}

#[no_mangle]
pub extern "C" fn prs_net_peer_cancel_all(peer: &NetPeer) {
    peer.peer.cancel_all(&peer.owner);
}

#[no_mangle]
pub extern "C" fn prs_net_max_message_data(peer: &NetPeer) -> u32 {
    peer.peer.max_message_data()
}

#[no_mangle]
pub extern "C" fn prs_net_create_channel(peer: &NetPeer, address: Address) -> ChannelId {
    peer.peer.create_channel(address).unwrap_or(ChannelId::BROADCAST)
}

#[no_mangle]
pub extern "C" fn prs_net_find_channel(peer: &NetPeer, address: Address) -> ChannelId {
    peer.peer.find_channel(address).unwrap_or(ChannelId::BROADCAST)
}

#[no_mangle]
pub extern "C" fn prs_net_reconnect(peer: &NetPeer, channel: ChannelId, address: Address) -> bool {
    peer.peer.reconnect(channel, address)
}

#[no_mangle]
pub extern "C" fn prs_net_close_channel(peer: &NetPeer, channel: ChannelId) {
    peer.peer.close_channel(channel, &peer.owner);
}

#[no_mangle]
pub extern "C" fn prs_net_check_channel(peer: &NetPeer, channel: ChannelId) {
    peer.peer.check_channel(channel);
}

#[repr(C)]
pub struct NetOutgoing {
    data: *const u8,
    size: usize,
    timeout: u64,
    tag: u64,
    to: Address,
    flags: u16,
    in_order: bool,
    urgent: bool,
    has_tag: bool,
}

/// # Safety
/// The data of `message` must be readable.
#[no_mangle]
pub unsafe extern "C" fn prs_net_send(peer: &NetPeer, channel: ChannelId, message: &NetOutgoing) {
    let message = Outgoing {
        flags: message.flags,
        // SAFETY: promised by the caller.
        data: unsafe { bytes(message.data, message.size) },
        to: message.to,
        in_order: message.in_order,
        urgent: message.urgent,
        timeout: message.timeout,
        tag: message.has_tag.then_some(message.tag),
    };
    peer.peer.send(channel, &message);
}

#[repr(C)]
pub struct NetState {
    address: Address,
    latency: Latency,
    bandwidth: Bandwidth,
    queue: Queue,
    statistics: Statistics,
    last_arrival: u64,
    dropped: bool,
}

#[no_mangle]
pub extern "C" fn prs_net_channel_state(
    peer: &NetPeer,
    channel: ChannelId,
    state: &mut NetState,
) -> bool {
    let peer = &peer.peer;
    let get = || {
        Some(NetState {
            address: peer.address(channel)?,
            latency: peer.latency(channel)?,
            bandwidth: peer.bandwidth(channel)?,
            queue: peer.queue(channel)?,
            statistics: peer.statistics(channel)?,
            last_arrival: peer.last_arrival(channel)?,
            dropped: peer.is_dropped(channel)?,
        })
    };
    get().map(|found| *state = found).is_some()
}

#[no_mangle]
pub extern "C" fn prs_net_time_of(peer: &NetPeer, channel: ChannelId, serial: u32) -> u64 {
    peer.peer.time_of(channel, serial).unwrap_or(0)
}
