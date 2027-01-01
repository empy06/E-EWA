//! C interface of `poseidon_net::session`; declared in `include/PoseidonRs/NetSession.h`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

use poseidon_net::channel::{Address, Clock, Owner, Params, Peer, Shared, Udp};
use poseidon_net::session::{
    Browser, Client, Host, OpenedUdp, Pool, RemoteHost, Server, VersionInfo, DESTRUCT_WAIT,
};

use crate::bytes;

type Run = unsafe extern "C" fn(peer: *mut c_void);

/// Mirrors `prs_net_udp` from `NetChannel.h` so `session.rs` stays independent of `channel.rs`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SessionUdp {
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

// SAFETY: guaranteed by C++ `prs_net_udp` contract.
unsafe impl Send for SessionUdp {}
// SAFETY: same.
unsafe impl Sync for SessionUdp {}

impl Udp for SessionUdp {
    fn receive(&self, buffer: &mut [u8]) -> Option<(usize, Address)> {
        let (mut size, mut from) = (0, Address::default());
        // SAFETY: promised by C++.
        let any = unsafe {
            (self.receive)(self.port, buffer.as_mut_ptr(), buffer.len(), &mut size, &mut from)
        };
        any.then_some((size, from))
    }

    fn send(&self, to: Address, packet: &[u8]) -> bool {
        // SAFETY: promised by C++.
        unsafe { (self.send)(self.port, to, packet.as_ptr(), packet.len()) }
    }

    fn finish(&self) {
        // SAFETY: promised by C++.
        unsafe { (self.finish)(self.port) };
    }
}

impl Clock for SessionUdp {
    fn now(&self) -> u64 {
        // SAFETY: promised by C++.
        unsafe { (self.now)() }
    }

    fn sleep(&self, milliseconds: u32) {
        // SAFETY: promised by C++.
        unsafe { (self.sleep)(milliseconds) };
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NetHost {
    now_us: unsafe extern "C" fn() -> u64,
    tick_ms: unsafe extern "C" fn() -> u32,
    sleep_ms: unsafe extern "C" fn(ms: u32),
    local_address: unsafe extern "C" fn(port: u16, out: &mut Address) -> bool,
    local_name: unsafe extern "C" fn(buf: *mut u8, cap: usize, out_len: &mut usize) -> bool,
    host_address:
        unsafe extern "C" fn(ip: *const u8, ip_len: usize, port: u16, out: &mut Address) -> bool,
    open_udp: unsafe extern "C" fn(
        ports: *const u16,
        count: usize,
        out_udp: &mut SessionUdp,
        out_port: &mut u16,
    ) -> bool,
}

// SAFETY: C++ guarantees these function pointers are thread-safe.
unsafe impl Send for NetHost {}
// SAFETY: C++ guarantees these function pointers are thread-safe.
unsafe impl Sync for NetHost {}

struct PeerRun {
    peer: Arc<Peer>,
    owner: Arc<dyn Owner>,
}

// SAFETY: `Peer` and `Owner` are Send+Sync.
unsafe impl Send for PeerRun {}
// SAFETY: same.
unsafe impl Sync for PeerRun {}

unsafe extern "C" fn run_listen(ctx: *mut c_void) {
    // SAFETY: `ctx` points to a `PeerRun` kept alive in `CxxHost::runs` until `peer_closed`.
    let run = unsafe { &*ctx.cast::<PeerRun>() };
    run.peer.listen(run.owner.as_ref());
}

unsafe extern "C" fn run_send_all(ctx: *mut c_void) {
    // SAFETY: same.
    let run = unsafe { &*ctx.cast::<PeerRun>() };
    run.peer.send_all(run.owner.as_ref());
}

thread_local! {
    static PENDING_UDP: RefCell<Option<SessionUdp>> = const { RefCell::new(None) };
}

struct CxxHost {
    v: NetHost,
    runs: Mutex<HashMap<usize, Box<PeerRun>>>,
}

impl Host for CxxHost {
    fn now_us(&self) -> u64 {
        // SAFETY: promised by C++.
        unsafe { (self.v.now_us)() }
    }

    fn tick_ms(&self) -> u32 {
        // SAFETY: promised by C++.
        unsafe { (self.v.tick_ms)() }
    }

    fn sleep_ms(&self, ms: u32) {
        // SAFETY: promised by C++.
        unsafe { (self.v.sleep_ms)(ms) }
    }

    fn local_address(&self, port: u16) -> Option<Address> {
        let mut out = Address::default();
        // SAFETY: promised by C++.
        unsafe { (self.v.local_address)(port, &mut out) }.then_some(out)
    }

    fn local_name(&self) -> Option<Vec<u8>> {
        let mut buf = [0u8; 128];
        let mut len = 0usize;
        // SAFETY: promised by C++.
        unsafe { (self.v.local_name)(buf.as_mut_ptr(), buf.len(), &mut len) }
            .then(|| buf[..len.min(buf.len())].to_vec())
    }

    fn host_address(&self, ip: Option<&[u8]>, port: u16) -> Option<Address> {
        let mut out = Address::default();
        let (ptr, len) = match ip {
            Some(s) => (s.as_ptr(), s.len()),
            None => (std::ptr::null(), 0),
        };
        // SAFETY: promised by C++.
        unsafe { (self.v.host_address)(ptr, len, port, &mut out) }.then_some(out)
    }

    fn open_udp(&self, _server: bool, ports: &[u16]) -> Option<OpenedUdp> {
        let mut udp = std::mem::MaybeUninit::<SessionUdp>::zeroed();
        let mut port = 0u16;
        // SAFETY: promised by C++.
        let ok = unsafe {
            (self.v.open_udp)(ports.as_ptr(), ports.len(), udp.assume_init_mut(), &mut port)
        };
        if !ok {
            return None;
        }
        // SAFETY: initialized by `open_udp`.
        let udp = unsafe { udp.assume_init() };
        PENDING_UDP.with(|cell| *cell.borrow_mut() = Some(udp));
        Some((port, Box::new(udp), Box::new(udp)))
    }

    fn start_peer(&self, peer: Arc<Peer>, owner: Arc<dyn Owner>) {
        let Some(udp) = PENDING_UDP.with(|cell| cell.borrow_mut().take()) else {
            return;
        };
        let key = Arc::as_ptr(&peer) as usize;
        let run = Box::new(PeerRun { peer, owner });
        let run_ptr = (&*run as *const PeerRun).cast_mut().cast::<c_void>();
        self.runs.lock().unwrap_or_else(|e| e.into_inner()).insert(key, run);
        // SAFETY: `udp` was just opened by `open_udp` and `run` stays pinned in `self.runs` until
        // `peer_closed` is called after `udp.finish()` joins both threads.
        unsafe { (udp.start)(udp.port, run_listen, run_send_all, run_ptr) };
    }

    fn peer_closed(&self, peer: &Peer) {
        let key = (peer as *const Peer) as usize;
        self.runs.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
    }

    fn discard_pending_udp(&self) {
        PENDING_UDP.with(|cell| {
            let _ = cell.borrow_mut().take();
        });
    }
}

struct SessionGlobal {
    pool: Arc<Pool>,
    host: Arc<dyn Host>,
}

static SESSION: OnceLock<SessionGlobal> = OnceLock::new();

fn session() -> &'static SessionGlobal {
    SESSION.get().expect("prs_net_session_set_host must be called first")
}

#[no_mangle]
pub extern "C" fn prs_net_session_set_host(host: &NetHost) {
    let _ = SESSION.get_or_init(|| {
        let shared = Arc::new(Shared::default());
        let pool = Pool::new(shared);
        let h: Arc<dyn Host> = Arc::new(CxxHost { v: *host, runs: Mutex::new(HashMap::new()) });
        SessionGlobal { pool, host: h }
    });
}

#[no_mangle]
pub extern "C" fn prs_net_session_set_params(params: &Params) {
    session().pool.shared().set_params(*params);
}

#[repr(C)]
pub struct NetVersionInfo {
    version_actual: i32,
    version_required: i32,
    mod_ptr: *const u8,
    mod_len: usize,
    tag_ptr: *const u8,
    tag_len: usize,
}

impl NetVersionInfo {
    /// # Safety
    /// Pointers must be readable for their lengths.
    unsafe fn to_rust(&self) -> VersionInfo {
        VersionInfo {
            version_actual: self.version_actual,
            version_required: self.version_required,
            // SAFETY: promised by caller.
            mods: unsafe { bytes(self.mod_ptr, self.mod_len) }.to_vec(),
            // SAFETY: promised by caller.
            version_tag: unsafe { bytes(self.tag_ptr, self.tag_len) }.to_vec(),
        }
    }
}

#[repr(C)]
pub struct NetRemoteHost {
    ip_ptr: *const u8,
    ip_len: usize,
    port: i32,
}

#[repr(C)]
pub struct NetSessionInfo {
    guid_ptr: *const u8,
    guid_len: usize,
    name_ptr: *const u8,
    name_len: usize,
    last_time: u32,
    password: bool,
    actual_version: i32,
    required_version: i32,
    game_state: i32,
    mission_ptr: *const u8,
    mission_len: usize,
    num_players: i32,
    max_players: i32,
    ping: u32,
    mod_ptr: *const u8,
    mod_len: usize,
    tag_ptr: *const u8,
    tag_len: usize,
    equal_mod_required: bool,
}

fn copy_out(src: &[u8], out_buf: *mut u8, cap: usize) -> usize {
    if out_buf.is_null() || cap == 0 {
        return 0;
    }
    let n = src.len().min(cap.saturating_sub(1));
    // SAFETY: caller provides writable buffer of `cap` bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(src.as_ptr(), out_buf, n);
        *out_buf.add(n) = 0;
    }
    n
}

fn ports_slice<'a>(ports: *const u16, count: usize) -> &'a [u16] {
    if ports.is_null() || count == 0 {
        &[]
    } else {
        // SAFETY: caller promises `ports` has `count` elements.
        unsafe { std::slice::from_raw_parts(ports, count) }
    }
}

// --- Browser ---

pub struct NetBrowser {
    inner: Arc<Browser>,
}

/// # Safety
/// `ports` must be null or readable for `count` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_net_browser_new(ports: *const u16, count: usize) -> *mut NetBrowser {
    let s = session();
    let browser = Arc::new(Browser::new());
    s.pool.set_browser(&s.host, Some(browser.clone()), ports_slice(ports, count));
    Box::into_raw(Box::new(NetBrowser { inner: browser }))
}

/// # Safety
/// `browser` must come from `prs_net_browser_new` and not be used again.
#[no_mangle]
pub unsafe extern "C" fn prs_net_browser_free(browser: *mut NetBrowser) {
    if browser.is_null() {
        return;
    }
    let s = session();
    // SAFETY: caller transfers ownership.
    let b = unsafe { Box::from_raw(browser) };
    b.inner.done();
    s.pool.set_browser(&s.host, None, &[]);
    s.pool.check_pool(&s.host);
}

/// # Safety
/// `ports` must be null or readable for `count` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_net_browser_init(
    browser: &NetBrowser,
    magic: i32,
    ports: *const u16,
    count: usize,
) {
    let s = session();
    browser.inner.init(magic);
    s.pool.set_browser(&s.host, Some(browser.inner.clone()), ports_slice(ports, count));
}

#[no_mangle]
pub extern "C" fn prs_net_browser_done(browser: &NetBrowser) {
    browser.inner.done();
}

#[no_mangle]
pub extern "C" fn prs_net_browser_is_running(browser: &NetBrowser) -> bool {
    browser.inner.is_running()
}

/// # Safety
/// `ip` and `hosts` (and each host's `ip_ptr`) must be readable for their lengths.
#[no_mangle]
pub unsafe extern "C" fn prs_net_browser_start(
    browser: &NetBrowser,
    ip: *const u8,
    ip_len: usize,
    port: i32,
    hosts: *const NetRemoteHost,
    host_count: usize,
) -> bool {
    let s = session();
    let Some(peer) = s.pool.client_peer() else {
        return false;
    };
    // SAFETY: caller promises readable slice.
    let ip_slice = unsafe { bytes(ip, ip_len) };
    let mut remote_hosts = Vec::with_capacity(host_count);
    if !hosts.is_null() && host_count > 0 {
        // SAFETY: caller promises readable array.
        let slice = unsafe { std::slice::from_raw_parts(hosts, host_count) };
        for h in slice {
            remote_hosts.push(RemoteHost {
                // SAFETY: caller promises readable slice.
                ip: unsafe { bytes(h.ip_ptr, h.ip_len) }.to_vec(),
                port: h.port,
            });
        }
    }
    browser.inner.start_enum_hosts(&peer, s.host.as_ref(), ip_slice, port, &remote_hosts)
}

#[no_mangle]
pub extern "C" fn prs_net_browser_stop(browser: &NetBrowser) {
    browser.inner.stop_enum_hosts();
}

#[no_mangle]
pub extern "C" fn prs_net_browser_count(browser: &NetBrowser) -> i32 {
    browser.inner.n_sessions()
}

/// # Safety
/// `cb` must be valid to call with `ctx` and temporary `NetSessionInfo` pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_net_browser_get_sessions(
    browser: &NetBrowser,
    cb: unsafe extern "C" fn(info: &NetSessionInfo, ctx: *mut c_void),
    ctx: *mut c_void,
) {
    let s = session();
    for item in browser.inner.get_sessions(s.host.as_ref()) {
        let info = NetSessionInfo {
            guid_ptr: item.guid.as_ptr(),
            guid_len: item.guid.len(),
            name_ptr: item.name.as_ptr(),
            name_len: item.name.len(),
            last_time: item.last_time,
            password: item.password,
            actual_version: item.actual_version,
            required_version: item.required_version,
            game_state: item.game_state,
            mission_ptr: item.mission.as_ptr(),
            mission_len: item.mission.len(),
            num_players: item.num_players,
            max_players: item.max_players,
            ping: item.ping,
            mod_ptr: item.mods.as_ptr(),
            mod_len: item.mods.len(),
            tag_ptr: item.version_tag.as_ptr(),
            tag_len: item.version_tag.len(),
            equal_mod_required: item.equal_mod_required,
        };
        // SAFETY: callback contract.
        unsafe { cb(&info, ctx) };
    }
}

// --- Client ---

pub struct NetClient {
    inner: Arc<Client>,
}

/// # Safety
/// `ports` must be null or readable for `count` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_net_client_new(ports: *const u16, count: usize) -> *mut NetClient {
    let s = session();
    let client = Arc::new(Client::new_with_counter(s.host.as_ref(), s.pool.next_msg_id_counter()));
    s.pool.set_client(&s.host, Some(client.clone()), ports_slice(ports, count));
    Box::into_raw(Box::new(NetClient { inner: client }))
}

/// # Safety
/// `client` must come from `prs_net_client_new` and not be used again.
#[no_mangle]
pub unsafe extern "C" fn prs_net_client_free(client: *mut NetClient) {
    if client.is_null() {
        return;
    }
    let s = session();
    // SAFETY: caller transfers ownership.
    let c = unsafe { Box::from_raw(client) };
    c.inner.close(s.host.as_ref());
    s.pool.set_client(&s.host, None, &[]);
    s.pool.check_pool(&s.host);
}

#[no_mangle]
pub extern "C" fn prs_net_client_player_no(client: &NetClient) -> i32 {
    client.inner.player_no()
}

#[no_mangle]
pub extern "C" fn prs_net_client_take_accepted_voice_player(
    client: &NetClient,
    out_player: &mut i32,
) -> bool {
    if let Some(p) = client.inner.take_accepted_voice_player() {
        *out_player = p;
        true
    } else {
        false
    }
}

/// # Safety
/// Pointer arguments must be readable for their lengths.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn prs_net_client_init(
    client: &NetClient,
    addr: *const u8,
    addr_len: usize,
    pwd: *const u8,
    pwd_len: usize,
    bot: bool,
    port: &mut i32,
    player: *const u8,
    player_len: usize,
    version: &NetVersionInfo,
    magic: i32,
) -> i32 {
    let s = session();
    let Some(peer) = s.pool.client_peer() else {
        return poseidon_net::session::CR_ERROR;
    };
    // SAFETY: caller promises readable buffers.
    let ver = unsafe { version.to_rust() };
    // SAFETY: caller promises readable buffers.
    client.inner.init(
        peer,
        s.host.as_ref(),
        unsafe { bytes(addr, addr_len) },
        unsafe { bytes(pwd, pwd_len) },
        bot,
        port,
        unsafe { bytes(player, player_len) },
        &ver,
        magic,
    )
}

#[no_mangle]
pub extern "C" fn prs_net_client_reinit(client: &NetClient) -> i32 {
    client.inner.re_init(session().host.as_ref())
}

/// # Safety
/// `data` must be readable for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_net_client_send_msg(
    client: &NetClient,
    data: *const u8,
    len: usize,
    out_id: &mut u32,
    flags: u32,
) -> bool {
    // SAFETY: caller promises readable buffer.
    let (ok, id) = client.inner.send_msg(unsafe { bytes(data, len) }, flags);
    if ok {
        *out_id = id;
    }
    ok
}

/// # Safety
/// `data` must be readable for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_net_client_send_raw_magic(
    client: &NetClient,
    magic: i32,
    data: *const u8,
    len: usize,
) -> bool {
    // SAFETY: caller promises readable buffer.
    client.inner.send_raw_magic(magic, unsafe { bytes(data, len) })
}

#[no_mangle]
pub extern "C" fn prs_net_client_get_connection_info(
    client: &NetClient,
    latency_ms: &mut i32,
    throughput_bps: &mut i32,
) -> bool {
    if let Some((lat, thr)) = client.inner.get_connection_info() {
        *latency_ms = lat;
        *throughput_bps = thr;
        true
    } else {
        false
    }
}

#[no_mangle]
pub extern "C" fn prs_net_client_get_last_msg_age(client: &NetClient) -> f32 {
    client.inner.get_last_msg_age(session().host.as_ref())
}

#[no_mangle]
pub extern "C" fn prs_net_client_get_last_msg_age_reported(client: &NetClient) -> f32 {
    client.inner.get_last_msg_age_reported(session().host.as_ref())
}

#[no_mangle]
pub extern "C" fn prs_net_client_mark_last_msg_age_reported(client: &NetClient) {
    client.inner.mark_last_msg_age_reported(session().host.as_ref());
}

#[no_mangle]
pub extern "C" fn prs_net_client_is_terminated(client: &NetClient) -> bool {
    client.inner.is_session_terminated()
}

#[no_mangle]
pub extern "C" fn prs_net_client_why_terminated(client: &NetClient) -> i32 {
    client.inner.why_session_terminated()
}

/// # Safety
/// `cb` must be valid to call with `ctx` and temporary payload pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_net_client_drain_user(
    client: &NetClient,
    cb: unsafe extern "C" fn(data: *const u8, len: usize, ctx: *mut c_void),
    ctx: *mut c_void,
) {
    for msg in client.inner.drain_user_messages() {
        // SAFETY: callback contract.
        unsafe { cb(msg.data.as_ptr(), msg.data.len(), ctx) };
    }
}

/// # Safety
/// `cb` must be valid to call with `ctx` and temporary payload pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_net_client_drain_raw_magic(
    client: &NetClient,
    cb: unsafe extern "C" fn(magic: i32, data: *const u8, len: usize, ctx: *mut c_void),
    ctx: *mut c_void,
) {
    for msg in client.inner.drain_raw_magic() {
        // SAFETY: callback contract.
        unsafe { cb(msg.magic, msg.data.as_ptr(), msg.data.len(), ctx) };
    }
}

#[no_mangle]
pub extern "C" fn prs_net_client_remove_user(client: &NetClient) {
    client.inner.remove_user_messages();
}

/// # Safety
/// `cb` must be valid to call with `ctx`.
#[no_mangle]
pub unsafe extern "C" fn prs_net_client_drain_send_complete(
    client: &NetClient,
    cb: unsafe extern "C" fn(id: u32, was_sent: bool, ctx: *mut c_void),
    ctx: *mut c_void,
) {
    for rep in client.inner.drain_send_complete() {
        // SAFETY: callback contract.
        unsafe { cb(rep.id, rep.was_sent, ctx) };
    }
}

#[no_mangle]
pub extern "C" fn prs_net_client_remove_send_complete(client: &NetClient) {
    client.inner.remove_send_complete();
}

#[no_mangle]
pub extern "C" fn prs_net_client_get_statistics(
    client: &NetClient,
    out_buf: *mut u8,
    cap: usize,
) -> usize {
    copy_out(client.inner.get_statistics().as_bytes(), out_buf, cap)
}

// --- Server ---

pub struct NetServer {
    inner: Arc<Server>,
}

/// # Safety
/// `ports` must be null or readable for `count` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_net_server_new(
    ports: *const u16,
    count: usize,
    out_port: &mut u16,
) -> *mut NetServer {
    let s = session();
    let (server, port) = s.pool.open_server(&s.host, ports_slice(ports, count));
    *out_port = port;
    Box::into_raw(Box::new(NetServer { inner: server }))
}

/// # Safety
/// `server` must come from `prs_net_server_new` and not be used again.
#[no_mangle]
pub unsafe extern "C" fn prs_net_server_free(server: *mut NetServer) {
    if server.is_null() {
        return;
    }
    let s = session();
    // SAFETY: caller transfers ownership.
    let srv = unsafe { Box::from_raw(server) };
    if let Some(peer) = s.pool.server_peer() {
        srv.inner.terminate_all(&peer);
        s.host.sleep_ms(DESTRUCT_WAIT);
    }
    s.pool.close_server_peer(&s.host);
    s.pool.clear_server();
    srv.inner.remove_user_messages();
    srv.inner.remove_send_complete();
    srv.inner.remove_players();
    s.pool.check_pool(&s.host);
}

#[no_mangle]
pub extern "C" fn prs_net_server_session_port(server: &NetServer) -> u16 {
    server.inner.session_port()
}

#[no_mangle]
pub extern "C" fn prs_net_server_session_name(
    server: &NetServer,
    out_buf: *mut u8,
    cap: usize,
) -> usize {
    copy_out(&server.inner.session_name(), out_buf, cap)
}

/// # Safety
/// Pointer arguments must be readable for their lengths.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn prs_net_server_init(
    server: &NetServer,
    pwd: *const u8,
    pwd_len: usize,
    host: *const u8,
    host_len: usize,
    max_players: i32,
    init_name: *const u8,
    init_len: usize,
    fmt: *const u8,
    fmt_len: usize,
    player: *const u8,
    player_len: usize,
    version: &NetVersionInfo,
    equal_mod_required: bool,
    magic: i32,
) -> bool {
    let s = session();
    // SAFETY: caller promises readable buffers.
    let ver = unsafe { version.to_rust() };
    // SAFETY: caller promises readable buffers.
    server.inner.init(
        s.host.as_ref(),
        unsafe { bytes(pwd, pwd_len) },
        unsafe { bytes(host, host_len) },
        max_players,
        unsafe { bytes(init_name, init_len) },
        unsafe { bytes(fmt, fmt_len) },
        unsafe { bytes(player, player_len) },
        &ver,
        equal_mod_required,
        magic,
    )
}

/// # Safety
/// `data` must be readable for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_net_server_send_msg(
    server: &NetServer,
    to: i32,
    data: *const u8,
    len: usize,
    out_id: &mut u32,
    flags: u32,
) -> bool {
    let Some(peer) = session().pool.server_peer() else {
        return false;
    };
    // SAFETY: caller promises readable buffer.
    let (ok, id) = server.inner.send_msg(&peer, to, unsafe { bytes(data, len) }, flags);
    if ok {
        *out_id = id;
    }
    ok
}

/// # Safety
/// `data` must be readable for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_net_server_send_raw_magic(
    server: &NetServer,
    to: i32,
    magic: i32,
    data: *const u8,
    len: usize,
) -> bool {
    let Some(peer) = session().pool.server_peer() else {
        return false;
    };
    // SAFETY: caller promises readable buffer.
    server.inner.send_raw_magic(&peer, to, magic, unsafe { bytes(data, len) })
}

#[no_mangle]
pub extern "C" fn prs_net_server_cancel_all(_server: &NetServer) {
    let s = session();
    if let Some(peer) = s.pool.server_peer() {
        let owner = s.pool.server_owner(&s.host);
        Server::cancel_all_messages_in(&peer, owner.as_ref());
    }
}

#[no_mangle]
pub extern "C" fn prs_net_server_get_send_queue_info(
    server: &NetServer,
    to: i32,
    n_msg: &mut i32,
    n_bytes: &mut i32,
    n_msg_g: &mut i32,
    n_bytes_g: &mut i32,
) {
    let Some(peer) = session().pool.server_peer() else {
        *n_msg = 0;
        *n_bytes = 0;
        *n_msg_g = 0;
        *n_bytes_g = 0;
        return;
    };
    let (a, b, c, d) = server.inner.get_send_queue_info(&peer, to);
    *n_msg = a;
    *n_bytes = b;
    *n_msg_g = c;
    *n_bytes_g = d;
}

#[no_mangle]
pub extern "C" fn prs_net_server_get_connection_info(
    server: &NetServer,
    to: i32,
    latency_ms: &mut i32,
    throughput_bps: &mut i32,
) -> bool {
    let s = session();
    let Some(peer) = s.pool.server_peer() else {
        return false;
    };
    let owner = s.pool.server_owner(&s.host);
    if let Some((lat, thr)) = server.inner.get_connection_info(&peer, owner.as_ref(), to) {
        *latency_ms = lat;
        *throughput_bps = thr;
        true
    } else {
        false
    }
}

#[no_mangle]
pub extern "C" fn prs_net_server_get_last_msg_age_reliable(server: &NetServer, player: i32) -> f32 {
    let s = session();
    let Some(peer) = s.pool.server_peer() else {
        return 1.0;
    };
    server.inner.get_last_msg_age_reliable(&peer, s.host.as_ref(), player)
}

/// # Safety
/// `mission` must be readable for `mission_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_net_server_update_description(
    server: &NetServer,
    state: i32,
    mission: *const u8,
    mission_len: usize,
) {
    // SAFETY: caller promises readable buffer.
    server.inner.update_session_description(state, unsafe { bytes(mission, mission_len) });
}

#[no_mangle]
pub extern "C" fn prs_net_server_get_url(server: &NetServer, out_buf: *mut u8, cap: usize) -> bool {
    let s = session();
    if s.pool.server_peer().is_none() {
        return false;
    }
    if let Some(url) = server.inner.get_url(s.host.as_ref()) {
        copy_out(&url, out_buf, cap);
    }
    true
}

#[no_mangle]
pub extern "C" fn prs_net_server_kick_off(server: &NetServer, player: i32, reason: i32) {
    if let Some(peer) = session().pool.server_peer() {
        server.inner.kick_off(&peer, player, reason);
    }
}

/// # Safety
/// `out_buf` must be null or writable for `cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_net_server_get_player_host_ip(
    server: &NetServer,
    player: i32,
    out_buf: *mut u8,
    cap: usize,
) -> bool {
    if out_buf.is_null() || cap == 0 {
        return false;
    }
    // SAFETY: caller provides writable buffer.
    unsafe { *out_buf = 0 };
    let Some(peer) = session().pool.server_peer() else {
        return false;
    };
    if let Some(ip) = server.inner.get_player_host_ip(&peer, player) {
        copy_out(&ip, out_buf, cap);
        true
    } else {
        false
    }
}

/// # Safety
/// `cb` must be valid to call with `ctx` and temporary payload pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_net_server_drain_user(
    server: &NetServer,
    cb: unsafe extern "C" fn(from: i32, data: *const u8, len: usize, ctx: *mut c_void),
    ctx: *mut c_void,
) {
    for (from, data) in server.inner.drain_user_messages() {
        // SAFETY: callback contract.
        unsafe { cb(from, data.as_ptr(), data.len(), ctx) };
    }
}

/// # Safety
/// `cb` must be valid to call with `ctx` and temporary payload pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_net_server_drain_raw_magic(
    server: &NetServer,
    cb: unsafe extern "C" fn(from: i32, magic: i32, data: *const u8, len: usize, ctx: *mut c_void),
    ctx: *mut c_void,
) {
    for msg in server.inner.drain_raw_magic() {
        // SAFETY: callback contract.
        unsafe { cb(msg.from, msg.magic, msg.data.as_ptr(), msg.data.len(), ctx) };
    }
}

#[no_mangle]
pub extern "C" fn prs_net_server_remove_user(server: &NetServer) {
    server.inner.remove_user_messages();
}

/// # Safety
/// `cb` must be valid to call with `ctx`.
#[no_mangle]
pub unsafe extern "C" fn prs_net_server_drain_send_complete(
    server: &NetServer,
    cb: unsafe extern "C" fn(id: u32, was_sent: bool, ctx: *mut c_void),
    ctx: *mut c_void,
) {
    for rep in server.inner.drain_send_complete() {
        // SAFETY: callback contract.
        unsafe { cb(rep.id, rep.was_sent, ctx) };
    }
}

#[no_mangle]
pub extern "C" fn prs_net_server_remove_send_complete(server: &NetServer) {
    server.inner.remove_send_complete();
}

/// # Safety
/// Callbacks must be valid to call with `ctx` and temporary slice pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_net_server_drain_players(
    server: &NetServer,
    on_delete: unsafe extern "C" fn(player: i32, ctx: *mut c_void),
    on_create: unsafe extern "C" fn(
        player: i32,
        bot: bool,
        name: *const u8,
        name_len: usize,
        mods: *const u8,
        mod_len: usize,
        ctx: *mut c_void,
    ),
    on_voice_gone: unsafe extern "C" fn(player: i32, ctx: *mut c_void),
    ctx: *mut c_void,
) {
    let (deleted, created, voice_gone) = server.inner.drain_players();
    for d in deleted {
        // SAFETY: callback contract.
        unsafe { on_delete(d.player, ctx) };
    }
    for c in created {
        // SAFETY: callback contract.
        unsafe {
            on_create(
                c.player,
                c.bot_client,
                c.name.as_ptr(),
                c.name.len(),
                c.mods.as_ptr(),
                c.mods.len(),
                ctx,
            );
        }
    }
    for p in voice_gone {
        // SAFETY: callback contract.
        unsafe { on_voice_gone(p, ctx) };
    }
}

#[no_mangle]
pub extern "C" fn prs_net_server_remove_players(server: &NetServer) {
    server.inner.remove_players();
}

#[no_mangle]
pub extern "C" fn prs_net_server_get_statistics(
    server: &NetServer,
    player: i32,
    out_buf: *mut u8,
    cap: usize,
) -> usize {
    let Some(peer) = session().pool.server_peer() else {
        return copy_out(format!("Unknown player ID = {player}").as_bytes(), out_buf, cap);
    };
    copy_out(server.inner.get_statistics(&peer, player).as_bytes(), out_buf, cap)
}
