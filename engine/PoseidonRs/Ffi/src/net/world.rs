//! C interface to `poseidon_net::world`; declared in `include/PoseidonRs/NetWorld.h`.

use std::ffi::{c_char, c_void, CStr};

use poseidon_net::world::{
    self, MinMaxAvg, NetTransportMessageAge, RemoteExecTargetSelector, TokenBucket,
    MAX_REMOTE_EXEC_TARGET_ARRAY_COUNT, MAX_REMOTE_EXEC_TARGET_ARRAY_DEPTH,
};

/// Flat pre-order representation of a `RemoteExecTargetSelector` tree.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteExecTargetNode {
    /// 0 = Scalar, 1 = Object, 2 = Group, 3 = Array.
    pub kind: i32,
    /// Scalar value, NetworkId::creator, or array item count.
    pub value0: i32,
    /// NetworkId::id for Object/Group, 0 otherwise.
    pub value1: i32,
}

fn unflatten_selector(
    nodes: &[RemoteExecTargetNode],
    idx: &mut usize,
    depth: usize,
) -> Option<RemoteExecTargetSelector> {
    if depth > MAX_REMOTE_EXEC_TARGET_ARRAY_DEPTH {
        return None;
    }
    let node = *nodes.get(*idx)?;
    *idx += 1;
    match node.kind {
        0 => Some(RemoteExecTargetSelector::Scalar(node.value0)),
        1 => Some(RemoteExecTargetSelector::Object { creator: node.value0, id: node.value1 }),
        2 => Some(RemoteExecTargetSelector::Group { creator: node.value0, id: node.value1 }),
        3 => {
            if node.value0 < 0 || (node.value0 as usize) > MAX_REMOTE_EXEC_TARGET_ARRAY_COUNT {
                return None;
            }
            let count = node.value0 as usize;
            let mut items = Vec::with_capacity(count.min(64));
            for _ in 0..count {
                items.push(unflatten_selector(nodes, idx, depth + 1)?);
            }
            Some(RemoteExecTargetSelector::Array(items))
        }
        _ => None,
    }
}

fn flatten_selector(sel: &RemoteExecTargetSelector, out: &mut Vec<RemoteExecTargetNode>) {
    match sel {
        RemoteExecTargetSelector::Scalar(v) => {
            out.push(RemoteExecTargetNode { kind: 0, value0: *v, value1: 0 });
        }
        RemoteExecTargetSelector::Object { creator, id } => {
            out.push(RemoteExecTargetNode { kind: 1, value0: *creator, value1: *id });
        }
        RemoteExecTargetSelector::Group { creator, id } => {
            out.push(RemoteExecTargetNode { kind: 2, value0: *creator, value1: *id });
        }
        RemoteExecTargetSelector::Array(items) => {
            out.push(RemoteExecTargetNode { kind: 3, value0: items.len() as i32, value1: 0 });
            for item in items {
                flatten_selector(item, out);
            }
        }
    }
}

/// # Safety
/// `pos` and `cam_pos` must each be readable for 3 `f32` values.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_calculate_error_coef(
    pos: *const f32,
    cam_pos: *const f32,
) -> f32 {
    if pos.is_null() || cam_pos.is_null() {
        return 1.0_f32;
    }
    // SAFETY: caller promises `pos` and `cam_pos` each hold 3 readable floats.
    let (p, c) = unsafe { (*(pos.cast::<[f32; 3]>()), *(cam_pos.cast::<[f32; 3]>())) };
    world::calculate_error_coef(p, c)
}

/// # Safety
/// Output pointers must be valid and writable when non-null.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_min_max_avg_reset(
    min: *mut f32,
    max: *mut f32,
    sum: *mut f32,
    weight: *mut f32,
) {
    if min.is_null() || max.is_null() || sum.is_null() || weight.is_null() {
        return;
    }
    let state = MinMaxAvg::new();
    // SAFETY: caller promises all four pointers are valid and writable.
    unsafe {
        *min = state.min;
        *max = state.max;
        *sum = state.sum;
        *weight = state.weight;
    }
}

/// # Safety
/// State pointers must be valid and writable when non-null.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_min_max_avg_sample(
    min: *mut f32,
    max: *mut f32,
    sum: *mut f32,
    weight: *mut f32,
    value: f32,
    sample_weight: f32,
) {
    if min.is_null() || max.is_null() || sum.is_null() || weight.is_null() {
        return;
    }
    // SAFETY: caller promises all four pointers are valid for read/write.
    let mut state = unsafe { MinMaxAvg { min: *min, max: *max, sum: *sum, weight: *weight } };
    state.sample(value, sample_weight);
    // SAFETY: caller promises all four pointers are valid for read/write.
    unsafe {
        *min = state.min;
        *max = state.max;
        *sum = state.sum;
        *weight = state.weight;
    }
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_min_max_avg_get_min(
    min: f32,
    max: f32,
    sum: f32,
    weight: f32,
) -> f32 {
    MinMaxAvg { min, max, sum, weight }.get_min()
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_min_max_avg_get_max(
    min: f32,
    max: f32,
    sum: f32,
    weight: f32,
) -> f32 {
    MinMaxAvg { min, max, sum, weight }.get_max()
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_min_max_avg_get_avg(
    min: f32,
    max: f32,
    sum: f32,
    weight: f32,
) -> f32 {
    MinMaxAvg { min, max, sum, weight }.get_avg()
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_file_transfer_segment_count(
    total_size: i32,
    max_segment_size: i32,
) -> i32 {
    world::file_transfer_segment_count(total_size, max_segment_size)
}

/// # Safety
/// `segment_received`, `received_bytes`, and `remaining_segments` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_file_transfer_apply_received_segment(
    segment_received: *mut bool,
    segment_size: i32,
    received_bytes: *mut i32,
    remaining_segments: *mut i32,
) -> bool {
    if segment_received.is_null() || received_bytes.is_null() || remaining_segments.is_null() {
        return false;
    }
    // SAFETY: caller promises all three pointers are valid and writable.
    unsafe {
        world::apply_received_file_transfer_segment(
            &mut *segment_received,
            segment_size,
            &mut *received_bytes,
            &mut *remaining_segments,
        )
    }
}

/// Encodes a flat pre-order `RemoteExecTargetNode` tree to wire bytes.
/// On success, `*out_bytes` and `*out_len` receive an allocation to be released with
/// [`poseidon_net_world_free_bytes`].
///
/// # Safety
/// `nodes` must be readable for `node_count` elements when `node_count > 0`;
/// `out_bytes` and `out_len` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_remote_exec_selector_encode(
    nodes: *const RemoteExecTargetNode,
    node_count: usize,
    out_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> bool {
    if out_bytes.is_null() || out_len.is_null() {
        return false;
    }
    // SAFETY: caller promises `out_bytes` and `out_len` are writable.
    unsafe {
        *out_bytes = std::ptr::null_mut();
        *out_len = 0;
    }
    if nodes.is_null() || node_count == 0 {
        return false;
    }
    // SAFETY: caller promises `nodes` holds `node_count` readable elements.
    let slice = unsafe { std::slice::from_raw_parts(nodes, node_count) };
    let mut idx = 0;
    let Some(sel) = unflatten_selector(slice, &mut idx, 0) else {
        return false;
    };
    if idx != slice.len() {
        return false;
    }
    let Some(encoded) = world::encode_remote_exec_target_selector(&sel) else {
        return false;
    };
    let mut boxed = encoded.into_boxed_slice();
    let len = boxed.len();
    let ptr = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    // SAFETY: caller promises `out_bytes` and `out_len` are writable.
    unsafe {
        *out_bytes = ptr;
        *out_len = len;
    }
    true
}

/// Decodes wire bytes into a flat pre-order `RemoteExecTargetNode` tree.
/// On success, `*out_nodes` and `*out_node_count` receive an allocation to be released with
/// [`poseidon_net_world_free_remote_exec_nodes`].
///
/// # Safety
/// `bytes` must be readable for `len` bytes when `len > 0`;
/// `out_nodes` and `out_node_count` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_remote_exec_selector_decode(
    bytes: *const u8,
    len: usize,
    out_nodes: *mut *mut RemoteExecTargetNode,
    out_node_count: *mut usize,
) -> bool {
    if out_nodes.is_null() || out_node_count.is_null() {
        return false;
    }
    // SAFETY: caller promises `out_nodes` and `out_node_count` are writable.
    unsafe {
        *out_nodes = std::ptr::null_mut();
        *out_node_count = 0;
    }
    let slice = if bytes.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: caller promises `bytes` holds `len` readable bytes.
        unsafe { std::slice::from_raw_parts(bytes, len) }
    };
    let Some(sel) = world::decode_remote_exec_target_selector(slice) else {
        return false;
    };
    let mut nodes = Vec::new();
    flatten_selector(&sel, &mut nodes);
    let mut boxed = nodes.into_boxed_slice();
    let count = boxed.len();
    let ptr = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    // SAFETY: caller promises `out_nodes` and `out_node_count` are writable.
    unsafe {
        *out_nodes = ptr;
        *out_node_count = count;
    }
    true
}

/// # Safety
/// `(ptr, len)` must have been returned by [`poseidon_net_world_remote_exec_selector_encode`]
/// and not freed yet.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_free_bytes(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        // SAFETY: promised by the caller.
        unsafe {
            let slice = std::ptr::slice_from_raw_parts_mut(ptr, len);
            drop(Box::from_raw(slice));
        }
    }
}

/// # Safety
/// `(ptr, count)` must have been returned by [`poseidon_net_world_remote_exec_selector_decode`]
/// and not freed yet.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_free_remote_exec_nodes(
    ptr: *mut RemoteExecTargetNode,
    count: usize,
) {
    if !ptr.is_null() && count > 0 {
        // SAFETY: promised by the caller.
        unsafe {
            let slice = std::ptr::slice_from_raw_parts_mut(ptr, count);
            drop(Box::from_raw(slice));
        }
    }
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_compute_message_age(
    now: u64,
    last: u64,
) -> NetTransportMessageAge {
    world::compute_net_transport_message_age(now, last)
}

/// # Safety
/// String pointers must be valid NUL-terminated C strings (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_is_version_or_mod_mismatch(
    session_required_version: i32,
    session_actual_version: i32,
    session_equal_mod_required: i32,
    session_mod: *const c_char,
    session_version_tag: *const c_char,
    req_required_version: i32,
    req_actual_version: i32,
    req_mod: *const c_char,
    req_version_tag: *const c_char,
) -> bool {
    let cstr = |p: *const c_char| -> &[u8] {
        if p.is_null() {
            &[]
        } else {
            // SAFETY: caller promises non-null pointers are NUL-terminated.
            unsafe { CStr::from_ptr(p) }.to_bytes()
        }
    };
    world::is_net_transport_create_player_version_or_mod_mismatch(
        session_required_version,
        session_actual_version,
        session_equal_mod_required,
        cstr(session_mod),
        cstr(session_version_tag),
        req_required_version,
        req_actual_version,
        cstr(req_mod),
        cstr(req_version_tag),
    )
}

/// # Safety
/// String pointers must be valid NUL-terminated C strings (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_evaluate_create_player(
    session_required_version: i32,
    session_actual_version: i32,
    session_equal_mod_required: i32,
    session_mod: *const c_char,
    session_version_tag: *const c_char,
    server_password: *const c_char,
    req_required_version: i32,
    req_actual_version: i32,
    req_mod: *const c_char,
    req_version_tag: *const c_char,
    req_password: *const c_char,
    req_password_cap: usize,
) -> i32 {
    let cstr = |p: *const c_char| -> &[u8] {
        if p.is_null() {
            &[]
        } else {
            // SAFETY: caller promises non-null pointers are NUL-terminated.
            unsafe { CStr::from_ptr(p) }.to_bytes()
        }
    };
    world::evaluate_net_transport_create_player_request(
        session_required_version,
        session_actual_version,
        session_equal_mod_required,
        cstr(session_mod),
        cstr(session_version_tag),
        cstr(server_password),
        req_required_version,
        req_actual_version,
        cstr(req_mod),
        cstr(req_version_tag),
        cstr(req_password),
        req_password_cap,
    )
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_is_session_full(max_players: i32, user_count: u32) -> bool {
    world::is_net_transport_session_full(max_players, user_count)
}

/// # Safety
/// Input pointers must be NUL-terminated (or null); `out` must be writable for `outsz` bytes.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_build_session_name_fallback(
    session_name_init: *const c_char,
    hostname: *const c_char,
    out: *mut c_char,
    outsz: usize,
) -> usize {
    if out.is_null() || outsz == 0 {
        return 0;
    }
    let cstr = |p: *const c_char| -> &[u8] {
        if p.is_null() {
            &[]
        } else {
            // SAFETY: caller promises non-null pointers are NUL-terminated.
            unsafe { CStr::from_ptr(p) }.to_bytes()
        }
    };
    // SAFETY: caller promises `out` holds `outsz` writable bytes.
    let dst = unsafe { std::slice::from_raw_parts_mut(out.cast::<u8>(), outsz) };
    world::build_net_transport_session_name_fallback(cstr(session_name_init), cstr(hostname), dst)
}

/// # Safety
/// All scalar and buffer pointers must be valid and writable for their specified lengths.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn poseidon_net_world_reset_session_packet(
    actual_version: *mut i32,
    required_version: *mut i32,
    game_state: *mut i32,
    max_players: *mut i32,
    num_players: *mut i32,
    password: *mut i16,
    port: *mut i16,
    equal_mod_required: *mut i16,
    name: *mut c_char,
    name_len: usize,
    mission: *mut c_char,
    mission_len: usize,
    mod_buf: *mut c_char,
    mod_len: usize,
    version_tag: *mut c_char,
    version_tag_len: usize,
) {
    if actual_version.is_null()
        || required_version.is_null()
        || game_state.is_null()
        || max_players.is_null()
        || num_players.is_null()
        || password.is_null()
        || port.is_null()
        || equal_mod_required.is_null()
    {
        return;
    }
    let slice_mut = |p: *mut c_char, len: usize| -> &mut [u8] {
        if p.is_null() || len == 0 {
            &mut []
        } else {
            // SAFETY: caller promises `p` holds `len` writable bytes.
            unsafe { std::slice::from_raw_parts_mut(p.cast::<u8>(), len) }
        }
    };
    // SAFETY: caller promises all scalar pointers are valid and writable.
    unsafe {
        world::reset_session_packet(
            &mut *actual_version,
            &mut *required_version,
            &mut *game_state,
            &mut *max_players,
            &mut *num_players,
            &mut *password,
            &mut *port,
            &mut *equal_mod_required,
            slice_mut(name, name_len),
            slice_mut(mission, mission_len),
            slice_mut(mod_buf, mod_len),
            slice_mut(version_tag, version_tag_len),
        );
    }
}

/// # Safety
/// All scalar and buffer pointers must be valid; input strings must be NUL-terminated (or null).
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn poseidon_net_world_init_session_packet(
    actual_version: *mut i32,
    required_version: *mut i32,
    game_state: *mut i32,
    max_players: *mut i32,
    num_players: *mut i32,
    password: *mut i16,
    port: *mut i16,
    equal_mod_required: *mut i16,
    name: *mut c_char,
    name_len: usize,
    mission: *mut c_char,
    mission_len: usize,
    mod_buf: *mut c_char,
    mod_len: usize,
    version_tag: *mut c_char,
    version_tag_len: usize,
    version_actual: i32,
    version_required: i32,
    eq_mod_req: bool,
    max_players_val: i32,
    password_protected: bool,
    session_port: u16,
    session_name: *const c_char,
    src_mod: *const c_char,
    src_version_tag: *const c_char,
) {
    if actual_version.is_null()
        || required_version.is_null()
        || game_state.is_null()
        || max_players.is_null()
        || num_players.is_null()
        || password.is_null()
        || port.is_null()
        || equal_mod_required.is_null()
    {
        return;
    }
    let slice_mut = |p: *mut c_char, len: usize| -> &mut [u8] {
        if p.is_null() || len == 0 {
            &mut []
        } else {
            // SAFETY: caller promises `p` holds `len` writable bytes.
            unsafe { std::slice::from_raw_parts_mut(p.cast::<u8>(), len) }
        }
    };
    let cstr = |p: *const c_char| -> &[u8] {
        if p.is_null() {
            &[]
        } else {
            // SAFETY: caller promises non-null pointers are NUL-terminated.
            unsafe { CStr::from_ptr(p) }.to_bytes()
        }
    };
    // SAFETY: caller promises all scalar pointers are valid and writable.
    unsafe {
        world::init_session_packet(
            &mut *actual_version,
            &mut *required_version,
            &mut *game_state,
            &mut *max_players,
            &mut *num_players,
            &mut *password,
            &mut *port,
            &mut *equal_mod_required,
            slice_mut(name, name_len),
            slice_mut(mission, mission_len),
            slice_mut(mod_buf, mod_len),
            slice_mut(version_tag, version_tag_len),
            version_actual,
            version_required,
            eq_mod_req,
            max_players_val,
            password_protected,
            session_port,
            cstr(session_name),
            cstr(src_mod),
            cstr(src_version_tag),
        );
    }
}

/// # Safety
/// `game_state` and `mission` must be writable; `mission_src` must be NUL-terminated (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_update_session_description(
    game_state: *mut i32,
    mission: *mut c_char,
    mission_len: usize,
    state: i32,
    mission_src: *const c_char,
) {
    if game_state.is_null() {
        return;
    }
    let dst = if mission.is_null() || mission_len == 0 {
        &mut []
    } else {
        // SAFETY: caller promises `mission` holds `mission_len` writable bytes.
        unsafe { std::slice::from_raw_parts_mut(mission.cast::<u8>(), mission_len) }
    };
    let src = if mission_src.is_null() {
        &[]
    } else {
        // SAFETY: caller promises non-null `mission_src` is NUL-terminated.
        unsafe { CStr::from_ptr(mission_src) }.to_bytes()
    };
    // SAFETY: caller promises `game_state` is valid and writable.
    unsafe {
        world::update_session_packet_description(&mut *game_state, dst, state, src);
    }
}

/// # Safety
/// `num_players` must be valid and writable (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_apply_session_player_delta(
    num_players: *mut i32,
    delta: i32,
) {
    if num_players.is_null() {
        return;
    }
    // SAFETY: caller promises `num_players` is valid and writable.
    unsafe {
        world::apply_session_player_delta(&mut *num_players, delta);
    }
}

/// # Safety
/// `out_bytes` must be writable for at least 8 bytes (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_build_terminate_packet(
    reason: u32,
    out_bytes: *mut u8,
) {
    if out_bytes.is_null() {
        return;
    }
    let pkt = world::build_terminate_session_packet(reason);
    // SAFETY: caller promises `out_bytes` holds at least 8 writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(pkt.as_ptr(), out_bytes, 8);
    }
}

/// # Safety
/// `data` must be readable for `length` bytes when non-null.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_parse_terminate_reason(
    data: *const u8,
    length: usize,
) -> u32 {
    if data.is_null() || length == 0 {
        return world::NTR_OTHER;
    }
    // SAFETY: caller promises `data` holds `length` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(data, length) };
    world::parse_terminate_reason(slice)
}

// --- NetTransportClientHandshake ---

#[no_mangle]
pub extern "C" fn poseidon_net_world_compute_handshake_timeout(now: u64) -> u64 {
    world::compute_net_transport_handshake_timeout(now)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_compute_handshake_next_retry(now: u64) -> u64 {
    world::compute_net_transport_handshake_next_retry(now)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_compute_handshake_elapsed_seconds(
    now: u64,
    timeout: u64,
) -> f64 {
    world::compute_net_transport_handshake_elapsed_seconds(now, timeout)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_should_continue_handshake_wait(
    ack_player: i32,
    now: u64,
    timeout: u64,
) -> bool {
    world::should_continue_net_transport_handshake_wait(ack_player, now, timeout)
}

/// # Safety
/// `ack_player` and `player_no` must be valid writable pointers (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_try_apply_ack_player(
    packet_result: i32,
    packet_player_no: i32,
    ack_player: *mut i32,
    player_no: *mut i32,
) -> bool {
    if ack_player.is_null() || player_no.is_null() {
        return false;
    }
    // SAFETY: caller promises both pointers are valid for read/write.
    unsafe {
        world::try_apply_net_transport_ack_player(
            packet_result,
            packet_player_no,
            &mut *ack_player,
            &mut *player_no,
        )
    }
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_resolve_handshake_result(ack_player: i32) -> i32 {
    world::resolve_net_transport_handshake_result(ack_player)
}

// --- NetTransportEnumRequest ---

/// # Safety
/// `out_ports` must be writable for `out_count` elements (`>= 15`) when non-null.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_build_enum_port_list(
    first_port: u16,
    out_ports: *mut u16,
    out_count: usize,
) -> usize {
    if out_ports.is_null() || out_count < world::NET_TRANSPORT_ENUM_PORTS_TO_TRY {
        return 0;
    }
    let ports = world::build_net_transport_enum_port_list(first_port);
    // SAFETY: caller promises `out_ports` holds at least `out_count` writable elements.
    unsafe {
        std::ptr::copy_nonoverlapping(ports.as_ptr(), out_ports, ports.len());
    }
    ports.len()
}

/// # Safety
/// `out_bytes` must be writable for at least 8 bytes (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_build_enum_request(magic_app: i32, out_bytes: *mut u8) {
    if out_bytes.is_null() {
        return;
    }
    let pkt = world::build_net_transport_enum_request(magic_app);
    // SAFETY: caller promises `out_bytes` holds at least 8 writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(pkt.as_ptr(), out_bytes, pkt.len());
    }
}

// --- NetTransportEnumResponse ---

/// # Safety
/// `session_bytes` must be readable and `out_bytes` writable for `SESSION_PACKET_SIZE` (434) bytes.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_build_enum_response(
    session_bytes: *const u8,
    magic: u32,
    request: u32,
    num_players: i32,
    out_bytes: *mut u8,
) {
    if session_bytes.is_null() || out_bytes.is_null() {
        return;
    }
    // SAFETY: caller promises both pointers hold `SESSION_PACKET_SIZE` bytes.
    let session = unsafe { &*(session_bytes.cast::<[u8; world::SESSION_PACKET_SIZE]>()) };
    let built = world::build_net_transport_enum_response(session, magic, request, num_players);
    // SAFETY: caller promises `out_bytes` holds `SESSION_PACKET_SIZE` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(built.as_ptr(), out_bytes, built.len());
    }
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_is_enum_response_size(length: usize) -> bool {
    world::is_net_transport_enum_response_size(length)
}

/// # Safety
/// When non-null, `data` must be readable for `length` bytes, `out_packet` writable for
/// `SESSION_PACKET_SIZE` (434) bytes, `out_mod` writable for `MOD_LENGTH` (80) bytes,
/// `out_version_tag` writable for `VERSION_TAG_LENGTH` (24) bytes, and `out_equal_mod_required`
/// writable for one `bool`.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_try_parse_enum_response(
    data: *const u8,
    length: usize,
    out_packet: *mut u8,
    out_mod: *mut c_char,
    out_version_tag: *mut c_char,
    out_equal_mod_required: *mut bool,
) -> bool {
    if data.is_null()
        || out_packet.is_null()
        || out_mod.is_null()
        || out_version_tag.is_null()
        || out_equal_mod_required.is_null()
    {
        return false;
    }
    // SAFETY: caller promises valid readable/writable buffers of the documented sizes.
    unsafe {
        let src = std::slice::from_raw_parts(data, length);
        let pkt = &mut *(out_packet.cast::<[u8; world::SESSION_PACKET_SIZE]>());
        let mod_buf = &mut *(out_mod.cast::<[u8; world::MOD_LENGTH]>());
        let vtag_buf = &mut *(out_version_tag.cast::<[u8; world::VERSION_TAG_LENGTH]>());
        world::try_parse_net_transport_enum_response(
            src,
            pkt,
            mod_buf,
            vtag_buf,
            &mut *out_equal_mod_required,
        )
    }
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_compute_enum_ping_ms(
    receive_time: u64,
    request_time: u64,
) -> u32 {
    world::compute_net_transport_enum_ping_ms(receive_time, request_time)
}

// --- NetTransportPlayerHandshake ---

/// # Safety
/// `out_bytes` must be writable for at least `ACK_PLAYER_PACKET_SIZE` (12) bytes (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_build_ack_player_packet(
    result: i32,
    player_no: i32,
    out_bytes: *mut u8,
) {
    if out_bytes.is_null() {
        return;
    }
    let pkt = world::build_ack_player_packet(result, player_no);
    // SAFETY: caller promises `out_bytes` holds at least 12 writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(pkt.as_ptr(), out_bytes, pkt.len());
    }
}

/// # Safety
/// `out_bytes` must be writable for at least `RECONNECT_PLAYER_PACKET_SIZE` (8) bytes (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_build_reconnect_player_packet(
    player_no: i32,
    out_bytes: *mut u8,
) {
    if out_bytes.is_null() {
        return;
    }
    let pkt = world::build_reconnect_player_packet(player_no);
    // SAFETY: caller promises `out_bytes` holds at least 8 writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(pkt.as_ptr(), out_bytes, pkt.len());
    }
}

/// # Safety
/// Input string pointers must be valid NUL-terminated C strings (or null).
/// `out_bytes` must be writable for at least `CREATE_PLAYER_PACKET_SIZE` (206) bytes (or null).
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn poseidon_net_world_build_create_player_packet(
    magic_application: i32,
    player_name: *const c_char,
    password: *const c_char,
    src_mod: *const c_char,
    src_version_tag: *const c_char,
    version_actual: i32,
    version_required: i32,
    bot_client: bool,
    unique_id: i32,
    out_bytes: *mut u8,
) {
    if out_bytes.is_null() {
        return;
    }
    let cstr = |p: *const c_char| -> &[u8] {
        if p.is_null() {
            &[]
        } else {
            // SAFETY: caller promises non-null pointers are NUL-terminated.
            unsafe { CStr::from_ptr(p) }.to_bytes()
        }
    };
    let pkt = world::build_create_player_packet(
        magic_application,
        cstr(player_name),
        cstr(password),
        cstr(src_mod),
        cstr(src_version_tag),
        version_actual,
        version_required,
        bot_client,
        unique_id,
    );
    // SAFETY: caller promises `out_bytes` holds at least 206 writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(pkt.as_ptr(), out_bytes, pkt.len());
    }
}

// --- NetTransportPlayerQueue ---

/// # Safety
/// `request_bytes` must be readable for `CREATE_PLAYER_PACKET_SIZE` (206) bytes.
/// Output scalar pointers must be writable. `out_name` must be writable for 56 bytes,
/// `out_mod` for 80 bytes, and `out_version_tag` for 24 bytes.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_build_create_player_info(
    player: i32,
    request_bytes: *const u8,
    out_player: *mut i32,
    out_bot_client: *mut bool,
    out_name: *mut c_char,
    out_mod: *mut c_char,
    out_version_tag: *mut c_char,
) {
    if request_bytes.is_null()
        || out_player.is_null()
        || out_bot_client.is_null()
        || out_name.is_null()
        || out_mod.is_null()
        || out_version_tag.is_null()
    {
        return;
    }
    // SAFETY: caller promises valid readable/writable buffers of the documented sizes.
    unsafe {
        let req = &*(request_bytes.cast::<[u8; world::CREATE_PLAYER_PACKET_SIZE]>());
        let name_buf = &mut *(out_name.cast::<[u8; world::CREATE_PLAYER_INFO_NAME_LENGTH]>());
        let mod_buf = &mut *(out_mod.cast::<[u8; world::MOD_LENGTH]>());
        let vtag_buf = &mut *(out_version_tag.cast::<[u8; world::VERSION_TAG_LENGTH]>());
        world::build_net_transport_create_player_info(
            player,
            req,
            &mut *out_player,
            &mut *out_bot_client,
            name_buf,
            mod_buf,
            vtag_buf,
        );
    }
}

/// # Safety
/// `request_name` and `info_name` must be valid NUL-terminated C strings (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_was_create_player_name_truncated(
    request_name: *const c_char,
    info_name: *const c_char,
) -> bool {
    let cstr = |p: *const c_char| -> &[u8] {
        if p.is_null() {
            &[]
        } else {
            // SAFETY: caller promises non-null pointers are NUL-terminated.
            unsafe { CStr::from_ptr(p) }.to_bytes()
        }
    };
    world::was_net_transport_create_player_name_truncated(cstr(request_name), cstr(info_name))
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_build_delete_player_info(player: i32) -> i32 {
    world::build_net_transport_delete_player_info(player)
}

// --- RateLimit::TokenBucket ---

/// # Safety
/// `bucket` must be valid for write (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_token_bucket_configure(
    bucket: *mut TokenBucket,
    rate: f64,
    burst_cap: f64,
) {
    if bucket.is_null() {
        return;
    }
    // SAFETY: caller promises `bucket` is valid for write.
    unsafe { (*bucket).configure(rate, burst_cap) };
}

/// # Safety
/// `bucket` must be valid for read/write (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_token_bucket_try_consume(
    bucket: *mut TokenBucket,
    now_ms: u32,
) -> bool {
    if bucket.is_null() {
        return false;
    }
    // SAFETY: caller promises `bucket` is valid for read/write.
    unsafe { (*bucket).try_consume(now_ms) }
}

// --- WireBounds ---

#[no_mangle]
pub extern "C" fn poseidon_net_world_wire_valid_count(count: i32, cap: i32) -> bool {
    world::wire_valid_count(count, cap)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_wire_valid_length(length: i32, cap: i32) -> bool {
    world::wire_valid_length(length, cap)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_wire_mul_fits_int(count: i32, elem_size: i32) -> bool {
    world::wire_mul_fits_int(count, elem_size)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_wire_range_in_bounds(
    offset: i32,
    span: i32,
    size: i32,
) -> bool {
    world::wire_range_in_bounds(offset, span, size)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_wire_trailing_element_count(
    payload_bytes: i32,
    header_bytes: i32,
    elem_bytes: i32,
) -> i32 {
    world::wire_trailing_element_count(payload_bytes, header_bytes, elem_bytes)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_wire_serial_within_span(
    serial: u32,
    lo: u32,
    hi: u32,
    span: i64,
) -> bool {
    world::wire_serial_within_span(serial, lo, hi, span)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_wire_decode_count_fits(
    count: i32,
    remaining_bytes: i32,
) -> bool {
    world::wire_decode_count_fits(count, remaining_bytes)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_wire_segment_in_bounds(
    tot_size: i32,
    tot_segments: i32,
    cur_segment: i32,
    offset: i32,
    data_size: i32,
) -> bool {
    world::wire_segment_in_bounds(tot_size, tot_segments, cur_segment, offset, data_size)
}

/// # Safety
/// `s` must be a valid NUL-terminated C string (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_wire_valid_identifier(
    s: *const c_char,
    max_len: i32,
) -> bool {
    if s.is_null() {
        return false;
    }
    // SAFETY: caller promises `s` is NUL-terminated.
    let bytes = unsafe { CStr::from_ptr(s) }.to_bytes();
    world::wire_valid_identifier(bytes, max_len)
}

// --- NetTransportSessionCatalog ---

/// # Safety
/// `ips` and `ports` must each be readable for `count` elements when `count > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_session_catalog_find_by_endpoint(
    ips: *const u32,
    ports: *const u16,
    count: usize,
    ip: u32,
    port: u16,
) -> i32 {
    if ips.is_null() || ports.is_null() || count == 0 {
        return -1;
    }
    // SAFETY: caller promises both slices hold `count` readable elements.
    let (ip_slice, port_slice) = unsafe {
        (std::slice::from_raw_parts(ips, count), std::slice::from_raw_parts(ports, count))
    };
    world::session_catalog_find_by_endpoint(ip_slice, port_slice, ip, port)
}

/// # Safety
/// `ips`, `ports`, and `last_times` must each be readable for `count` elements when `count > 0` (or null).
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn poseidon_net_world_session_catalog_has_recent_port_candidate(
    ips: *const u32,
    ports: *const u16,
    last_times: *const u32,
    count: usize,
    ip: u32,
    port: u16,
    port_interval: u16,
    ports_to_try: i32,
    now_seconds: u32,
    min_retry_seconds: u32,
) -> bool {
    if ips.is_null() || ports.is_null() || last_times.is_null() || count == 0 {
        return false;
    }
    // SAFETY: caller promises all three slices hold `count` readable elements.
    let (ip_slice, port_slice, time_slice) = unsafe {
        (
            std::slice::from_raw_parts(ips, count),
            std::slice::from_raw_parts(ports, count),
            std::slice::from_raw_parts(last_times, count),
        )
    };
    world::session_catalog_has_recent_port_candidate(
        ip_slice,
        port_slice,
        time_slice,
        ip,
        port,
        port_interval,
        ports_to_try,
        now_seconds,
        min_retry_seconds,
    )
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_session_catalog_is_expired(
    last_time: u32,
    now_seconds: u32,
    max_age_seconds: u32,
) -> bool {
    world::session_catalog_is_expired(last_time, now_seconds, max_age_seconds)
}

#[no_mangle]
pub extern "C" fn poseidon_net_world_session_catalog_update_ping_ema(
    old_ping: u32,
    new_ping: u32,
) -> u32 {
    world::session_catalog_update_ping_ema(old_ping, new_ping)
}

// --- NetTransportAddress ---

/// Decodes `address` into `(ip, port)` matching `DecodeNetTransportUrlAddress`.
/// Copies the NUL-terminated IP prefix into `out_ip` (up to `out_ip_cap - 1` bytes)
/// and returns the full untruncated IP length.
///
/// # Safety
/// `address` must be a valid NUL-terminated C string (or null). `out_ip` must be
/// writable for `out_ip_cap` bytes when non-null. `out_port` must be writable when non-null.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_decode_url_address(
    address: *const c_char,
    default_port: i32,
    out_ip: *mut c_char,
    out_ip_cap: usize,
    out_port: *mut i32,
) -> usize {
    let addr = if address.is_null() {
        &[][..]
    } else {
        // SAFETY: caller promises `address` is NUL-terminated.
        unsafe { CStr::from_ptr(address) }.to_bytes()
    };
    let (ip, port) = world::decode_net_transport_url_address(addr, default_port);
    if !out_port.is_null() {
        // SAFETY: caller promises `out_port` is writable when non-null.
        unsafe { *out_port = port };
    }
    if !out_ip.is_null() && out_ip_cap > 0 {
        let n = ip.len().min(out_ip_cap - 1);
        // SAFETY: caller promises `out_ip` holds `out_ip_cap` writable bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(ip.as_ptr(), out_ip.cast::<u8>(), n);
            *out_ip.add(n) = 0;
        }
    }
    ip.len()
}

/// Formats `"127.0.0.1:<port>"` into `out` with safe truncation and NUL termination.
///
/// # Safety
/// `out` must be writable for `outsz` bytes when non-null.
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_format_default_loopback_address(
    port: i32,
    out: *mut c_char,
    outsz: usize,
) -> usize {
    if out.is_null() || outsz == 0 {
        return 0;
    }
    // SAFETY: caller promises `out` holds `outsz` writable bytes.
    let dst = unsafe { std::slice::from_raw_parts_mut(out.cast::<u8>(), outsz) };
    world::format_default_loopback_address(port, dst)
}

// --- NetTransportClientSession ---

#[no_mangle]
pub extern "C" fn poseidon_net_world_read_client_last_msg_age_reported(
    now: u64,
    last_msg_reported: u64,
) -> f32 {
    world::read_net_transport_client_last_msg_age_reported(now, last_msg_reported)
}

/// # Safety
/// `session_terminated` and `why_terminated` must be valid writable pointers (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_update_client_dropped_state(
    am_i_bot: bool,
    channel_dropped: bool,
    session_terminated: *mut bool,
    why_terminated: *mut i32,
    ntr_timeout: i32,
) -> bool {
    if session_terminated.is_null() || why_terminated.is_null() {
        return false;
    }
    // SAFETY: caller promises both pointers are valid for read/write.
    unsafe {
        world::update_net_transport_client_dropped_state(
            am_i_bot,
            channel_dropped,
            &mut *session_terminated,
            &mut *why_terminated,
            ntr_timeout,
        )
    }
}

/// # Safety
/// `session_terminated` and `why_terminated` must be valid writable pointers (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_read_client_session_terminated(
    has_channel: bool,
    am_i_bot: bool,
    channel_dropped: bool,
    session_terminated: *mut bool,
    why_terminated: *mut i32,
    ntr_timeout: i32,
) -> bool {
    if !has_channel {
        return true;
    }
    if session_terminated.is_null() || why_terminated.is_null() {
        return false;
    }
    // SAFETY: caller promises both pointers are valid for read/write.
    unsafe {
        world::read_net_transport_client_session_terminated(
            has_channel,
            am_i_bot,
            channel_dropped,
            &mut *session_terminated,
            &mut *why_terminated,
            ntr_timeout,
        )
    }
}

// --- NetTransportPlayerQueuePolicy ---

/// # Safety
/// `player_ids` must be readable for `count` elements when `count > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn poseidon_net_world_find_pending_create_player(
    player_ids: *const i32,
    count: usize,
    target_player: i32,
) -> i32 {
    if player_ids.is_null() || count == 0 {
        return -1;
    }
    // SAFETY: caller promises `player_ids` holds `count` readable elements.
    let slice = unsafe { std::slice::from_raw_parts(player_ids, count) };
    world::find_net_transport_pending_create_player(slice, target_player)
}

// --- HttpTestRewrite ---

/// # Safety
/// `source` must be readable for `source_len` bytes when `source_len > 0` (or null).
/// `target` must be readable for `target_len` bytes when `target_len > 0` (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_net_http_test_rewrite_valid(
    source: *const c_char,
    source_len: usize,
    target: *const c_char,
    target_len: usize,
) -> bool {
    let src = if source.is_null() || source_len == 0 {
        &[][..]
    } else {
        // SAFETY: caller promises `source` holds `source_len` readable bytes.
        unsafe { std::slice::from_raw_parts(source.cast::<u8>(), source_len) }
    };
    let dst = if target.is_null() || target_len == 0 {
        &[][..]
    } else {
        // SAFETY: caller promises `target` holds `target_len` readable bytes.
        unsafe { std::slice::from_raw_parts(target.cast::<u8>(), target_len) }
    };
    world::is_http_test_rewrite_valid(src, dst)
}

// --- NetTransportClientControlMessage ---

/// # Safety
/// `data` must be readable for `length` bytes when non-null.
/// `ack_player`, `player_no`, `session_terminated`, and `why_session_terminated`
/// must be valid writable pointers (or null).
#[no_mangle]
pub unsafe extern "C" fn prs_net_try_handle_client_control_message(
    magic: u32,
    data: *const u8,
    length: usize,
    ack_player: *mut i32,
    player_no: *mut i32,
    session_terminated: *mut bool,
    why_session_terminated: *mut i32,
) -> bool {
    if ack_player.is_null()
        || player_no.is_null()
        || session_terminated.is_null()
        || why_session_terminated.is_null()
    {
        return false;
    }
    let slice = if data.is_null() || length == 0 {
        &[]
    } else {
        // SAFETY: caller promises `data` holds `length` readable bytes.
        unsafe { std::slice::from_raw_parts(data, length) }
    };
    // SAFETY: caller promises all four output pointers are valid for read/write.
    unsafe {
        world::try_handle_net_transport_client_control_message(
            magic,
            slice,
            &mut *ack_player,
            &mut *player_no,
            &mut *session_terminated,
            &mut *why_session_terminated,
        )
    }
}

// --- NetTransportPlayerAckResponse ---

#[no_mangle]
pub extern "C" fn prs_net_build_player_ack_response_meta(
    success: bool,
    msg_magic_flag: u16,
    msg_vim_flag: u16,
    msg_from_bcast_flag: u16,
) -> world::PlayerAckResponseMeta {
    world::build_player_ack_response_meta(
        success,
        msg_magic_flag,
        msg_vim_flag,
        msg_from_bcast_flag,
    )
}

// --- NetTransportChannelInfo ---

#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn prs_net_convert_channel_metrics(
    latency_avg_us: u32,
    latency_act_us: u32,
    latency_min_us: u32,
    grow_mode: i32,
    grow_mode_ping: i32,
    grow_mode_lost: i32,
    revisited_ave_age: u32,
    revisited_max_age: u32,
) -> world::ChannelMetricsConverted {
    world::convert_channel_metrics(
        latency_avg_us,
        latency_act_us,
        latency_min_us,
        grow_mode,
        grow_mode_ping,
        grow_mode_lost,
        revisited_ave_age,
        revisited_max_age,
    )
}

// --- NetTransportMessageSend ---

pub type PoseidonNetSendChunkFn =
    Option<unsafe extern "C" fn(ctx: *mut c_void, packet_size: i32, packet_flags: u16) -> bool>;

#[no_mangle]
pub extern "C" fn prs_net_transport_guaranteed_message_flags(urgent: bool) -> u16 {
    world::build_net_transport_guaranteed_message_flags(urgent)
}

#[no_mangle]
pub extern "C" fn prs_net_transport_broadcast_message_flags(guaranteed: bool, urgent: bool) -> u16 {
    world::build_net_transport_broadcast_message_flags(guaranteed, urgent)
}

#[no_mangle]
pub extern "C" fn prs_net_transport_max_guaranteed_payload(max_message: i32) -> i32 {
    world::net_transport_max_guaranteed_payload(max_message)
}

/// # Safety
/// `send_chunk` must be safe to call with `ctx`.
#[no_mangle]
pub unsafe extern "C" fn prs_net_transport_message_fragments(
    buffer_size: i32,
    max_message: i32,
    base_flags: u16,
    send_chunk: PoseidonNetSendChunkFn,
    ctx: *mut c_void,
) -> bool {
    let Some(cb) = send_chunk else {
        return false;
    };
    world::send_net_transport_message_fragments(
        buffer_size,
        max_message,
        base_flags,
        |packet_size, packet_flags| {
            // SAFETY: caller vouches for `cb` and `ctx`.
            unsafe { cb(ctx, packet_size, packet_flags) }
        },
    )
}

// --- NetTransportFragmentQueue ---

#[no_mangle]
pub extern "C" fn prs_net_transport_classify_fragment_action(flags: u32) -> u8 {
    world::classify_net_transport_fragment_action(flags) as u8
}

// --- NetTransportPlayerAllocation ---

#[no_mangle]
pub extern "C" fn prs_net_transport_create_player_slot_end(
    unique_id: i32,
    unique_to_try: i32,
) -> i32 {
    world::net_transport_create_player_slot_end(unique_id, unique_to_try)
}

#[no_mangle]
pub extern "C" fn prs_net_transport_evaluate_create_player_slot(
    player: i32,
    player_end: i32,
    max_players: i32,
    user_count: u32,
) -> i32 {
    world::evaluate_net_transport_create_player_slot(player, player_end, max_players, user_count)
}

// --- NetTransportPlayerMonitor ---

#[no_mangle]
pub extern "C" fn prs_net_transport_should_destroy_dropped_player(
    player: i32,
    bot_id: i32,
    dropped: bool,
) -> bool {
    world::should_net_transport_destroy_dropped_player(player, bot_id, dropped)
}
