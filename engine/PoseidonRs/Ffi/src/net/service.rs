//! C interface of `poseidon_net::service`; declared in `include/PoseidonRs/NetService.h`.

use std::ffi::c_void;

use poseidon_net::service::answer::{self, Mod, Session};
use poseidon_net::service::ban;
use poseidon_net::service::browser::{Browser, Finished, State};
use poseidon_net::service::publisher::Publisher;
use poseidon_net::service::request::{self, App, Filter, Page, Registration};
use poseidon_net::service::xml::{self, Event, Step};
use poseidon_net::service::{address, checksum, identity, token};

use crate::{bytes, send, Reply, Stream, WriteFn};

/// Bytes of C++ that stay unchanged during a call.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct ServiceText {
    data: *const u8,
    size: usize,
}

impl ServiceText {
    /// # Safety
    /// `data` must be readable for `size` bytes for as long as the result is used.
    unsafe fn get<'a>(self) -> &'a [u8] {
        // SAFETY: promised by the caller.
        unsafe { bytes(self.data, self.size) }
    }
}

#[repr(C)]
pub struct ServiceApp {
    name: ServiceText,
    version: i32,
    tag: ServiceText,
}

impl ServiceApp {
    /// # Safety
    /// See [`ServiceText::get`].
    unsafe fn get(&self) -> App<'_> {
        // SAFETY: promised by the caller.
        unsafe { App { name: self.name.get(), version: self.version, tag: self.tag.get() } }
    }
}

#[repr(C)]
pub struct ServiceFilter {
    server_name: ServiceText,
    mission_name: ServiceText,
    min_players: i32,
    max_players: i32,
    include_full_servers: bool,
}

#[repr(C)]
pub struct ServicePackage {
    id: ServiceText,
    revision: i64,
}

#[repr(C)]
pub struct ServiceRegistration {
    app: ServiceText,
    server_id: ServiceText,
    address: ServiceText,
    host_name: ServiceText,
    mission: ServiceText,
    transport: ServiceText,
    version_tag: ServiceText,
    mods: ServiceText,
    platform: ServiceText,
    island: ServiceText,
    description: ServiceText,
    param1: ServiceText,
    param2: ServiceText,
    required_addons: ServiceText,
    mod_packages: *const ServicePackage,
    mod_package_count: usize,
    port: i32,
    actual_version: i32,
    required_version: i32,
    game_state: i32,
    players: i32,
    max_players: i32,
    time_left: i32,
    state_elapsed_seconds: i32,
    difficulty: i32,
    respawn: i32,
    respawn_delay: i32,
    password: bool,
    equal_mod_required: bool,
    cadet_mode: bool,
    join_in_progress: bool,
    disabled_ai: bool,
    locked: bool,
    dedicated: bool,
}

/// # Safety
/// `url` must be readable, `port` writable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_split_address(
    url: ServiceText,
    port: &mut i32,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let (address, number) = address::split(unsafe { url.get() });
    *port = number;
    // SAFETY: promised by the caller.
    unsafe { send(address, write, context) };
    address::is_usable(address, number)
}

/// # Safety
/// `address` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_server_id(
    address: ServiceText,
    port: i32,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&address::server_id(address.get(), port), write, context) };
}

/// # Safety
/// `host` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_attribution(
    host: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&address::attribution(host.get()), write, context) };
}

/// # Safety
/// All texts must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_user_agent(
    app: &ServiceApp,
    role: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&app.get().user_agent(role.get()), write, context) };
}

/// # Safety
/// All texts must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_url(
    host: ServiceText,
    path: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&request::resource_url(host.get(), path.get()), write, context) };
}

/// # Safety
/// All texts must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_page_url(
    host: ServiceText,
    page: i32,
    id: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) {
    let page = match page {
        0 => Page::Server,
        1 => Page::Mod,
        2 => Page::ModVersions,
        3 => Page::ModServers,
        _ => panic!("no such page: {page}"),
    };
    // SAFETY: promised by the caller.
    unsafe { send(&request::page_url(host.get(), page, id.get()), write, context) };
}

/// # Safety
/// All texts must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_list_url(
    app: &ServiceApp,
    host: ServiceText,
    filter: &ServiceFilter,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let (app, host, server_name, mission_name) =
        unsafe { (app.get(), host.get(), filter.server_name.get(), filter.mission_name.get()) };
    let filter = Filter {
        server_name,
        mission_name,
        min_players: filter.min_players,
        max_players: filter.max_players,
        include_full_servers: filter.include_full_servers,
    };
    // SAFETY: promised by the caller.
    unsafe { send(&request::list_url(&app, host, &filter), write, context) };
}

/// # Safety
/// All texts must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_mod_list_url(
    app: &ServiceApp,
    host: ServiceText,
    words: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&request::mod_list_url(&app.get(), host.get(), words.get()), write, context) };
}

/// # Safety
/// All texts and the packages must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_registration_json(
    registration: &ServiceRegistration,
    app: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) {
    let from = registration;
    let packages: &[ServicePackage] = if from.mod_package_count == 0 {
        &[]
    } else {
        // SAFETY: promised by the caller.
        unsafe { std::slice::from_raw_parts(from.mod_packages, from.mod_package_count) }
    };
    // SAFETY: promised by the caller.
    let registration = unsafe {
        Registration {
            app: from.app.get(),
            server_id: from.server_id.get(),
            address: from.address.get(),
            port: from.port,
            host_name: from.host_name.get(),
            mission: from.mission.get(),
            transport: from.transport.get(),
            actual_version: from.actual_version,
            required_version: from.required_version,
            version_tag: from.version_tag.get(),
            password: from.password,
            game_state: from.game_state,
            players: from.players,
            max_players: from.max_players,
            time_left: from.time_left,
            state_elapsed_seconds: from.state_elapsed_seconds,
            mods: from.mods.get(),
            mod_packages: packages
                .iter()
                .map(|package| (package.id.get(), package.revision))
                .collect(),
            equal_mod_required: from.equal_mod_required,
            platform: from.platform.get(),
            island: from.island.get(),
            cadet_mode: from.cadet_mode,
            difficulty: from.difficulty,
            join_in_progress: from.join_in_progress,
            disabled_ai: from.disabled_ai,
            respawn: from.respawn,
            respawn_delay: from.respawn_delay,
            locked: from.locked,
            dedicated: from.dedicated,
            description: from.description.get(),
            param1: from.param1.get(),
            param2: from.param2.get(),
            required_addons: from.required_addons.get(),
        }
    };
    // SAFETY: promised by the caller.
    unsafe { send(&registration.to_json(app.get()), write, context) };
}

/// # Safety
/// `text` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_for_log(
    text: ServiceText,
    limit: usize,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&answer::for_log(text.get(), limit), write, context) };
}

fn put_i64(reply: &mut Reply, value: i64) {
    reply.u64(value as u64);
}

fn put_session(reply: &mut Reply, session: &Session) {
    reply.bytes(&session.app);
    reply.bytes(&session.address);
    reply.i32(session.port);
    reply.bytes(&session.host_name);
    reply.bytes(&session.mission);
    reply.bytes(&session.transport);
    reply.i32(session.actual_version);
    reply.i32(session.required_version);
    reply.bytes(&session.version_tag);
    reply.i32(session.password.into());
    reply.i32(session.game_state);
    reply.i32(session.ping);
    reply.i32(session.players);
    reply.i32(session.max_players);
    reply.i32(session.time_left);
    reply.i32(session.state_elapsed_seconds);
    reply.bytes(&session.mods);
    reply.list(&session.mod_packages, |reply, (id, revision)| {
        reply.bytes(id);
        put_i64(reply, *revision);
    });
    reply.i32(session.equal_mod_required.into());
}

fn put_mod(reply: &mut Reply, entry: &Mod) {
    reply.bytes(&entry.id);
    reply.bytes(&entry.app);
    reply.i32(entry.actual_version);
    reply.bytes(&entry.version_tag);
    reply.i32(entry.compatible.into());
    reply.bytes(&entry.name);
    reply.bytes(&entry.version);
    put_i64(reply, entry.package_revision);
    reply.bytes(&entry.sha256);
    put_i64(reply, entry.published_unix_ms);
    reply.bytes(&entry.folder_name);
    reply.bytes(&entry.description);
    reply.list(&entry.authors, |reply, author| reply.bytes(author));
    reply.bytes(&entry.homepage_url);
    reply.bytes(&entry.download_url);
    put_i64(reply, entry.size_bytes);
}

/// Sends what is read from `text`, if anything.
///
/// # Safety
/// `text` must be readable, and `write` callable with `context`.
unsafe fn read_answer<T>(
    text: ServiceText,
    write: WriteFn,
    context: *mut c_void,
    read: fn(&[u8]) -> Option<T>,
    put: impl FnOnce(&mut Reply, &T),
) -> bool {
    // SAFETY: promised by the caller.
    let Some(answer) = read(unsafe { text.get() }) else { return false };
    let mut reply = Reply::default();
    put(&mut reply, &answer);
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
    true
}

/// # Safety
/// `text` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_read_sessions(
    text: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    unsafe {
        read_answer(text, write, context, answer::sessions, |reply, sessions| {
            reply.list(sessions, put_session);
        })
    }
}

/// # Safety
/// `text` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_read_mods(
    text: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    unsafe {
        read_answer(text, write, context, answer::mods, |reply, mods| reply.list(mods, put_mod))
    }
}

/// # Safety
/// `text` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_read_mod(
    text: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    unsafe { read_answer(text, write, context, answer::mod_detail, put_mod) }
}

/// # Safety
/// `text` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_read_mod_users(
    text: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    unsafe {
        read_answer(text, write, context, answer::mod_users, |reply, users| {
            reply.list(users, |reply, user| {
                reply.bytes(&user.server_id);
                reply.bytes(&user.host_name);
                reply.bytes(&user.mission);
                reply.i32(user.players);
                reply.i32(user.max_players);
                reply.i32(user.password.into());
            });
        })
    }
}

/// # Safety
/// `text` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_read_server(
    text: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    unsafe {
        read_answer(text, write, context, answer::server_detail, |reply, detail| {
            put_session(reply, &detail.server);
            reply.list(&detail.players, |reply, player| {
                reply.bytes(&player.name);
                reply.bytes(&player.role);
            });
            reply.list(&detail.mods, |reply, reference| {
                reply.bytes(&reference.id);
                reply.bytes(&reference.name);
                reply.i32(reference.known.into());
                reply.bytes(&reference.version);
                reply.bytes(&reference.description);
                reply.bytes(&reference.homepage_url);
                reply.bytes(&reference.download_url);
            });
            reply.list(&detail.player_history, |reply, sample| {
                put_i64(reply, sample.observed_unix_ms);
                reply.i32(sample.players);
            });
            reply.list(&detail.recent_sessions, |reply, session| {
                reply.bytes(&session.mission);
                reply.bytes(&session.label);
                reply.i32(session.played_minutes);
                reply.i32(session.peak_players);
                put_i64(reply, session.ended_unix_ms);
            });
        })
    }
}

/// # Safety
/// `answer` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_issued_token(
    answer: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&token::issued(answer.get()).unwrap_or_default(), write, context) };
}

/// # Safety
/// `folder` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_token_path(
    folder: ServiceText,
    port: i32,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&token::path(folder.get(), port), write, context) };
}

/// # Safety
/// `path` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_service_load_token(
    path: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&token::load(path.get()), write, context) };
}

/// # Safety
/// Both texts must be readable.
#[no_mangle]
pub unsafe extern "C" fn prs_service_store_token(path: ServiceText, token: ServiceText) -> bool {
    // SAFETY: promised by the caller.
    unsafe { token::store(path.get(), token.get()) }
}

#[no_mangle]
pub extern "C" fn prs_browser_new() -> Box<Browser> {
    Box::default()
}

#[no_mangle]
pub extern "C" fn prs_browser_free(browser: Box<Browser>) {
    drop(browser);
}

#[no_mangle]
pub extern "C" fn prs_browser_is_waiting(browser: &Browser) -> bool {
    browser.state() == State::ListTransfer
}

#[no_mangle]
pub extern "C" fn prs_browser_update(browser: &mut Browser) -> bool {
    browser.update()
}

#[no_mangle]
pub extern "C" fn prs_browser_think(browser: &mut Browser, done: bool) -> i32 {
    match browser.think(done) {
        None => 0,
        Some(Finished::Show) => 1,
        Some(Finished::Discard) => 2,
    }
}

#[no_mangle]
pub extern "C" fn prs_browser_halt(browser: &mut Browser) {
    browser.halt();
}

#[no_mangle]
pub extern "C" fn prs_browser_clear(browser: &mut Browser) {
    browser.clear();
}

#[no_mangle]
pub extern "C" fn prs_publisher_new() -> Box<Publisher> {
    Box::default()
}

#[no_mangle]
pub extern "C" fn prs_publisher_free(publisher: Box<Publisher>) {
    drop(publisher);
}

#[no_mangle]
pub extern "C" fn prs_publisher_is_due(publisher: &Publisher, now: u64) -> bool {
    publisher.is_due(now)
}

#[no_mangle]
pub extern "C" fn prs_publisher_is_registered(publisher: &Publisher) -> bool {
    publisher.is_registered()
}

/// # Safety
/// `write` must be callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_publisher_server_id(
    publisher: &Publisher,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(publisher.published(), write, context) };
}

/// # Safety
/// `server_id` must be readable.
#[no_mangle]
pub unsafe extern "C" fn prs_publisher_sent(
    publisher: &mut Publisher,
    server_id: ServiceText,
    ok: bool,
    now: u64,
) {
    // SAFETY: promised by the caller.
    publisher.sent(unsafe { server_id.get() }, ok, now);
}

/// # Safety
/// `stream` must describe a stream, and `write` must be callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_xml_next(
    stream: &mut Stream,
    write: WriteFn,
    context: *mut c_void,
) -> i32 {
    // SAFETY: promised by the caller.
    let events = match unsafe { stream.with(xml::next) } {
        Step::Events(events) => events,
        Step::EndOfDocument => return 1,
        Step::Failed => return 2,
    };
    let mut reply = Reply::default();
    reply.list(&events, |reply, event| match event {
        Event::Start { name, attributes } => {
            reply.i32(0);
            reply.bytes(name);
            reply.list(attributes, |reply, (name, value)| {
                reply.bytes(name);
                reply.bytes(value);
            });
        }
        Event::End(name) => {
            reply.i32(1);
            reply.bytes(name);
        }
        Event::Characters(text) => {
            reply.i32(2);
            reply.bytes(text);
        }
    });
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
    0
}

/// # Safety
/// `text` must be readable.
#[no_mangle]
pub unsafe extern "C" fn prs_parse_ipv4(text: ServiceText, address: &mut u32) -> bool {
    // SAFETY: promised by the caller.
    let parsed = ban::parse_ipv4(unsafe { text.get() });
    *address = parsed.unwrap_or(*address);
    parsed.is_some()
}

/// # Safety
/// `write` must be callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_format_ipv4(address: u32, write: WriteFn, context: *mut c_void) {
    // SAFETY: promised by the caller.
    unsafe { send(ban::format_ipv4(address).as_bytes(), write, context) };
}

/// # Safety
/// `text` must be readable, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_read_ban_list(
    text: ServiceText,
    write: WriteFn,
    context: *mut c_void,
) {
    let mut reply = Reply::default();
    // SAFETY: promised by the caller.
    reply.list(&ban::read_list(unsafe { text.get() }), |reply, &address| reply.u32(address));
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
}

/// # Safety
/// `addresses` must be readable for `count` elements, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_write_ban_list(
    addresses: *const u32,
    count: usize,
    write: WriteFn,
    context: *mut c_void,
) {
    let addresses = if count == 0 {
        &[]
    } else {
        // SAFETY: promised by the caller.
        unsafe { std::slice::from_raw_parts(addresses, count) }
    };
    // SAFETY: promised by the caller.
    unsafe { send(&ban::write_list(addresses), write, context) };
}

/// # Safety
/// `text` must be readable.
#[no_mangle]
pub unsafe extern "C" fn prs_ban_mode(text: ServiceText) -> i32 {
    // SAFETY: promised by the caller.
    ban::ban_mode(unsafe { text.get() }) as i32
}

/// # Safety
/// `machine_id` must be readable.
#[no_mangle]
pub unsafe extern "C" fn prs_player_id(machine_id: ServiceText) -> u64 {
    // SAFETY: promised by the caller.
    identity::player_id(unsafe { machine_id.get() })
}

/// # Safety
/// `data` must be readable.
#[no_mangle]
pub unsafe extern "C" fn prs_file_checksum(data: ServiceText, offset: i32, size: i32) -> u32 {
    // SAFETY: promised by the caller.
    checksum::of_part(unsafe { data.get() }, offset, size)
}
