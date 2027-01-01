//! C interface of `poseidon_net::rules`; declared in `include/PoseidonRs/NetRules.h`.

use std::ffi::c_void;

use poseidon_core::text::until_nul;
use poseidon_net::rules::bandwidth::{
    estimate_client_bandwidth, estimate_server_bandwidth, ClientBandwidthInput,
    ServerBandwidthInput,
};
use poseidon_net::rules::mission;
use poseidon_net::rules::paths;
use poseidon_net::rules::segments::{self, Piece, Received, Receiver};
use poseidon_net::rules::votes::Voting;

use crate::{bytes, send, WriteFn};

/// Bytes of C++ that stay unchanged during a call.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct RulesText {
    data: *const u8,
    size: usize,
}

impl RulesText {
    /// # Safety
    /// `data` must be readable for `size` bytes for as long as the result is used.
    unsafe fn get<'a>(self) -> &'a [u8] {
        // SAFETY: promised by the caller.
        unsafe { bytes(self.data, self.size) }
    }

    /// # Safety
    /// See [`Self::get`].
    unsafe fn get_cstr<'a>(self) -> &'a [u8] {
        // SAFETY: promised by the caller.
        until_nul(unsafe { self.get() })
    }
}

/// Opaque handle to a [`Receiver`].
pub struct RulesReceiver(Receiver);

#[no_mangle]
pub extern "C" fn prs_rules_receiver_new() -> *mut RulesReceiver {
    Box::into_raw(Box::new(RulesReceiver(Receiver::new())))
}

/// # Safety
/// `receiver` must be null or returned by [`prs_rules_receiver_new`] and not freed yet.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_receiver_free(receiver: *mut RulesReceiver) {
    if !receiver.is_null() {
        // SAFETY: promised by the caller.
        unsafe { drop(Box::from_raw(receiver)) };
    }
}

/// # Safety
/// `receiver` must be a valid pointer from [`prs_rules_receiver_new`]; texts must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_receiver_receive(
    receiver: *mut RulesReceiver,
    path: RulesText,
    total_size: i32,
    total_segments: i32,
    segment: i32,
    offset: i32,
    data: RulesText,
    write: WriteFn,
    ctx: *mut c_void,
) -> i32 {
    if receiver.is_null() {
        return -1;
    }
    // SAFETY: promised by the caller.
    let receiver = unsafe { &mut (*receiver).0 };
    // SAFETY: promised by the caller.
    let path = unsafe { path.get() };
    // SAFETY: promised by the caller.
    let data = unsafe { data.get() };
    let piece = Piece { total_size, total_segments, segment, offset, data };
    match receiver.receive(path, &piece) {
        Received::Refused => -1,
        Received::Partial => 0,
        Received::Complete(file) => {
            // SAFETY: promised by the caller.
            unsafe { send(&file, write, ctx) };
            1
        }
    }
}

/// # Safety
/// `receiver` must be valid or null; `path` must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_receiver_has_segment(
    receiver: *const RulesReceiver,
    path: RulesText,
    segment: i32,
) -> bool {
    if receiver.is_null() {
        return false;
    }
    // SAFETY: promised by the caller.
    let receiver = unsafe { &(*receiver).0 };
    // SAFETY: promised by the caller.
    let path = unsafe { path.get() };
    receiver.has_segment(path, segment)
}

/// # Safety
/// `receiver` must be valid or null; texts must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_receiver_unfinished_bytes(
    receiver: *const RulesReceiver,
    prefix: RulesText,
    user_dir: RulesText,
) -> i64 {
    if receiver.is_null() {
        return 0;
    }
    // SAFETY: promised by the caller.
    let receiver = unsafe { &(*receiver).0 };
    // SAFETY: promised by the caller.
    let prefix = unsafe { prefix.get() };
    // SAFETY: promised by the caller.
    let user_dir = unsafe { user_dir.get() };
    receiver.unfinished_bytes(prefix, user_dir)
}

/// # Safety
/// `receiver` must be valid or null; `path` must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_receiver_is_receiving(
    receiver: *const RulesReceiver,
    path: RulesText,
) -> bool {
    if receiver.is_null() {
        return false;
    }
    // SAFETY: promised by the caller.
    let receiver = unsafe { &(*receiver).0 };
    // SAFETY: promised by the caller.
    let path = unsafe { path.get() };
    receiver.is_receiving(path)
}

/// # Safety
/// `receiver` must be valid or null; `path` must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_receiver_pending_bytes(
    receiver: *const RulesReceiver,
    path: RulesText,
) -> i32 {
    if receiver.is_null() {
        return -1;
    }
    // SAFETY: promised by the caller.
    let receiver = unsafe { &(*receiver).0 };
    // SAFETY: promised by the caller.
    let path = unsafe { path.get() };
    receiver.pending_bytes(path).unwrap_or(-1)
}

/// # Safety
/// `receiver` must be valid or null; texts must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_receiver_drop_unfinished(
    receiver: *mut RulesReceiver,
    prefix: RulesText,
    user_dir: RulesText,
) {
    if receiver.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let receiver = unsafe { &mut (*receiver).0 };
    // SAFETY: promised by the caller.
    let prefix = unsafe { prefix.get() };
    // SAFETY: promised by the caller.
    let user_dir = unsafe { user_dir.get() };
    receiver.drop_unfinished(prefix, user_dir);
}

/// # Safety
/// `receiver` must be valid or null; output pointers must be valid or null.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_receiver_progress(
    receiver: *const RulesReceiver,
    out_received: *mut i32,
    out_total: *mut i32,
) -> bool {
    if receiver.is_null() {
        return false;
    }
    // SAFETY: promised by the caller.
    let receiver = unsafe { &(*receiver).0 };
    let Some((received, total)) = receiver.progress() else { return false };
    if !out_received.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_received = received };
    }
    if !out_total.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_total = total };
    }
    true
}

/// # Safety
/// `receiver` and `path` must be valid; output pointers must be valid or null.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn prs_rules_receiver_missing_request(
    receiver: *const RulesReceiver,
    path: RulesText,
    now: u32,
    first_segment_time: u32,
    last_segment_time: u32,
    last_request_time: u32,
    highest_received: i32,
    last_request_first: i32,
    last_request_count: i32,
    out_total_segments: *mut i32,
    out_first_missing: *mut i32,
    out_missing_count: *mut i32,
    out_delay: *mut u32,
) -> bool {
    if receiver.is_null() {
        return false;
    }
    // SAFETY: promised by the caller.
    let receiver = unsafe { &(*receiver).0 };
    // SAFETY: promised by the caller.
    let path = unsafe { path.get() };
    let Some(file) = receiver.file(path) else { return false };
    let times = segments::BulkTimes {
        now,
        first_segment_time,
        last_segment_time,
        last_request_time,
        highest_received,
        last_request_first,
        last_request_count,
    };
    let Some((first_missing, missing_count, delay)) =
        segments::bulk_missing_request(&file.segments, &times)
    else {
        return false;
    };
    let total_segments = i32::try_from(file.segments.len()).unwrap_or(i32::MAX);
    if !out_total_segments.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_total_segments = total_segments };
    }
    if !out_first_missing.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_first_missing = first_missing };
    }
    if !out_missing_count.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_missing_count = missing_count };
    }
    if !out_delay.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_delay = delay };
    }
    true
}

#[no_mangle]
pub extern "C" fn prs_rules_server_upload_unfinished_allowed(
    is_receiving: bool,
    has_upload_dir: bool,
    unfinished_bytes: i64,
    total_size: i32,
    max_custom_file_size: i64,
) -> bool {
    segments::server_upload_unfinished_allowed(
        is_receiving,
        has_upload_dir,
        unfinished_bytes,
        total_size,
        max_custom_file_size,
    )
}

#[repr(C)]
pub struct RulesVote {
    player: i32,
    value: RulesText,
}

/// Builds a `Voting` from raw C++ `Vote` entries.
/// Invariant: `Voting::add` enforces one vote per player ID (if a duplicate player ID is passed,
/// the later entry replaces the earlier one, matching `Voting::Add` in C++).
unsafe fn build_voting(
    votes: *const RulesVote,
    vote_count: usize,
    threshold: f32,
    selection: bool,
) -> Voting {
    let mut voting = Voting::new(Vec::new(), threshold, selection);
    if !votes.is_null() && vote_count > 0 {
        // SAFETY: promised by the caller.
        let slice = unsafe { std::slice::from_raw_parts(votes, vote_count) };
        for v in slice {
            // SAFETY: promised by the caller.
            let val = unsafe { v.value.get() };
            voting.add(v.player, Some(val));
        }
    }
    voting
}

/// # Safety
/// Pointer arguments must be valid for their counts (or null when count is 0).
#[no_mangle]
pub unsafe extern "C" fn prs_rules_voting_check(
    votes: *const RulesVote,
    vote_count: usize,
    identities: *const i32,
    identity_count: usize,
    threshold: f32,
    selection: bool,
) -> bool {
    // SAFETY: promised by the caller.
    let voting = unsafe { build_voting(votes, vote_count, threshold, selection) };
    let ids: &[i32] = if identities.is_null() || identity_count == 0 {
        &[]
    } else {
        // SAFETY: promised by the caller.
        unsafe { std::slice::from_raw_parts(identities, identity_count) }
    };
    voting.check(ids)
}

/// # Safety
/// Pointer arguments must be valid for their counts (or null when count is 0).
#[no_mangle]
pub unsafe extern "C" fn prs_rules_voting_best(
    votes: *const RulesVote,
    vote_count: usize,
    out_max: *mut i32,
    out_max2: *mut i32,
) -> i32 {
    if votes.is_null() || vote_count == 0 {
        return -1;
    }
    // SAFETY: promised by the caller.
    let slice = unsafe { std::slice::from_raw_parts(votes, vote_count) };
    let mut values: Vec<&[u8]> = Vec::new();
    let mut first_index: Vec<usize> = Vec::new();
    let mut counts: Vec<i32> = Vec::new();
    for (idx, v) in slice.iter().enumerate() {
        // SAFETY: promised by the caller.
        let val = unsafe { v.value.get() };
        match values.iter().position(|&existing| existing == val) {
            Some(j) => counts[j] += 1,
            None => {
                values.push(val);
                first_index.push(idx);
                counts.push(1);
            }
        }
    }
    let mut best_j: Option<usize> = None;
    let mut max_votes = 0;
    for (j, &c) in counts.iter().enumerate() {
        if c > max_votes {
            max_votes = c;
            best_j = Some(j);
        }
    }
    let mut max2_votes = 0;
    for (j, &c) in counts.iter().enumerate() {
        if c > max2_votes && Some(j) != best_j {
            max2_votes = c;
        }
    }
    if !out_max.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_max = max_votes };
    }
    if !out_max2.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_max2 = max2_votes };
    }
    best_j.map(|j| first_index[j] as i32).unwrap_or(-1)
}

/// # Safety
/// `path` must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_is_safe_transferred_asset_path(path: RulesText) -> bool {
    // SAFETY: promised by the caller.
    paths::is_safe_transferred_asset_path(unsafe { path.get_cstr() })
}

/// # Safety
/// `name` must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_is_safe_mission_file_name(name: RulesText) -> bool {
    // SAFETY: promised by the caller.
    paths::is_safe_mission_file_name(unsafe { name.get_cstr() })
}

/// # Safety
/// Texts and `write`/`ctx` must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_mission_cache_base_path(
    cache_folder: RulesText,
    name: RulesText,
    write: WriteFn,
    ctx: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let out = paths::mission_cache_base_path(unsafe { cache_folder.get_cstr() }, unsafe {
        name.get_cstr()
    });
    // SAFETY: promised by the caller.
    unsafe { send(&out, write, ctx) };
}

/// # Safety
/// Texts and `write`/`ctx` must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_mission_cache_pbo_path(
    cache_folder: RulesText,
    name: RulesText,
    write: WriteFn,
    ctx: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let out = paths::mission_cache_pbo_path(unsafe { cache_folder.get_cstr() }, unsafe {
        name.get_cstr()
    });
    // SAFETY: promised by the caller.
    unsafe { send(&out, write, ctx) };
}

/// # Safety
/// Texts and `write`/`ctx` must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_mission_cache_pbo_from_transfer(
    cache_folder: RulesText,
    transfer_path: RulesText,
    write: WriteFn,
    ctx: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let out =
        paths::mission_cache_pbo_path_from_transfer(unsafe { cache_folder.get_cstr() }, unsafe {
            transfer_path.get_cstr()
        });
    // SAFETY: promised by the caller.
    unsafe { send(&out, write, ctx) };
}

/// # Safety
/// Text and `write`/`ctx` must be valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_mission_bank_path(
    transfer_path: RulesText,
    write: WriteFn,
    ctx: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let out = mission::mission_bank_path(unsafe { transfer_path.get_cstr() });
    // SAFETY: promised by the caller.
    unsafe { send(&out, write, ctx) };
}

#[repr(C)]
pub struct RulesServerBandwidthIn {
    is_bot: bool,
    dedicated: bool,
    n_players: i32,
    msg_queued: i32,
    bytes_queued: i32,
    msg_guaranteed: i32,
    bytes_guaranteed: i32,
    has_connection_info: bool,
    throughput_bps: i32,
    max_msg_send: i32,
    ds_max_msg_send: i32,
    min_bandwidth: i32,
    ds_min_bandwidth: i32,
    max_bandwidth: i32,
    avg_frame_duration_ms: f32,
}

/// # Safety
/// All pointers must be non-null and valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_estimate_server_bandwidth(
    input: *const RulesServerBandwidthIn,
    out_msg_max: *mut i32,
    out_bytes_max: *mut i32,
) {
    if input.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let i = unsafe { &*input };
    let (msg_max, bytes_max) = estimate_server_bandwidth(&ServerBandwidthInput {
        is_bot: i.is_bot,
        dedicated: i.dedicated,
        n_players: i.n_players,
        msg_queued: i.msg_queued,
        bytes_queued: i.bytes_queued,
        msg_guaranteed: i.msg_guaranteed,
        bytes_guaranteed: i.bytes_guaranteed,
        has_connection_info: i.has_connection_info,
        throughput_bps: i.throughput_bps,
        max_msg_send: i.max_msg_send,
        ds_max_msg_send: i.ds_max_msg_send,
        min_bandwidth: i.min_bandwidth,
        ds_min_bandwidth: i.ds_min_bandwidth,
        max_bandwidth: i.max_bandwidth,
        avg_frame_duration_ms: i.avg_frame_duration_ms,
    });
    if !out_msg_max.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_msg_max = msg_max };
    }
    if !out_bytes_max.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_bytes_max = bytes_max };
    }
}

#[repr(C)]
pub struct RulesClientBandwidthIn {
    is_bot: bool,
    n_players: i32,
    has_connection_info: bool,
    latency_ms: i32,
    throughput_bps: i32,
    max_msg_send: i32,
    min_bandwidth: i32,
    max_bandwidth: i32,
}

/// # Safety
/// All pointers must be non-null and valid for the call.
#[no_mangle]
pub unsafe extern "C" fn prs_rules_estimate_client_bandwidth(
    input: *const RulesClientBandwidthIn,
    out_msg_max: *mut i32,
    out_bytes_max: *mut i32,
    out_mark_poor: *mut bool,
) {
    if input.is_null() {
        return;
    }
    // SAFETY: promised by the caller.
    let i = unsafe { &*input };
    let (msg_max, bytes_max, mark_poor) = estimate_client_bandwidth(&ClientBandwidthInput {
        is_bot: i.is_bot,
        n_players: i.n_players,
        has_connection_info: i.has_connection_info,
        latency_ms: i.latency_ms,
        throughput_bps: i.throughput_bps,
        max_msg_send: i.max_msg_send,
        min_bandwidth: i.min_bandwidth,
        max_bandwidth: i.max_bandwidth,
    });
    if !out_msg_max.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_msg_max = msg_max };
    }
    if !out_bytes_max.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_bytes_max = bytes_max };
    }
    if !out_mark_poor.is_null() {
        // SAFETY: promised by the caller.
        unsafe { *out_mark_poor = mark_poor };
    }
}
