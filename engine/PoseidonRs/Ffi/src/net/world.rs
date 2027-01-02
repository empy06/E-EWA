//! C interface to `poseidon_net::world`; declared in `include/PoseidonRs/NetWorld.h`.

use std::ffi::{c_char, CStr};

use poseidon_net::world::{
    self, MinMaxAvg, NetTransportMessageAge, RemoteExecTargetSelector,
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
