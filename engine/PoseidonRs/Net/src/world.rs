//! World networking leaf math:
//! - `NetworkObject::CalculateErrorCoef` (`engine/Poseidon/Network/Network.cpp`)
//! - `CalculateMinMaxAvg` (`engine/Poseidon/Network/NetworkServerSimulate.cpp`,
//!   `engine/Poseidon/Network/NetworkImplServer.hpp`)
//! - `NetworkFileTransfer` segment math (`engine/Poseidon/Network/NetworkFileTransfer.hpp`)
//! - `RemoteExecTargetSelector` binary codec (`engine/Poseidon/Network/NetworkScriptValueCodec.cpp`)
//! - `ComputeNetTransportMessageAge` (`engine/Poseidon/Network/NetTransportMessageAge.hpp`)
//! - `NetTransportPlayerValidationPolicy` (`engine/Poseidon/Network/NetTransportPlayerValidationPolicy.hpp`)
//! - `NetTransportSessionPolicy` (`engine/Poseidon/Network/NetTransportSessionPolicy.cpp`)
//! - `NetTransportSessionPacketState` (`engine/Poseidon/Network/NetTransportSessionPacketState.cpp`)
//! - `NetTransportTermination` (`engine/Poseidon/Network/NetTransportTermination.cpp`)
//! - `NetTransportClientHandshake` (`engine/Poseidon/Network/NetTransportClientHandshake.cpp`)
//! - `NetTransportEnumRequest` (`engine/Poseidon/Network/NetTransportEnumRequest.cpp`)
//! - `NetTransportEnumResponse` (`engine/Poseidon/Network/NetTransportEnumResponse.cpp`)
//! - `NetTransportPlayerHandshake` (`engine/Poseidon/Network/NetTransportPlayerHandshake.cpp`)
//! - `NetTransportPlayerQueue` (`engine/Poseidon/Network/NetTransportPlayerQueue.cpp`)
//! - `RateLimit::TokenBucket` (`engine/Poseidon/Network/RateLimit.hpp`)
//! - `WireBounds` (`engine/Poseidon/Network/WireBounds.hpp`)
//! - `NetTransportSessionCatalog` (`engine/Poseidon/Network/NetTransportSessionCatalog.cpp`)

/// `NetworkFileTransferSegmentSize` (`NetworkFileTransfer.hpp`).
pub const NETWORK_FILE_TRANSFER_SEGMENT_SIZE: i32 = 1024;

/// `kMaxRemoteExecTargetArrayCount` (`NetworkScriptValueCodec.cpp`).
pub const MAX_REMOTE_EXEC_TARGET_ARRAY_COUNT: usize = 256;

/// `kMaxRemoteExecTargetArrayDepth` (`NetworkScriptValueCodec.cpp`).
pub const MAX_REMOTE_EXEC_TARGET_ARRAY_DEPTH: usize = 16;

/// `NetworkObject::CalculateErrorCoef`.
///
/// Matches C++ `Vector3P::Distance2` / `SquareSizeInline()` evaluation order:
/// `dx * dx + dy * dy + dz * dz`.
pub fn calculate_error_coef(pos: [f32; 3], cam_pos: [f32; 3]) -> f32 {
    if cam_pos[0] == -f32::MAX {
        return 1.0_f32;
    }

    let dx = pos[0] - cam_pos[0];
    let dy = pos[1] - cam_pos[1];
    let dz = pos[2] - cam_pos[2];
    let dist2 = dx * dx + dy * dy + dz * dz;
    let limit = 20.0_f32;
    let limit2 = limit * limit;
    if dist2 <= limit2 {
        1.0_f32
    } else {
        limit2 / dist2
    }
}

/// `CalculateMinMaxAvg` (`NetworkImplServer.hpp`, `NetworkServerSimulate.cpp`).
///
/// Matches C++ `Reset()` verbatim: `min = FLT_MAX` (`f32::MAX`) and
/// `max = FLT_MIN` (`f32::MIN_POSITIVE`, NOT `-f32::MAX`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinMaxAvg {
    pub min: f32,
    pub max: f32,
    pub sum: f32,
    pub weight: f32,
}

impl Default for MinMaxAvg {
    fn default() -> Self {
        Self::new()
    }
}

impl MinMaxAvg {
    pub fn new() -> Self {
        Self { min: f32::MAX, max: f32::MIN_POSITIVE, sum: 0.0_f32, weight: 0.0_f32 }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn sample(&mut self, value: f32, weight: f32) {
        if value < self.min {
            self.min = value;
        }
        if value > self.max {
            self.max = value;
        }
        self.sum += value * weight;
        self.weight += weight;
    }

    pub fn get_min(&self) -> f32 {
        if self.weight > 0.0_f32 {
            self.min
        } else {
            0.0_f32
        }
    }

    pub fn get_max(&self) -> f32 {
        if self.weight > 0.0_f32 {
            self.max
        } else {
            0.0_f32
        }
    }

    pub fn get_avg(&self) -> f32 {
        if self.weight > 0.0_f32 {
            self.sum / self.weight
        } else {
            0.0_f32
        }
    }
}

/// `GetNetworkFileTransferSegmentCount` (`NetworkFileTransfer.hpp`).
///
/// Returns `0` when `total_size <= 0 || max_segment_size <= 0`.
pub fn file_transfer_segment_count(total_size: i32, max_segment_size: i32) -> i32 {
    if total_size <= 0 || max_segment_size <= 0 {
        return 0;
    }
    total_size.wrapping_add(max_segment_size).wrapping_sub(1) / max_segment_size
}

/// `ApplyReceivedNetworkFileTransferSegment` (`NetworkFileTransfer.hpp`).
///
/// Marks a segment received once, accumulating `received_bytes` and decrementing
/// `remaining_segments`. Returns `true` when `remaining_segments <= 0`.
pub fn apply_received_file_transfer_segment(
    segment_received: &mut bool,
    segment_size: i32,
    received_bytes: &mut i32,
    remaining_segments: &mut i32,
) -> bool {
    if !*segment_received {
        *segment_received = true;
        *received_bytes = received_bytes.wrapping_add(segment_size);
        *remaining_segments = remaining_segments.wrapping_sub(1);
    }
    *remaining_segments <= 0
}

/// `RemoteExecTargetSelector` (`NetworkScriptValueCodec.hpp`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteExecTargetSelector {
    Scalar(i32),
    Object { creator: i32, id: i32 },
    Group { creator: i32, id: i32 },
    Array(Vec<RemoteExecTargetSelector>),
}

/// Encodes a `RemoteExecTargetSelector` to the little-endian wire format used by
/// `SerializeRemoteExecTargetSelector`.
pub fn encode_remote_exec_target_selector(selector: &RemoteExecTargetSelector) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    encode_selector_inner(&mut out, selector, 0).then_some(out)
}

fn encode_selector_inner(
    out: &mut Vec<u8>,
    selector: &RemoteExecTargetSelector,
    depth: usize,
) -> bool {
    if depth > MAX_REMOTE_EXEC_TARGET_ARRAY_DEPTH {
        return false;
    }

    match selector {
        RemoteExecTargetSelector::Scalar(scalar) => {
            out.extend_from_slice(&0_i32.to_le_bytes());
            out.extend_from_slice(&scalar.to_le_bytes());
            true
        }
        RemoteExecTargetSelector::Object { creator, id } => {
            out.extend_from_slice(&1_i32.to_le_bytes());
            out.extend_from_slice(&creator.to_le_bytes());
            out.extend_from_slice(&id.to_le_bytes());
            true
        }
        RemoteExecTargetSelector::Group { creator, id } => {
            out.extend_from_slice(&2_i32.to_le_bytes());
            out.extend_from_slice(&creator.to_le_bytes());
            out.extend_from_slice(&id.to_le_bytes());
            true
        }
        RemoteExecTargetSelector::Array(items) => {
            let count = items.len();
            if count > MAX_REMOTE_EXEC_TARGET_ARRAY_COUNT {
                return false;
            }
            out.extend_from_slice(&3_i32.to_le_bytes());
            out.extend_from_slice(&(count as i32).to_le_bytes());
            for item in items {
                if !encode_selector_inner(out, item, depth + 1) {
                    return false;
                }
            }
            true
        }
    }
}

/// Decodes one `RemoteExecTargetSelector` from the little-endian wire format used by
/// `DeserializeRemoteExecTargetSelector`.
///
/// Trailing bytes after the first complete selector are ignored, matching C++.
pub fn decode_remote_exec_target_selector(bytes: &[u8]) -> Option<RemoteExecTargetSelector> {
    let mut pos = 0;
    decode_selector_inner(bytes, &mut pos, 0)
}

fn read_i32_le(bytes: &[u8], pos: &mut usize) -> Option<i32> {
    let end = pos.checked_add(4)?;
    let slice = bytes.get(*pos..end)?;
    *pos = end;
    Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn decode_selector_inner(
    bytes: &[u8],
    pos: &mut usize,
    depth: usize,
) -> Option<RemoteExecTargetSelector> {
    if depth > MAX_REMOTE_EXEC_TARGET_ARRAY_DEPTH {
        return None;
    }

    let kind = read_i32_le(bytes, pos)?;
    match kind {
        0 => {
            let scalar = read_i32_le(bytes, pos)?;
            Some(RemoteExecTargetSelector::Scalar(scalar))
        }
        1 => {
            let creator = read_i32_le(bytes, pos)?;
            let id = read_i32_le(bytes, pos)?;
            Some(RemoteExecTargetSelector::Object { creator, id })
        }
        2 => {
            let creator = read_i32_le(bytes, pos)?;
            let id = read_i32_le(bytes, pos)?;
            Some(RemoteExecTargetSelector::Group { creator, id })
        }
        3 => {
            let count = read_i32_le(bytes, pos)?;
            if count < 0 || (count as usize) > MAX_REMOTE_EXEC_TARGET_ARRAY_COUNT {
                return None;
            }
            let count_usize = count as usize;
            let mut items = Vec::with_capacity(count_usize.min(64));
            for _ in 0..count_usize {
                items.push(decode_selector_inner(bytes, pos, depth + 1)?);
            }
            Some(RemoteExecTargetSelector::Array(items))
        }
        _ => None,
    }
}

/// Result of `ComputeNetTransportMessageAge` (`NetTransportMessageAge.hpp`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NetTransportMessageAge {
    pub age_sec: f32,
    pub is_negative: bool,
    pub is_overflow: bool,
}

/// Mirrors `ComputeNetTransportMessageAge` (`NetTransportMessageAge.hpp`).
pub fn compute_net_transport_message_age(now: u64, last: u64) -> NetTransportMessageAge {
    if now < last {
        return NetTransportMessageAge { age_sec: 0.0_f32, is_negative: true, is_overflow: false };
    }
    let delta = now - last;
    let is_overflow = delta > 200_000_000;
    let age_sec = 1.0e-6_f32 * ((delta as u32) as f32);
    NetTransportMessageAge { age_sec, is_negative: false, is_overflow }
}

/// `ConnectResult` values from `NetTransport.hpp`.
pub const CONNECT_RESULT_NONE: i32 = -1;
pub const CONNECT_RESULT_OK: i32 = 0;
pub const CONNECT_RESULT_PASSWORD: i32 = 1;
pub const CONNECT_RESULT_VERSION: i32 = 2;
pub const CONNECT_RESULT_ERROR: i32 = 3;
pub const CONNECT_RESULT_SESSION_FULL: i32 = 4;

#[inline]
fn c_bytes(s: &[u8]) -> &[u8] {
    match s.iter().position(|&b| b == 0) {
        Some(pos) => &s[..pos],
        None => s,
    }
}

/// ASCII case-insensitive C-string comparison (matches `stricmp` for ASCII).
fn ascii_stricmp(a: &[u8], b: &[u8]) -> i32 {
    let a = c_bytes(a);
    let b = c_bytes(b);
    let min_len = a.len().min(b.len());
    for i in 0..min_len {
        let ca = a[i].to_ascii_lowercase();
        let cb = b[i].to_ascii_lowercase();
        if ca != cb {
            return (ca as i32) - (cb as i32);
        }
    }
    let ca = a.get(min_len).copied().unwrap_or(0).to_ascii_lowercase();
    let cb = b.get(min_len).copied().unwrap_or(0).to_ascii_lowercase();
    (ca as i32) - (cb as i32)
}

/// Bounded C-string comparison matching `std::strncmp(a, b, max_len)`.
fn bounded_strncmp(a: &[u8], b: &[u8], max_len: usize) -> i32 {
    for i in 0..max_len {
        let ca = a.get(i).copied().unwrap_or(0);
        let cb = b.get(i).copied().unwrap_or(0);
        if ca != cb {
            return (ca as i32) - (cb as i32);
        }
        if ca == 0 {
            return 0;
        }
    }
    0
}

/// Mirrors `IsNetTransportCreatePlayerVersionOrModMismatchPolicy`.
#[allow(clippy::too_many_arguments)]
pub fn is_net_transport_create_player_version_or_mod_mismatch(
    session_required_version: i32,
    session_actual_version: i32,
    session_equal_mod_required: i32,
    session_mod: &[u8],
    session_version_tag: &[u8],
    req_required_version: i32,
    req_actual_version: i32,
    req_mod: &[u8],
    req_version_tag: &[u8],
) -> bool {
    req_actual_version < session_required_version
        || session_actual_version < req_required_version
        || ((session_equal_mod_required & 1) != 0 && ascii_stricmp(session_mod, req_mod) != 0)
        || ascii_stricmp(session_version_tag, req_version_tag) != 0
}

/// Mirrors `EvaluateNetTransportCreatePlayerRequest`.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_net_transport_create_player_request(
    session_required_version: i32,
    session_actual_version: i32,
    session_equal_mod_required: i32,
    session_mod: &[u8],
    session_version_tag: &[u8],
    server_password: &[u8],
    req_required_version: i32,
    req_actual_version: i32,
    req_mod: &[u8],
    req_version_tag: &[u8],
    req_password: &[u8],
    req_password_cap: usize,
) -> i32 {
    if is_net_transport_create_player_version_or_mod_mismatch(
        session_required_version,
        session_actual_version,
        session_equal_mod_required,
        session_mod,
        session_version_tag,
        req_required_version,
        req_actual_version,
        req_mod,
        req_version_tag,
    ) {
        return CONNECT_RESULT_VERSION;
    }

    if bounded_strncmp(req_password, server_password, req_password_cap) != 0 {
        return CONNECT_RESULT_PASSWORD;
    }

    CONNECT_RESULT_OK
}

/// Mirrors `IsNetTransportSessionFull` (`NetTransportSessionPolicy.cpp`).
#[inline]
pub fn is_net_transport_session_full(max_players: i32, user_count: u32) -> bool {
    max_players > 0 && user_count.wrapping_add(2) > max_players as u32
}

/// Mirrors the non-`snprintf` fallback/truncation branches of
/// `BuildNetTransportSessionName` (`NetTransportSessionPolicy.cpp`):
/// - If `hostname` is non-empty, copies `hostname` truncated to `out.len() - 1`.
/// - Otherwise copies `session_name_init` truncated to `out.len() - 1`.
///
/// The `(hostname non-empty && player_name non-empty)` branch uses an arbitrary
/// C `snprintf` format string and intentionally remains in C++.
pub fn build_net_transport_session_name_fallback(
    session_name_init: &[u8],
    hostname: &[u8],
    out: &mut [u8],
) -> usize {
    if out.is_empty() {
        return 0;
    }
    let host = c_bytes(hostname);
    let src = if !host.is_empty() { host } else { c_bytes(session_name_init) };
    let n = src.len().min(out.len() - 1);
    out[..n].copy_from_slice(&src[..n]);
    out[n] = 0;
    n
}

/// `MAGIC_TERMINATE_SESSION` (`NetTransportProtocol.hpp`).
pub const MAGIC_TERMINATE_SESSION: u32 = 0x7778_14a1;

/// `LEN_SESSION_NAME` (`NetTransportProtocol.hpp`).
pub const LEN_SESSION_NAME: usize = 256;

/// `LEN_MISSION_NAME` (`NetTransportProtocol.hpp`).
pub const LEN_MISSION_NAME: usize = 40;

/// `MOD_LENGTH` (`NetTransport.hpp`).
pub const MOD_LENGTH: usize = 80;

/// `VERSION_TAG_LENGTH` (`NetTransport.hpp`).
pub const VERSION_TAG_LENGTH: usize = 24;

/// `NetTerminationReason` values (`NetTransport.hpp`).
pub const NTR_TIMEOUT: u32 = 0;
pub const NTR_DISCONNECTED: u32 = 1;
pub const NTR_KICKED: u32 = 2;
pub const NTR_BANNED: u32 = 3;
pub const NTR_MISSING_ADDON: u32 = 4;
pub const NTR_VERSION: u32 = 5;
pub const NTR_OTHER: u32 = 6;

/// Copies up to `dst.len()` bytes stopping at the first NUL byte, zero-pads the
/// remainder (matching `strncpy`), and forces the final byte to NUL.
fn strncpy_zero_terminated(dst: &mut [u8], src: &[u8]) {
    if dst.is_empty() {
        return;
    }
    let src = c_bytes(src);
    let n = src.len().min(dst.len());
    dst[..n].copy_from_slice(&src[..n]);
    for b in &mut dst[n..] {
        *b = 0;
    }
    dst[dst.len() - 1] = 0;
}

/// Mirrors `ResetNetTransportSessionPacket` (`NetTransportSessionPacketState.cpp`).
#[allow(clippy::too_many_arguments)]
pub fn reset_session_packet(
    actual_version: &mut i32,
    required_version: &mut i32,
    game_state: &mut i32,
    max_players: &mut i32,
    num_players: &mut i32,
    password: &mut i16,
    port: &mut i16,
    equal_mod_required: &mut i16,
    name: &mut [u8],
    mission: &mut [u8],
    mod_buf: &mut [u8],
    version_tag: &mut [u8],
) {
    *actual_version = 0;
    *required_version = 0;
    *game_state = 0;
    *max_players = 0;
    *num_players = 0;
    *password = 0;
    *port = 0;
    *equal_mod_required = 0;
    if let Some(first) = name.first_mut() {
        *first = 0;
    }
    if let Some(first) = mission.first_mut() {
        *first = 0;
    }
    if let Some(first) = mod_buf.first_mut() {
        *first = 0;
    }
    if let Some(first) = version_tag.first_mut() {
        *first = 0;
    }
}

/// Mirrors `InitializeNetTransportSessionPacket` (`NetTransportSessionPacketState.cpp`).
#[allow(clippy::too_many_arguments)]
pub fn init_session_packet(
    actual_version: &mut i32,
    required_version: &mut i32,
    game_state: &mut i32,
    max_players: &mut i32,
    num_players: &mut i32,
    password: &mut i16,
    port: &mut i16,
    equal_mod_required: &mut i16,
    name: &mut [u8],
    mission: &mut [u8],
    mod_buf: &mut [u8],
    version_tag: &mut [u8],
    version_actual: i32,
    version_required: i32,
    eq_mod_req: bool,
    max_players_val: i32,
    password_protected: bool,
    session_port: u16,
    session_name: &[u8],
    src_mod: &[u8],
    src_version_tag: &[u8],
) {
    *actual_version = version_actual;
    *required_version = version_required;
    *equal_mod_required = i16::from(eq_mod_req);
    *max_players = max_players_val;
    *num_players = 0;
    *password = i16::from(password_protected);
    *port = session_port as i16;
    strncpy_zero_terminated(name, session_name);
    strncpy_zero_terminated(mod_buf, src_mod);
    strncpy_zero_terminated(version_tag, src_version_tag);
    if let Some(first) = mission.first_mut() {
        *first = 0;
    }
    *game_state = 0;
}

/// Mirrors `UpdateNetTransportSessionPacketDescription` (`NetTransportSessionPacketState.cpp`).
pub fn update_session_packet_description(
    game_state: &mut i32,
    mission: &mut [u8],
    state: i32,
    mission_src: &[u8],
) {
    *game_state = state;
    strncpy_zero_terminated(mission, mission_src);
}

/// Mirrors `ApplyNetTransportSessionPlayerDelta` (`NetTransportSessionPacketState.cpp`).
pub fn apply_session_player_delta(num_players: &mut i32, delta: i32) {
    *num_players = num_players.wrapping_add(delta);
    if *num_players < 0 {
        *num_players = 0;
    }
}

/// Mirrors `BuildNetTransportTerminateSessionPacket` (`NetTransportTermination.cpp`).
///
/// Layout matches `#pragma pack(push, 1) struct TerminateSessionPacket { u32 magic; u32 reason; }`.
pub fn build_terminate_session_packet(reason: u32) -> [u8; 8] {
    let mut out = [0u8; 8];
    out[0..4].copy_from_slice(&MAGIC_TERMINATE_SESSION.to_le_bytes());
    out[4..8].copy_from_slice(&reason.to_le_bytes());
    out
}

/// Mirrors `ParseNetTransportTerminateReason` (`NetTransportTermination.cpp`).
pub fn parse_terminate_reason(data: &[u8]) -> u32 {
    if data.len() < 8 {
        return NTR_OTHER;
    }
    u32::from_le_bytes([data[4], data[5], data[6], data[7]])
}

// --- NetTransportClientHandshake ---

/// `NetTransportAckPlayerTimeoutMs` (`NetTransportClientHandshake.hpp`).
pub const NET_TRANSPORT_ACK_PLAYER_TIMEOUT_MS: u32 = 8000;

/// `NetTransportCreatePlayerResendMs` (`NetTransportClientHandshake.hpp`).
pub const NET_TRANSPORT_CREATE_PLAYER_RESEND_MS: u32 = 2000;

/// `NetTransportHandshakePollWaitMs` (`NetTransportClientHandshake.hpp`).
pub const NET_TRANSPORT_HANDSHAKE_POLL_WAIT_MS: u32 = 100;

/// Mirrors `ComputeNetTransportHandshakeTimeout` (`NetTransportClientHandshake.cpp`).
#[inline]
pub fn compute_net_transport_handshake_timeout(now: u64) -> u64 {
    now.wrapping_add(1000_u64 * NET_TRANSPORT_ACK_PLAYER_TIMEOUT_MS as u64)
}

/// Mirrors `ComputeNetTransportHandshakeNextRetry` (`NetTransportClientHandshake.cpp`).
#[inline]
pub fn compute_net_transport_handshake_next_retry(now: u64) -> u64 {
    now.wrapping_add(1000_u64 * NET_TRANSPORT_CREATE_PLAYER_RESEND_MS as u64)
}

/// Mirrors `ComputeNetTransportHandshakeElapsedSeconds` (`NetTransportClientHandshake.cpp`).
#[inline]
pub fn compute_net_transport_handshake_elapsed_seconds(now: u64, timeout: u64) -> f64 {
    let start = timeout.wrapping_sub(1000_u64 * NET_TRANSPORT_ACK_PLAYER_TIMEOUT_MS as u64);
    1.0e-6_f64 * (now.wrapping_sub(start) as f64)
}

/// Mirrors `ShouldContinueNetTransportHandshakeWait` (`NetTransportClientHandshake.cpp`).
#[inline]
pub fn should_continue_net_transport_handshake_wait(
    ack_player: i32,
    now: u64,
    timeout: u64,
) -> bool {
    ack_player == CONNECT_RESULT_NONE && now < timeout
}

/// Mirrors `TryApplyNetTransportAckPlayer` (`NetTransportClientHandshake.cpp`).
#[inline]
pub fn try_apply_net_transport_ack_player(
    packet_result: i32,
    packet_player_no: i32,
    ack_player: &mut i32,
    player_no: &mut i32,
) -> bool {
    if *ack_player != CONNECT_RESULT_NONE {
        return false;
    }
    *player_no = packet_player_no;
    *ack_player = packet_result;
    true
}

/// Mirrors `ResolveNetTransportHandshakeResult` (`NetTransportClientHandshake.cpp`).
#[inline]
pub fn resolve_net_transport_handshake_result(ack_player: i32) -> i32 {
    if ack_player == CONNECT_RESULT_NONE {
        CONNECT_RESULT_ERROR
    } else {
        ack_player
    }
}

// --- NetTransportEnumRequest ---

/// `MAGIC_ENUM_REQUEST` (`NetTransportProtocol.hpp`).
pub const MAGIC_ENUM_REQUEST: u32 = 0xeee1_91ae;

/// `NetTransportEnumPortsToTry` (`NetTransportEnumRequest.hpp`).
pub const NET_TRANSPORT_ENUM_PORTS_TO_TRY: usize = 15;

/// `NetTransportEnumPortInterval` (`NetTransportEnumRequest.hpp`).
pub const NET_TRANSPORT_ENUM_PORT_INTERVAL: u16 = 12;

/// `NetTransportMinEnumRetryMs` (`NetTransportEnumRequest.hpp`).
pub const NET_TRANSPORT_MIN_ENUM_RETRY_MS: u32 = 4000;

/// Mirrors `BuildNetTransportEnumPortList` (`NetTransportEnumRequest.cpp`).
pub fn build_net_transport_enum_port_list(
    first_port: u16,
) -> [u16; NET_TRANSPORT_ENUM_PORTS_TO_TRY] {
    let mut ports = [0u16; NET_TRANSPORT_ENUM_PORTS_TO_TRY];
    for (i, slot) in ports.iter_mut().enumerate() {
        *slot = first_port.wrapping_add((i as u16).wrapping_mul(NET_TRANSPORT_ENUM_PORT_INTERVAL));
    }
    ports
}

/// Mirrors `BuildNetTransportEnumRequest` (`NetTransportEnumRequest.cpp`).
///
/// Layout matches packed `EnumPacket { u32 magic; i32 magicApplication; }`.
pub fn build_net_transport_enum_request(magic_app: i32) -> [u8; 8] {
    let mut out = [0u8; 8];
    out[0..4].copy_from_slice(&MAGIC_ENUM_REQUEST.to_le_bytes());
    out[4..8].copy_from_slice(&magic_app.to_le_bytes());
    out
}

// --- NetTransportEnumResponse ---

/// Packed `SessionPacket` version boundaries (`NetTransportProtocol.hpp`).
pub const SESSION_PACKET_1: usize = 320;
pub const SESSION_PACKET_2: usize = 328;
pub const SESSION_PACKET_3: usize = 410;
pub const SESSION_PACKET_4: usize = 434;
pub const SESSION_PACKET_SIZE: usize = SESSION_PACKET_4;

const SESSION_OFF_MAGIC: usize = 0;
const SESSION_OFF_NUM_PLAYERS: usize = 320;
const SESSION_OFF_REQUEST: usize = 324;
const SESSION_OFF_MOD: usize = 328;
const SESSION_OFF_EQUAL_MOD_REQUIRED: usize = 408;
const SESSION_OFF_VERSION_TAG: usize = 410;

/// Mirrors `BuildNetTransportEnumResponse` (`NetTransportEnumResponse.cpp`).
pub fn build_net_transport_enum_response(
    session: &[u8; SESSION_PACKET_SIZE],
    magic: u32,
    request: u32,
    num_players: i32,
) -> [u8; SESSION_PACKET_SIZE] {
    let mut response = *session;
    response[SESSION_OFF_MAGIC..SESSION_OFF_MAGIC + 4].copy_from_slice(&magic.to_le_bytes());
    response[SESSION_OFF_NUM_PLAYERS..SESSION_OFF_NUM_PLAYERS + 4]
        .copy_from_slice(&num_players.to_le_bytes());
    response[SESSION_OFF_REQUEST..SESSION_OFF_REQUEST + 4].copy_from_slice(&request.to_le_bytes());
    response
}

/// Mirrors `IsNetTransportEnumResponseSize` (`NetTransportEnumResponse.cpp`).
#[inline]
pub fn is_net_transport_enum_response_size(length: usize) -> bool {
    length == SESSION_PACKET_2 || length == SESSION_PACKET_3 || length == SESSION_PACKET_4
}

/// Mirrors `TryParseNetTransportEnumResponse` (`NetTransportEnumResponse.cpp`).
pub fn try_parse_net_transport_enum_response(
    data: &[u8],
    out_packet: &mut [u8; SESSION_PACKET_SIZE],
    out_mod: &mut [u8; MOD_LENGTH],
    out_version_tag: &mut [u8; VERSION_TAG_LENGTH],
    out_equal_mod_required: &mut bool,
) -> bool {
    if !is_net_transport_enum_response_size(data.len()) {
        return false;
    }

    out_packet.fill(0);
    out_mod.fill(0);
    out_version_tag.fill(0);
    *out_equal_mod_required = false;

    out_packet[..data.len()].copy_from_slice(data);
    if data.len() >= SESSION_PACKET_3 {
        let mod_src = &out_packet[SESSION_OFF_MOD..SESSION_OFF_MOD + MOD_LENGTH];
        strncpy_zero_terminated(out_mod, mod_src);
        let eq = i16::from_le_bytes([
            out_packet[SESSION_OFF_EQUAL_MOD_REQUIRED],
            out_packet[SESSION_OFF_EQUAL_MOD_REQUIRED + 1],
        ]);
        *out_equal_mod_required = (eq & 1) != 0;
    }
    if data.len() >= SESSION_PACKET_4 {
        let vtag_src =
            &out_packet[SESSION_OFF_VERSION_TAG..SESSION_OFF_VERSION_TAG + VERSION_TAG_LENGTH];
        strncpy_zero_terminated(out_version_tag, vtag_src);
    }
    true
}

/// Mirrors `ComputeNetTransportEnumPingMs` (`NetTransportEnumResponse.cpp`).
#[inline]
pub fn compute_net_transport_enum_ping_ms(receive_time: u64, request_time: u64) -> u32 {
    if request_time != 0 {
        (receive_time.wrapping_sub(request_time) / 1000) as u32
    } else {
        0
    }
}

// --- NetTransportPlayerHandshake ---

/// `MAGIC_ACK_PLAYER` (`NetTransportProtocol.hpp`).
pub const MAGIC_ACK_PLAYER: u32 = 0xaaa5_1a7e;

/// `MAGIC_RECONNECT_PLAYER` (`NetTransportProtocol.hpp`).
pub const MAGIC_RECONNECT_PLAYER: u32 = 0x1110_44ec;

/// `MAGIC_CREATE_PLAYER` (`NetTransportProtocol.hpp`).
pub const MAGIC_CREATE_PLAYER: u32 = 0xccca_1e12;

/// `LEN_PLAYER_NAME` (`NetTransportProtocol.hpp`).
pub const LEN_PLAYER_NAME: usize = 40;

/// `LEN_PASSWORD_NAME` (`NetTransportProtocol.hpp`).
pub const LEN_PASSWORD_NAME: usize = 40;

/// `sizeof(CreatePlayerInfo::name)` (`NetTransport.hpp`).
pub const CREATE_PLAYER_INFO_NAME_LENGTH: usize = 56;

/// Packed wire sizes of player handshake packets (`NetTransportProtocol.hpp`).
pub const ACK_PLAYER_PACKET_SIZE: usize = 12;
pub const RECONNECT_PLAYER_PACKET_SIZE: usize = 8;
pub const CREATE_PLAYER_PACKET_SIZE: usize = 206;

const CREATE_PLAYER_OFF_MAGIC: usize = 0;
const CREATE_PLAYER_OFF_MAGIC_APP: usize = 4;
const CREATE_PLAYER_OFF_NAME: usize = 8;
const CREATE_PLAYER_OFF_PASSWORD: usize = 48;
const CREATE_PLAYER_OFF_MOD: usize = 88;
const CREATE_PLAYER_OFF_ACTUAL_VERSION: usize = 168;
const CREATE_PLAYER_OFF_REQUIRED_VERSION: usize = 172;
const CREATE_PLAYER_OFF_BOT_CLIENT: usize = 176;
const CREATE_PLAYER_OFF_UNIQUE_ID: usize = 178;
const CREATE_PLAYER_OFF_VERSION_TAG: usize = 182;

/// Mirrors `BuildAckPlayerPacket` (`NetTransportPlayerHandshake.cpp`).
pub fn build_ack_player_packet(result: i32, player_no: i32) -> [u8; ACK_PLAYER_PACKET_SIZE] {
    let mut out = [0u8; ACK_PLAYER_PACKET_SIZE];
    out[0..4].copy_from_slice(&MAGIC_ACK_PLAYER.to_le_bytes());
    out[4..8].copy_from_slice(&result.to_le_bytes());
    out[8..12].copy_from_slice(&player_no.to_le_bytes());
    out
}

/// Mirrors `BuildReconnectPlayerPacket` (`NetTransportPlayerHandshake.cpp`).
pub fn build_reconnect_player_packet(player_no: i32) -> [u8; RECONNECT_PLAYER_PACKET_SIZE] {
    let mut out = [0u8; RECONNECT_PLAYER_PACKET_SIZE];
    out[0..4].copy_from_slice(&MAGIC_RECONNECT_PLAYER.to_le_bytes());
    out[4..8].copy_from_slice(&player_no.to_le_bytes());
    out
}

/// Mirrors `BuildCreatePlayerPacket` (`NetTransportPlayerHandshake.cpp`).
#[allow(clippy::too_many_arguments)]
pub fn build_create_player_packet(
    magic_application: i32,
    player_name: &[u8],
    password: &[u8],
    src_mod: &[u8],
    src_version_tag: &[u8],
    version_actual: i32,
    version_required: i32,
    bot_client: bool,
    unique_id: i32,
) -> [u8; CREATE_PLAYER_PACKET_SIZE] {
    let mut out = [0u8; CREATE_PLAYER_PACKET_SIZE];
    out[CREATE_PLAYER_OFF_MAGIC..CREATE_PLAYER_OFF_MAGIC + 4]
        .copy_from_slice(&MAGIC_CREATE_PLAYER.to_le_bytes());
    out[CREATE_PLAYER_OFF_MAGIC_APP..CREATE_PLAYER_OFF_MAGIC_APP + 4]
        .copy_from_slice(&magic_application.to_le_bytes());
    strncpy_zero_terminated(
        &mut out[CREATE_PLAYER_OFF_NAME..CREATE_PLAYER_OFF_NAME + LEN_PLAYER_NAME],
        player_name,
    );
    strncpy_zero_terminated(
        &mut out[CREATE_PLAYER_OFF_PASSWORD..CREATE_PLAYER_OFF_PASSWORD + LEN_PASSWORD_NAME],
        password,
    );
    strncpy_zero_terminated(
        &mut out[CREATE_PLAYER_OFF_MOD..CREATE_PLAYER_OFF_MOD + MOD_LENGTH],
        src_mod,
    );
    out[CREATE_PLAYER_OFF_ACTUAL_VERSION..CREATE_PLAYER_OFF_ACTUAL_VERSION + 4]
        .copy_from_slice(&version_actual.to_le_bytes());
    out[CREATE_PLAYER_OFF_REQUIRED_VERSION..CREATE_PLAYER_OFF_REQUIRED_VERSION + 4]
        .copy_from_slice(&version_required.to_le_bytes());
    out[CREATE_PLAYER_OFF_BOT_CLIENT..CREATE_PLAYER_OFF_BOT_CLIENT + 2]
        .copy_from_slice(&i16::from(bot_client).to_le_bytes());
    out[CREATE_PLAYER_OFF_UNIQUE_ID..CREATE_PLAYER_OFF_UNIQUE_ID + 4]
        .copy_from_slice(&unique_id.to_le_bytes());
    strncpy_zero_terminated(
        &mut out[CREATE_PLAYER_OFF_VERSION_TAG..CREATE_PLAYER_OFF_VERSION_TAG + VERSION_TAG_LENGTH],
        src_version_tag,
    );
    out
}

// --- NetTransportPlayerQueue ---

/// Mirrors `BuildNetTransportCreatePlayerInfo` (`NetTransportPlayerQueue.cpp`).
#[allow(clippy::too_many_arguments)]
pub fn build_net_transport_create_player_info(
    player: i32,
    request_packet: &[u8; CREATE_PLAYER_PACKET_SIZE],
    out_player: &mut i32,
    out_bot_client: &mut bool,
    out_name: &mut [u8; CREATE_PLAYER_INFO_NAME_LENGTH],
    out_mod: &mut [u8; MOD_LENGTH],
    out_version_tag: &mut [u8; VERSION_TAG_LENGTH],
) {
    *out_player = player;
    let bot_raw = i16::from_le_bytes([
        request_packet[CREATE_PLAYER_OFF_BOT_CLIENT],
        request_packet[CREATE_PLAYER_OFF_BOT_CLIENT + 1],
    ]);
    *out_bot_client = bot_raw != 0;
    strncpy_zero_terminated(
        out_name,
        &request_packet[CREATE_PLAYER_OFF_NAME..CREATE_PLAYER_OFF_NAME + LEN_PLAYER_NAME],
    );
    strncpy_zero_terminated(
        out_mod,
        &request_packet[CREATE_PLAYER_OFF_MOD..CREATE_PLAYER_OFF_MOD + MOD_LENGTH],
    );
    strncpy_zero_terminated(
        out_version_tag,
        &request_packet
            [CREATE_PLAYER_OFF_VERSION_TAG..CREATE_PLAYER_OFF_VERSION_TAG + VERSION_TAG_LENGTH],
    );
}

/// Mirrors `WasNetTransportCreatePlayerNameTruncated` (`NetTransportPlayerQueue.cpp`).
#[inline]
pub fn was_net_transport_create_player_name_truncated(
    request_name: &[u8],
    info_name: &[u8],
) -> bool {
    c_bytes(request_name) != c_bytes(info_name)
}

/// Mirrors `BuildNetTransportDeletePlayerInfo` (`NetTransportPlayerQueue.cpp`).
#[inline]
pub fn build_net_transport_delete_player_info(player: i32) -> i32 {
    player
}

// --- RateLimit::TokenBucket ---

/// Mirrors `RateLimit::TokenBucket` (`RateLimit.hpp`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TokenBucket {
    pub tokens: f64,
    pub rate_per_sec: f64,
    pub burst: f64,
    pub last_ms: u32,
    pub initialized: bool,
}

impl TokenBucket {
    /// Mirrors `RateLimit::TokenBucket::configure`.
    pub fn configure(&mut self, rate: f64, burst_cap: f64) {
        self.rate_per_sec = rate;
        self.burst = burst_cap;
        self.tokens = burst_cap;
        self.last_ms = 0;
        self.initialized = false;
    }

    /// Mirrors `RateLimit::TokenBucket::tryConsume`.
    pub fn try_consume(&mut self, now_ms: u32) -> bool {
        if !self.initialized {
            self.initialized = true;
            self.last_ms = now_ms;
            self.tokens = self.burst;
        }
        let elapsed_ms = now_ms.wrapping_sub(self.last_ms);
        self.last_ms = now_ms;
        self.tokens += (elapsed_ms as f64) / 1000.0_f64 * self.rate_per_sec;
        if self.tokens > self.burst {
            self.tokens = self.burst;
        }
        if self.tokens >= 1.0_f64 {
            self.tokens -= 1.0_f64;
            return true;
        }
        false
    }
}

// --- WireBounds ---

/// Mirrors `WireBounds::ValidCount`.
#[inline]
pub fn wire_valid_count(count: i32, cap: i32) -> bool {
    count >= 0 && count <= cap
}

/// Mirrors `WireBounds::ValidLength`.
#[inline]
pub fn wire_valid_length(length: i32, cap: i32) -> bool {
    length >= 0 && length <= cap
}

/// Mirrors `WireBounds::MulFitsInt`.
#[inline]
pub fn wire_mul_fits_int(count: i32, elem_size: i32) -> bool {
    if count < 0 || elem_size <= 0 {
        return false;
    }
    (count as i64) * (elem_size as i64) <= i32::MAX as i64
}

/// Mirrors `WireBounds::RangeInBounds`.
#[inline]
pub fn wire_range_in_bounds(offset: i32, span: i32, size: i32) -> bool {
    if offset < 0 || span < 0 || size < 0 {
        return false;
    }
    (offset as i64) + (span as i64) <= size as i64
}

/// Mirrors `WireBounds::TrailingElementCount`.
#[inline]
pub fn wire_trailing_element_count(payload_bytes: i32, header_bytes: i32, elem_bytes: i32) -> i32 {
    if payload_bytes < header_bytes || elem_bytes <= 0 {
        return 0;
    }
    payload_bytes.wrapping_sub(header_bytes) / elem_bytes
}

/// Mirrors `WireBounds::SerialWithinSpan`.
#[inline]
pub fn wire_serial_within_span(serial: u32, lo: u32, hi: u32, span: i64) -> bool {
    let ahead = serial.wrapping_sub(hi) as i32 as i64;
    let behind = lo.wrapping_sub(serial) as i32 as i64;
    ahead <= span && behind <= span
}

/// Mirrors `WireBounds::DecodeCountFits`.
#[inline]
pub fn wire_decode_count_fits(count: i32, remaining_bytes: i32) -> bool {
    count >= 0 && count <= remaining_bytes
}

/// Mirrors `WireBounds::SegmentInBounds`.
#[inline]
pub fn wire_segment_in_bounds(
    tot_size: i32,
    tot_segments: i32,
    cur_segment: i32,
    offset: i32,
    data_size: i32,
) -> bool {
    if tot_size < 0 || tot_segments < 0 || cur_segment < 0 || offset < 0 || data_size < 0 {
        return false;
    }
    if cur_segment >= tot_segments {
        return false;
    }
    wire_range_in_bounds(offset, data_size, tot_size)
}

/// Mirrors `WireBounds::ValidIdentifier`.
pub fn wire_valid_identifier(s: &[u8], max_len: i32) -> bool {
    let bytes = c_bytes(s);
    if bytes.is_empty() || max_len <= 0 {
        return false;
    }
    let is_alpha = |c: u8| c.is_ascii_alphabetic() || c == b'_';
    let is_alnum = |c: u8| is_alpha(c) || c.is_ascii_digit();
    if !is_alpha(bytes[0]) {
        return false;
    }
    if bytes.len() > max_len as usize {
        return false;
    }
    bytes.iter().all(|&c| is_alnum(c))
}

// --- NetTransportSessionCatalog ---

/// Mirrors `NetTransportSessionCatalog::FindByEndpoint`.
pub fn session_catalog_find_by_endpoint(ips: &[u32], ports: &[u16], ip: u32, port: u16) -> i32 {
    let n = ips.len().min(ports.len());
    for i in 0..n {
        if ips[i] == ip && ports[i] == port {
            return i as i32;
        }
    }
    -1
}

/// Mirrors `NetTransportSessionCatalog::HasRecentPortCandidate`.
#[allow(clippy::too_many_arguments)]
pub fn session_catalog_has_recent_port_candidate(
    ips: &[u32],
    ports: &[u16],
    last_times: &[u32],
    ip: u32,
    port: u16,
    port_interval: u16,
    ports_to_try: i32,
    now_seconds: u32,
    min_retry_seconds: u32,
) -> bool {
    let n = ips.len().min(ports.len()).min(last_times.len());
    let interval = port_interval as i32;
    let upper = (port as i32).wrapping_add(ports_to_try.wrapping_mul(interval));
    for i in 0..n {
        let sp = ports[i] as i32;
        if ips[i] == ip && ports[i] >= port && sp < upper && (sp - port as i32) % interval == 0 {
            return now_seconds.wrapping_sub(last_times[i]) < min_retry_seconds;
        }
    }
    false
}

/// Mirrors the expiration age predicate in `NetTransportSessionCatalog::RemoveExpired`.
#[inline]
pub fn session_catalog_is_expired(last_time: u32, now_seconds: u32, max_age_seconds: u32) -> bool {
    now_seconds.wrapping_sub(last_time) > max_age_seconds
}

/// Mirrors the ping EMA update `(3 * old + ping + 2) >> 2` in
/// `NetTransportSessionCatalog::UpsertFromResponse`.
#[inline]
pub fn session_catalog_update_ping_ema(old_ping: u32, new_ping: u32) -> u32 {
    old_ping.wrapping_mul(3).wrapping_add(new_ping).wrapping_add(2) >> 2
}

// --- NetTransportAddress ---

/// Minimal C `atoi` (glibc `(int)strtol(s, NULL, 10)` on LP64) matching
/// `DecodeNetTransportUrlAddress`.
fn c_atoi(s: &[u8]) -> i32 {
    let bytes = c_bytes(s);
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let mut negative = false;
    if i < bytes.len() {
        match bytes[i] {
            b'-' => {
                negative = true;
                i += 1;
            }
            b'+' => {
                i += 1;
            }
            _ => {}
        }
    }
    let mut acc: i64 = 0;
    let mut overflow = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        let d = (bytes[i] - b'0') as i64;
        if negative {
            match acc.checked_mul(10).and_then(|v| v.checked_sub(d)) {
                Some(v) => acc = v,
                None => {
                    overflow = true;
                    break;
                }
            }
        } else {
            match acc.checked_mul(10).and_then(|v| v.checked_add(d)) {
                Some(v) => acc = v,
                None => {
                    overflow = true;
                    break;
                }
            }
        }
        i += 1;
    }
    if overflow {
        if negative {
            i64::MIN as i32
        } else {
            i64::MAX as i32
        }
    } else {
        acc as i32
    }
}

/// Mirrors `DecodeNetTransportUrlAddress` (`NetTransportAddress.hpp`).
///
/// Splits at the last `':'` (matching `strrchr(address, ':')`). If no `':'` is
/// present, returns `(c_bytes(address), default_port)`. Otherwise parses the
/// port with C `atoi` semantics.
pub fn decode_net_transport_url_address(address: &[u8], default_port: i32) -> (&[u8], i32) {
    let addr = c_bytes(address);
    match addr.iter().rposition(|&b| b == b':') {
        None => (addr, default_port),
        Some(idx) => (&addr[..idx], c_atoi(&addr[idx + 1..])),
    }
}

/// Mirrors `snprintf(buf, sizeof(buf), "127.0.0.1:%d", port)` in
/// `TryResolveNetTransportClientAddress` (`NetTransportAddress.hpp`).
///
/// Always NUL-terminates `out` when non-empty and returns the number of bytes
/// written excluding the trailing NUL.
pub fn format_default_loopback_address(port: i32, out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let formatted = format!("127.0.0.1:{port}");
    let bytes = formatted.as_bytes();
    let n = bytes.len().min(out.len() - 1);
    out[..n].copy_from_slice(&bytes[..n]);
    out[n] = 0;
    n
}

// --- NetTransportClientSession ---

/// Mirrors `ReadNetTransportClientLastMsgAgeReported` (`NetTransportClientSession.cpp`).
#[inline]
pub fn read_net_transport_client_last_msg_age_reported(now: u64, last_msg_reported: u64) -> f32 {
    1.0e-6_f32 * (now.wrapping_sub(last_msg_reported) as f32)
}

/// Mirrors `UpdateNetTransportClientDroppedState` (`NetTransportClientSession.cpp`).
#[inline]
pub fn update_net_transport_client_dropped_state(
    am_i_bot: bool,
    channel_dropped: bool,
    session_terminated: &mut bool,
    why_terminated: &mut i32,
    ntr_timeout: i32,
) -> bool {
    if !am_i_bot && channel_dropped {
        *session_terminated = true;
        *why_terminated = ntr_timeout;
    }
    *session_terminated
}

/// Mirrors `ReadNetTransportClientSessionTerminated` (`NetTransportClientSession.cpp`).
#[inline]
pub fn read_net_transport_client_session_terminated(
    has_channel: bool,
    am_i_bot: bool,
    channel_dropped: bool,
    session_terminated: &mut bool,
    why_terminated: &mut i32,
    ntr_timeout: i32,
) -> bool {
    if !has_channel {
        return true;
    }
    update_net_transport_client_dropped_state(
        am_i_bot,
        channel_dropped,
        session_terminated,
        why_terminated,
        ntr_timeout,
    )
}

// --- NetTransportPlayerQueuePolicy ---

/// Mirrors `FindNetTransportPendingCreatePlayer` (`NetTransportPlayerQueuePolicy.hpp`).
#[inline]
pub fn find_net_transport_pending_create_player(player_ids: &[i32], target_player: i32) -> i32 {
    for (index, &player) in player_ids.iter().enumerate() {
        if player == target_player {
            return index as i32;
        }
    }
    -1
}

// --- HttpTestRewrite ---

/// Mirrors `IsHttpTestRewriteValid` (`HttpTestRewrite.cpp`).
#[inline]
pub fn is_http_test_rewrite_valid(source: &[u8], target: &[u8]) -> bool {
    let source_is_http = source.starts_with(b"http://") || source.starts_with(b"https://");
    let target_is_loopback = target.starts_with(b"http://127.0.0.1:")
        || target.starts_with(b"http://localhost:")
        || target.starts_with(b"http://[::1]:");
    source_is_http && target_is_loopback
}

// --- NetTransportClientControlMessage ---

/// Mirrors `TryHandleNetTransportClientControlMessage` (`NetTransportClientControlMessage.hpp`).
pub fn try_handle_net_transport_client_control_message(
    magic: u32,
    data: &[u8],
    ack_player: &mut i32,
    player_no: &mut i32,
    session_terminated: &mut bool,
    why_session_terminated: &mut i32,
) -> bool {
    match magic {
        MAGIC_ACK_PLAYER => {
            if data.len() != ACK_PLAYER_PACKET_SIZE {
                return false;
            }
            let packet_result = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
            let packet_player_no = i32::from_le_bytes([data[8], data[9], data[10], data[11]]);
            try_apply_net_transport_ack_player(
                packet_result,
                packet_player_no,
                ack_player,
                player_no,
            )
        }
        MAGIC_TERMINATE_SESSION => {
            *session_terminated = true;
            *why_session_terminated = parse_terminate_reason(data) as i32;
            true
        }
        _ => false,
    }
}

// --- NetTransportPlayerAckResponse ---

/// Metadata produced by `BuildNetTransportPlayerAckResponseSetup`
/// (`NetTransportPlayerAckResponse.hpp`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerAckResponseMeta {
    pub flags: u16,
    pub set_distant: bool,
    pub check_connectivity: bool,
}

/// Mirrors the flag/policy fields of `BuildNetTransportPlayerAckResponseSetup`
/// (`NetTransportPlayerAckResponse.hpp`).
#[inline]
pub fn build_player_ack_response_meta(
    success: bool,
    msg_magic_flag: u16,
    msg_vim_flag: u16,
    msg_from_bcast_flag: u16,
) -> PlayerAckResponseMeta {
    let flag = if success { msg_vim_flag } else { msg_from_bcast_flag };
    PlayerAckResponseMeta {
        flags: msg_magic_flag | flag,
        set_distant: !success,
        check_connectivity: success,
    }
}

// --- NetTransportChannelInfo ---

/// Converted numeric and mode fields produced by `CollectNetTransportChannelMetrics`
/// (`NetTransportChannelInfo.hpp`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChannelMetricsConverted {
    pub latency_avg_ms: i32,
    pub latency_act_ms: u32,
    pub latency_min_ms: u32,
    pub throughput_grow_mode: u8,
    pub throughput_ping_mode: u8,
    pub throughput_loss_mode: u8,
    pub ack_wait_avg_sec: f32,
    pub ack_wait_max_sec: f32,
}

/// Mirrors the numeric and char conversions in `CollectNetTransportChannelMetrics`
/// (`NetTransportChannelInfo.hpp`).
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn convert_channel_metrics(
    latency_avg_us: u32,
    latency_act_us: u32,
    latency_min_us: u32,
    grow_mode: i32,
    grow_mode_ping: i32,
    grow_mode_lost: i32,
    revisited_ave_age: u32,
    revisited_max_age: u32,
) -> ChannelMetricsConverted {
    ChannelMetricsConverted {
        latency_avg_ms: (latency_avg_us / 1000) as i32,
        latency_act_ms: latency_act_us / 1000,
        latency_min_ms: latency_min_us / 1000,
        throughput_grow_mode: grow_mode.wrapping_add(b'c' as i32) as u8,
        throughput_ping_mode: grow_mode_ping.wrapping_add(b'c' as i32) as u8,
        throughput_loss_mode: grow_mode_lost.wrapping_add(b'c' as i32) as u8,
        ack_wait_avg_sec: 1.0e-6_f32 * (revisited_ave_age as f32),
        ack_wait_max_sec: 1.0e-6_f32 * (revisited_max_age as f32),
    }
}

// --- NetTransportMessageSend ---

/// `MSG_VIM_FLAG` (`NetGlobal.hpp`).
pub const MSG_VIM_FLAG: u16 = 0x8000;

/// `MSG_URGENT_FLAG` (`NetGlobal.hpp`).
pub const MSG_URGENT_FLAG: u16 = 0x4000;

/// `MSG_PART_FLAG` (`NetGlobal.hpp`).
pub const MSG_PART_FLAG: u16 = 0x0020;

/// `MSG_CLOSING_FLAG` (`NetGlobal.hpp`).
pub const MSG_CLOSING_FLAG: u16 = 0x0010;

/// `NetTransportReliableFragmentPayload` (`NetTransport.hpp`).
pub const NET_TRANSPORT_RELIABLE_FRAGMENT_PAYLOAD: i32 = 512;

/// Mirrors `BuildNetTransportGuaranteedMessageFlags` (`NetTransportMessageSend.hpp`).
#[inline]
pub fn build_net_transport_guaranteed_message_flags(urgent: bool) -> u16 {
    MSG_VIM_FLAG | if urgent { MSG_URGENT_FLAG } else { 0 }
}

/// Mirrors `BuildNetTransportBroadcastMessageFlags` (`NetTransportMessageSend.hpp`).
#[inline]
pub fn build_net_transport_broadcast_message_flags(guaranteed: bool, urgent: bool) -> u16 {
    let mut flags = if guaranteed { MSG_VIM_FLAG } else { 0 };
    if urgent {
        flags |= MSG_URGENT_FLAG;
    }
    flags
}

/// Mirrors the `maxGuaranteedPayload` clamp in `TrySendNetTransportGuaranteedBuffer`
/// (`NetTransportMessageSend.hpp`).
#[inline]
pub fn net_transport_max_guaranteed_payload(max_message: i32) -> i32 {
    if max_message > NET_TRANSPORT_RELIABLE_FRAGMENT_PAYLOAD {
        NET_TRANSPORT_RELIABLE_FRAGMENT_PAYLOAD
    } else {
        max_message
    }
}

/// Mirrors `SendNetTransportMessageFragments` (`NetTransportMessageSend.hpp`).
///
/// Guards against `buffer_size <= 0 || max_message <= 0` by returning `false`
/// without invoking `send_chunk`.
pub fn send_net_transport_message_fragments(
    buffer_size: i32,
    max_message: i32,
    base_flags: u16,
    mut send_chunk: impl FnMut(i32, u16) -> bool,
) -> bool {
    if buffer_size <= 0 || max_message <= 0 {
        return false;
    }
    let mut remaining = buffer_size;
    let fragment_flags = base_flags | MSG_PART_FLAG;
    loop {
        let packet_size = if remaining > max_message { max_message } else { remaining };
        remaining -= packet_size;
        let closing = if remaining != 0 { 0 } else { MSG_CLOSING_FLAG };
        if !send_chunk(packet_size, fragment_flags | closing) {
            return false;
        }
        if remaining == 0 {
            break;
        }
    }
    true
}

/// Fragment dispatch action for `TryAssembleNetTransportMessageFragments`
/// (`NetTransportFragmentQueue.hpp`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetTransportFragmentAction {
    PassThrough = 0,
    UrgentClose = 1,
    UrgentAppend = 2,
    NormalClose = 3,
    NormalAppend = 4,
}

/// Classifies fragment assembly dispatch from message `flags`.
///
/// Mirrors `TryAssembleNetTransportMessageFragments` (`NetTransportFragmentQueue.hpp`).
#[inline]
pub fn classify_net_transport_fragment_action(flags: u32) -> NetTransportFragmentAction {
    if (flags & (MSG_PART_FLAG as u32)) == 0 {
        return NetTransportFragmentAction::PassThrough;
    }
    let closing = (flags & (MSG_CLOSING_FLAG as u32)) != 0;
    if (flags & (MSG_URGENT_FLAG as u32)) != 0 {
        if closing {
            NetTransportFragmentAction::UrgentClose
        } else {
            NetTransportFragmentAction::UrgentAppend
        }
    } else if closing {
        NetTransportFragmentAction::NormalClose
    } else {
        NetTransportFragmentAction::NormalAppend
    }
}

/// Computes `playerEnd = unique_id.wrapping_add(unique_to_try)` for
/// `FindNetTransportCreatePlayerSlot` (`NetTransportPlayerAllocation.hpp`).
#[inline]
pub fn net_transport_create_player_slot_end(unique_id: i32, unique_to_try: i32) -> i32 {
    unique_id.wrapping_add(unique_to_try)
}

/// Evaluates the slot-search outcome for `FindNetTransportCreatePlayerSlot`
/// (`NetTransportPlayerAllocation.hpp`).
///
/// Returns `CONNECT_RESULT_SESSION_FULL` when `player == player_end ||
/// is_net_transport_session_full(max_players, user_count)`, else `CONNECT_RESULT_OK`.
#[inline]
pub fn evaluate_net_transport_create_player_slot(
    player: i32,
    player_end: i32,
    max_players: i32,
    user_count: u32,
) -> i32 {
    if player == player_end || is_net_transport_session_full(max_players, user_count) {
        CONNECT_RESULT_SESSION_FULL
    } else {
        CONNECT_RESULT_OK
    }
}

/// Mirrors `ShouldNetTransportDestroyDroppedPlayer` (`NetTransportPlayerMonitor.hpp`).
#[inline]
pub fn should_net_transport_destroy_dropped_player(
    player: i32,
    bot_id: i32,
    dropped: bool,
) -> bool {
    player != bot_id && dropped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_coef_sentinel_and_boundaries() {
        assert_eq!(calculate_error_coef([1000.0, 2000.0, 3000.0], [-f32::MAX, 0.0, 0.0]), 1.0);
        assert_eq!(calculate_error_coef([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]), 1.0);
        // Exact boundary: distance = 20.0 -> dist2 = 400.0
        assert_eq!(calculate_error_coef([20.0, 0.0, 0.0], [0.0, 0.0, 0.0]), 1.0);
        assert_eq!(calculate_error_coef([12.0, 16.0, 0.0], [0.0, 0.0, 0.0]), 1.0);
        // Beyond boundary: distance = 40.0 -> dist2 = 1600.0 -> 400 / 1600 = 0.25
        assert_eq!(calculate_error_coef([40.0, 0.0, 0.0], [0.0, 0.0, 0.0]), 0.25);
    }

    #[test]
    fn min_max_avg_matches_flt_min_init() {
        let mut s = MinMaxAvg::new();
        assert_eq!(s.min, f32::MAX);
        assert_eq!(s.max, f32::MIN_POSITIVE);
        assert_eq!(s.get_min(), 0.0);
        assert_eq!(s.get_max(), 0.0);
        assert_eq!(s.get_avg(), 0.0);

        // Negative values only: because _max starts at FLT_MIN (MIN_POSITIVE),
        // get_max() remains FLT_MIN!
        s.sample(-5.0, 2.0);
        s.sample(-10.0, 3.0);
        assert_eq!(s.get_min(), -10.0);
        assert_eq!(s.get_max(), f32::MIN_POSITIVE);
        assert_eq!(s.get_avg(), -8.0);

        s.reset();
        assert_eq!(s.min, f32::MAX);
        assert_eq!(s.max, f32::MIN_POSITIVE);
        assert_eq!(s.sum, 0.0);
        assert_eq!(s.weight, 0.0);

        s.sample(10.0, 1.0);
        s.sample(20.0, 3.0);
        assert_eq!(s.get_min(), 10.0);
        assert_eq!(s.get_max(), 20.0);
        assert_eq!(s.get_avg(), 17.5);
    }

    #[test]
    fn file_transfer_segments_and_duplicate_delivery() {
        assert_eq!(file_transfer_segment_count(0, 1024), 0);
        assert_eq!(file_transfer_segment_count(-10, 1024), 0);
        assert_eq!(file_transfer_segment_count(1024, 0), 0);
        assert_eq!(file_transfer_segment_count(1024, -1), 0);
        assert_eq!(file_transfer_segment_count(1, 1024), 1);
        assert_eq!(file_transfer_segment_count(1024, 1024), 1);
        assert_eq!(file_transfer_segment_count(1025, 1024), 2);
        assert_eq!(
            file_transfer_segment_count(i32::MAX, 1024),
            (i32::MAX.wrapping_add(1023)) / 1024
        );

        let mut received = false;
        let mut bytes = 0;
        let mut remaining = 2;
        assert!(!apply_received_file_transfer_segment(
            &mut received,
            512,
            &mut bytes,
            &mut remaining
        ));
        assert!(received);
        assert_eq!(bytes, 512);
        assert_eq!(remaining, 1);

        // Duplicate delivery must not double count.
        assert!(!apply_received_file_transfer_segment(
            &mut received,
            512,
            &mut bytes,
            &mut remaining
        ));
        assert_eq!(bytes, 512);
        assert_eq!(remaining, 1);

        let mut received2 = false;
        assert!(apply_received_file_transfer_segment(
            &mut received2,
            256,
            &mut bytes,
            &mut remaining
        ));
        assert_eq!(bytes, 768);
        assert_eq!(remaining, 0);
    }

    #[test]
    fn remote_exec_selector_roundtrip_and_limits() {
        let sel = RemoteExecTargetSelector::Array(vec![
            RemoteExecTargetSelector::Scalar(-42),
            RemoteExecTargetSelector::Object { creator: 3, id: 99 },
            RemoteExecTargetSelector::Group { creator: 7, id: 123 },
            RemoteExecTargetSelector::Array(vec![]),
        ]);
        let mut encoded = encode_remote_exec_target_selector(&sel).unwrap();
        assert_eq!(decode_remote_exec_target_selector(&encoded), Some(sel.clone()));

        // Trailing bytes are ignored, matching C++.
        encoded.extend_from_slice(&[0xde, 0xad, 0xbe, 0xef]);
        assert_eq!(decode_remote_exec_target_selector(&encoded), Some(sel));

        // Invalid kind, truncated buffer.
        assert_eq!(decode_remote_exec_target_selector(&[]), None);
        assert_eq!(decode_remote_exec_target_selector(&0_i32.to_le_bytes()), None);
        assert_eq!(decode_remote_exec_target_selector(&9_i32.to_le_bytes()), None);

        // Oversized array (> 256).
        let big = RemoteExecTargetSelector::Array(
            (0..=MAX_REMOTE_EXEC_TARGET_ARRAY_COUNT)
                .map(|i| RemoteExecTargetSelector::Scalar(i as i32))
                .collect(),
        );
        assert_eq!(encode_remote_exec_target_selector(&big), None);
        let mut raw_big = Vec::new();
        raw_big.extend_from_slice(&3_i32.to_le_bytes());
        raw_big.extend_from_slice(&257_i32.to_le_bytes());
        assert_eq!(decode_remote_exec_target_selector(&raw_big), None);

        // Negative array count.
        let mut raw_neg = Vec::new();
        raw_neg.extend_from_slice(&3_i32.to_le_bytes());
        raw_neg.extend_from_slice(&(-1_i32).to_le_bytes());
        assert_eq!(decode_remote_exec_target_selector(&raw_neg), None);

        // Depth == MAX_REMOTE_EXEC_TARGET_ARRAY_DEPTH succeeds; +1 fails.
        let mut ok_depth = RemoteExecTargetSelector::Scalar(1);
        for _ in 0..MAX_REMOTE_EXEC_TARGET_ARRAY_DEPTH {
            ok_depth = RemoteExecTargetSelector::Array(vec![ok_depth]);
        }
        let enc_ok = encode_remote_exec_target_selector(&ok_depth).unwrap();
        assert_eq!(decode_remote_exec_target_selector(&enc_ok), Some(ok_depth.clone()));

        let too_deep = RemoteExecTargetSelector::Array(vec![ok_depth]);
        assert_eq!(encode_remote_exec_target_selector(&too_deep), None);
    }

    #[test]
    fn net_transport_message_age_edge_cases() {
        let neg = compute_net_transport_message_age(100, 200);
        assert!(neg.is_negative);
        assert!(!neg.is_overflow);
        assert_eq!(neg.age_sec, 0.0);

        let zero = compute_net_transport_message_age(500, 500);
        assert!(!zero.is_negative);
        assert!(!zero.is_overflow);
        assert_eq!(zero.age_sec, 0.0);

        let boundary = compute_net_transport_message_age(200_000_000, 0);
        assert!(!boundary.is_negative);
        assert!(!boundary.is_overflow);
        assert_eq!(boundary.age_sec, 1.0e-6_f32 * 200_000_000_f32);

        let over = compute_net_transport_message_age(200_000_001, 0);
        assert!(!over.is_negative);
        assert!(over.is_overflow);
        assert_eq!(over.age_sec, 1.0e-6_f32 * 200_000_001_f32);

        // u32 wraparound of delta when cast to unsigned in C++.
        let delta: u64 = (1_u64 << 32) + 42;
        let wrap = compute_net_transport_message_age(delta, 0);
        assert!(wrap.is_overflow);
        assert_eq!(wrap.age_sec, 1.0e-6_f32 * 42.0_f32);
    }

    #[test]
    fn player_validation_policy_edge_cases() {
        // Matching request.
        assert_eq!(
            evaluate_net_transport_create_player_request(
                100, 110, 1, b"ModA", b"V1", b"secret", 100, 110, b"moda", b"v1", b"secret", 32,
            ),
            CONNECT_RESULT_OK
        );

        // Version too low on request.
        assert_eq!(
            evaluate_net_transport_create_player_request(
                100, 110, 0, b"", b"v1", b"", 100, 99, b"", b"v1", b"", 32,
            ),
            CONNECT_RESULT_VERSION
        );

        // Session actualVersion too low for request requiredVersion.
        assert_eq!(
            evaluate_net_transport_create_player_request(
                100, 105, 0, b"", b"v1", b"", 106, 120, b"", b"v1", b"", 32,
            ),
            CONNECT_RESULT_VERSION
        );

        // Mod mismatch only matters when (equal_mod_required & 1) != 0.
        assert!(!is_net_transport_create_player_version_or_mod_mismatch(
            100, 100, 2, b"ModA", b"v1", 100, 100, b"ModB", b"v1",
        ));
        assert!(is_net_transport_create_player_version_or_mod_mismatch(
            100, 100, 3, b"ModA", b"v1", 100, 100, b"ModB", b"v1",
        ));

        // Password mismatch and bounded strncmp cap.
        assert_eq!(
            evaluate_net_transport_create_player_request(
                100, 100, 0, b"", b"v1", b"abcdef", 100, 100, b"", b"v1", b"abcxyz", 3,
            ),
            CONNECT_RESULT_OK
        );
        assert_eq!(
            evaluate_net_transport_create_player_request(
                100, 100, 0, b"", b"v1", b"abcdef", 100, 100, b"", b"v1", b"abcxyz", 4,
            ),
            CONNECT_RESULT_PASSWORD
        );
    }

    #[test]
    fn session_policy_full_and_fallback_name() {
        assert!(!is_net_transport_session_full(0, 100));
        assert!(!is_net_transport_session_full(-5, 100));
        assert!(is_net_transport_session_full(2, 1));
        assert!(!is_net_transport_session_full(2, 0));
        assert!(is_net_transport_session_full(1, 0));
        // u32 wraparound: user_count = u32::MAX -> wrapping_add(2) = 1.
        assert!(!is_net_transport_session_full(2, u32::MAX));

        let mut buf = [0u8; 8];
        let n1 = build_net_transport_session_name_fallback(b"init", b"myhost", &mut buf);
        assert_eq!(&buf[..n1], b"myhost");
        assert_eq!(buf[n1], 0);

        let n2 = build_net_transport_session_name_fallback(b"long_init_name", b"", &mut buf);
        assert_eq!(&buf[..n2], b"long_in");
        assert_eq!(buf[7], 0);

        assert_eq!(build_net_transport_session_name_fallback(b"a", b"b", &mut []), 0);
    }

    #[test]
    fn session_packet_state_helpers() {
        let mut actual_version = 10;
        let mut required_version = 9;
        let mut game_state = 3;
        let mut max_players = 16;
        let mut num_players = 5;
        let mut password = 1_i16;
        let mut port = 2302_i16;
        let mut equal_mod_required = 1_i16;
        let mut name = [b'x'; LEN_SESSION_NAME];
        let mut mission = [b'y'; LEN_MISSION_NAME];
        let mut mod_buf = [b'z'; MOD_LENGTH];
        let mut version_tag = [b'w'; VERSION_TAG_LENGTH];

        reset_session_packet(
            &mut actual_version,
            &mut required_version,
            &mut game_state,
            &mut max_players,
            &mut num_players,
            &mut password,
            &mut port,
            &mut equal_mod_required,
            &mut name,
            &mut mission,
            &mut mod_buf,
            &mut version_tag,
        );
        assert_eq!(
            (
                actual_version,
                required_version,
                game_state,
                max_players,
                num_players,
                password,
                port,
                equal_mod_required,
            ),
            (0, 0, 0, 0, 0, 0, 0, 0)
        );
        assert_eq!((name[0], mission[0], mod_buf[0], version_tag[0]), (0, 0, 0, 0));

        // Fill buffers with sentinel to verify strncpy zero-padding.
        name.fill(0xAA);
        mod_buf.fill(0xBB);
        version_tag.fill(0xCC);
        mission.fill(0xDD);

        let long_name = [b'N'; LEN_SESSION_NAME + 10];
        init_session_packet(
            &mut actual_version,
            &mut required_version,
            &mut game_state,
            &mut max_players,
            &mut num_players,
            &mut password,
            &mut port,
            &mut equal_mod_required,
            &mut name,
            &mut mission,
            &mut mod_buf,
            &mut version_tag,
            199,
            196,
            true,
            32,
            true,
            2305,
            &long_name,
            b"@mod1;@mod2",
            b"1.99",
        );
        assert_eq!((actual_version, required_version, equal_mod_required), (199, 196, 1));
        assert_eq!((max_players, num_players, password, port, game_state), (32, 0, 1, 2305, 0));
        assert!(name[..LEN_SESSION_NAME - 1].iter().all(|&b| b == b'N'));
        assert_eq!(name[LEN_SESSION_NAME - 1], 0);
        assert_eq!(&mod_buf[..11], b"@mod1;@mod2");
        assert!(mod_buf[11..].iter().all(|&b| b == 0));
        assert_eq!(&version_tag[..4], b"1.99");
        assert!(version_tag[4..].iter().all(|&b| b == 0));
        assert_eq!(mission[0], 0);

        mission.fill(0xEE);
        update_session_packet_description(&mut game_state, &mut mission, 7, b"co10_test");
        assert_eq!(game_state, 7);
        assert_eq!(&mission[..9], b"co10_test");
        assert!(mission[9..].iter().all(|&b| b == 0));

        apply_session_player_delta(&mut num_players, 3);
        assert_eq!(num_players, 3);
        apply_session_player_delta(&mut num_players, -10);
        assert_eq!(num_players, 0);
    }

    #[test]
    fn terminate_session_packet_roundtrip_and_fallback() {
        let pkt = build_terminate_session_packet(NTR_BANNED);
        assert_eq!(&pkt[0..4], &MAGIC_TERMINATE_SESSION.to_le_bytes());
        assert_eq!(&pkt[4..8], &NTR_BANNED.to_le_bytes());
        assert_eq!(parse_terminate_reason(&pkt), NTR_BANNED);

        // Short / empty buffers fall back to NTR_OTHER.
        assert_eq!(parse_terminate_reason(&[]), NTR_OTHER);
        assert_eq!(parse_terminate_reason(&[0, 1, 2, 3, 4, 5, 6]), NTR_OTHER);

        // Arbitrary magic is ignored by ParseNetTransportTerminateReason (matches C++).
        let custom = [0, 0, 0, 0, NTR_KICKED as u8, 0, 0, 0, 0xFF];
        assert_eq!(parse_terminate_reason(&custom), NTR_KICKED);
    }

    #[test]
    fn client_handshake_helpers_and_wraparound() {
        let now = 10_000_000_u64;
        let timeout = compute_net_transport_handshake_timeout(now);
        assert_eq!(timeout, now + 8_000_000);
        assert_eq!(compute_net_transport_handshake_next_retry(now), now + 2_000_000);
        assert_eq!(compute_net_transport_handshake_elapsed_seconds(now, timeout), 0.0);
        assert_eq!(compute_net_transport_handshake_elapsed_seconds(now + 1_500_000, timeout), 1.5);

        // Wraparound near u64::MAX.
        let near_max = u64::MAX - 100;
        let t_wrap = compute_net_transport_handshake_timeout(near_max);
        assert_eq!(
            compute_net_transport_handshake_elapsed_seconds(near_max.wrapping_add(500), t_wrap),
            1.0e-6_f64 * 500.0_f64
        );

        assert!(should_continue_net_transport_handshake_wait(CONNECT_RESULT_NONE, now, timeout));
        assert!(!should_continue_net_transport_handshake_wait(
            CONNECT_RESULT_NONE,
            timeout,
            timeout
        ));
        assert!(!should_continue_net_transport_handshake_wait(CONNECT_RESULT_OK, now, timeout));

        let mut ack = CONNECT_RESULT_NONE;
        let mut pno = -1;
        assert!(try_apply_net_transport_ack_player(CONNECT_RESULT_OK, 7, &mut ack, &mut pno));
        assert_eq!((ack, pno), (CONNECT_RESULT_OK, 7));
        // Second apply must be ignored.
        assert!(!try_apply_net_transport_ack_player(CONNECT_RESULT_ERROR, 99, &mut ack, &mut pno));
        assert_eq!((ack, pno), (CONNECT_RESULT_OK, 7));

        assert_eq!(
            resolve_net_transport_handshake_result(CONNECT_RESULT_NONE),
            CONNECT_RESULT_ERROR
        );
        assert_eq!(resolve_net_transport_handshake_result(CONNECT_RESULT_OK), CONNECT_RESULT_OK);
        assert_eq!(
            resolve_net_transport_handshake_result(CONNECT_RESULT_PASSWORD),
            CONNECT_RESULT_PASSWORD
        );
    }

    #[test]
    fn enum_request_helpers_and_wraparound() {
        let ports = build_net_transport_enum_port_list(2302);
        assert_eq!(ports.len(), NET_TRANSPORT_ENUM_PORTS_TO_TRY);
        assert_eq!(ports[0], 2302);
        assert_eq!(ports[1], 2314);
        assert_eq!(ports[14], 2302 + 14 * 12);

        // u16 wraparound near u16::MAX.
        let wrap = build_net_transport_enum_port_list(65530);
        assert_eq!(wrap[0], 65530);
        assert_eq!(wrap[1], 6u16);

        let req = build_net_transport_enum_request(-123456);
        assert_eq!(&req[0..4], &MAGIC_ENUM_REQUEST.to_le_bytes());
        assert_eq!(&req[4..8], &(-123456_i32).to_le_bytes());
    }

    #[test]
    fn enum_response_helpers_and_sizes() {
        assert!(!is_net_transport_enum_response_size(0));
        assert!(!is_net_transport_enum_response_size(SESSION_PACKET_1));
        assert!(is_net_transport_enum_response_size(SESSION_PACKET_2));
        assert!(is_net_transport_enum_response_size(SESSION_PACKET_3));
        assert!(is_net_transport_enum_response_size(SESSION_PACKET_4));
        assert!(!is_net_transport_enum_response_size(SESSION_PACKET_4 + 1));

        let mut base = [0u8; SESSION_PACKET_SIZE];
        base[SESSION_OFF_MOD..SESSION_OFF_MOD + MOD_LENGTH].fill(b'M');
        base[SESSION_OFF_EQUAL_MOD_REQUIRED..SESSION_OFF_EQUAL_MOD_REQUIRED + 2]
            .copy_from_slice(&3_i16.to_le_bytes());
        base[SESSION_OFF_VERSION_TAG..SESSION_OFF_VERSION_TAG + VERSION_TAG_LENGTH].fill(b'V');

        let built = build_net_transport_enum_response(&base, 0xfff1_e8ac, 77, 12);
        assert_eq!(u32::from_le_bytes(built[0..4].try_into().unwrap()), 0xfff1_e8ac);
        assert_eq!(
            i32::from_le_bytes(
                built[SESSION_OFF_NUM_PLAYERS..SESSION_OFF_NUM_PLAYERS + 4].try_into().unwrap()
            ),
            12
        );
        assert_eq!(
            u32::from_le_bytes(
                built[SESSION_OFF_REQUEST..SESSION_OFF_REQUEST + 4].try_into().unwrap()
            ),
            77
        );

        let mut out_pkt = [0xAA_u8; SESSION_PACKET_SIZE];
        let mut out_mod = [0xBB_u8; MOD_LENGTH];
        let mut out_vtag = [0xCC_u8; VERSION_TAG_LENGTH];
        let mut eq = true;

        // Invalid size rejected without modifying outputs.
        assert!(!try_parse_net_transport_enum_response(
            &built[..100],
            &mut out_pkt,
            &mut out_mod,
            &mut out_vtag,
            &mut eq
        ));
        assert_eq!(out_pkt[0], 0xAA);

        // V2 packet leaves mod/versionTag zeroed and equalModRequired false.
        assert!(try_parse_net_transport_enum_response(
            &built[..SESSION_PACKET_2],
            &mut out_pkt,
            &mut out_mod,
            &mut out_vtag,
            &mut eq
        ));
        assert!(!eq);
        assert!(out_mod.iter().all(|&b| b == 0));
        assert!(out_vtag.iter().all(|&b| b == 0));

        // V3 packet parses mod and equalModRequired (bit 0) only.
        assert!(try_parse_net_transport_enum_response(
            &built[..SESSION_PACKET_3],
            &mut out_pkt,
            &mut out_mod,
            &mut out_vtag,
            &mut eq
        ));
        assert!(eq);
        assert!(out_mod[..MOD_LENGTH - 1].iter().all(|&b| b == b'M'));
        assert_eq!(out_mod[MOD_LENGTH - 1], 0);
        assert!(out_vtag.iter().all(|&b| b == 0));

        // V4 packet also parses versionTag with forced NUL terminator.
        assert!(try_parse_net_transport_enum_response(
            &built[..SESSION_PACKET_4],
            &mut out_pkt,
            &mut out_mod,
            &mut out_vtag,
            &mut eq
        ));
        assert!(eq);
        assert!(out_vtag[..VERSION_TAG_LENGTH - 1].iter().all(|&b| b == b'V'));
        assert_eq!(out_vtag[VERSION_TAG_LENGTH - 1], 0);

        // Ping calculation.
        assert_eq!(compute_net_transport_enum_ping_ms(50_000, 0), 0);
        assert_eq!(compute_net_transport_enum_ping_ms(50_500, 10_000), 40);
        assert_eq!(compute_net_transport_enum_ping_ms(10_999, 10_000), 0);
        // Wrapping subtraction when receive_time < request_time.
        let expected = (0_u64.wrapping_sub(1_000) / 1000) as u32;
        assert_eq!(compute_net_transport_enum_ping_ms(0, 1_000), expected);
    }

    #[test]
    fn player_handshake_packets_layout_and_padding() {
        let ack = build_ack_player_packet(CONNECT_RESULT_VERSION, -7);
        assert_eq!(&ack[0..4], &MAGIC_ACK_PLAYER.to_le_bytes());
        assert_eq!(&ack[4..8], &CONNECT_RESULT_VERSION.to_le_bytes());
        assert_eq!(&ack[8..12], &(-7_i32).to_le_bytes());

        let recon = build_reconnect_player_packet(42);
        assert_eq!(&recon[0..4], &MAGIC_RECONNECT_PLAYER.to_le_bytes());
        assert_eq!(&recon[4..8], &42_i32.to_le_bytes());

        let long_name = [b'P'; LEN_PLAYER_NAME + 10];
        let long_pass = [b'S'; LEN_PASSWORD_NAME + 10];
        let long_mod = [b'M'; MOD_LENGTH + 5];
        let long_vtag = [b'V'; VERSION_TAG_LENGTH + 5];
        let create = build_create_player_packet(
            0x1234_5678,
            &long_name,
            &long_pass,
            &long_mod,
            &long_vtag,
            199,
            196,
            true,
            -99,
        );
        assert_eq!(&create[0..4], &MAGIC_CREATE_PLAYER.to_le_bytes());
        assert_eq!(
            &create[CREATE_PLAYER_OFF_MAGIC_APP..CREATE_PLAYER_OFF_MAGIC_APP + 4],
            &0x1234_5678_i32.to_le_bytes()
        );
        assert!(create[CREATE_PLAYER_OFF_NAME..CREATE_PLAYER_OFF_NAME + LEN_PLAYER_NAME - 1]
            .iter()
            .all(|&b| b == b'P'));
        assert_eq!(create[CREATE_PLAYER_OFF_NAME + LEN_PLAYER_NAME - 1], 0);
        assert!(create
            [CREATE_PLAYER_OFF_PASSWORD..CREATE_PLAYER_OFF_PASSWORD + LEN_PASSWORD_NAME - 1]
            .iter()
            .all(|&b| b == b'S'));
        assert_eq!(create[CREATE_PLAYER_OFF_PASSWORD + LEN_PASSWORD_NAME - 1], 0);
        assert!(create[CREATE_PLAYER_OFF_MOD..CREATE_PLAYER_OFF_MOD + MOD_LENGTH - 1]
            .iter()
            .all(|&b| b == b'M'));
        assert_eq!(create[CREATE_PLAYER_OFF_MOD + MOD_LENGTH - 1], 0);
        assert_eq!(
            &create[CREATE_PLAYER_OFF_ACTUAL_VERSION..CREATE_PLAYER_OFF_ACTUAL_VERSION + 4],
            &199_i32.to_le_bytes()
        );
        assert_eq!(
            &create[CREATE_PLAYER_OFF_REQUIRED_VERSION..CREATE_PLAYER_OFF_REQUIRED_VERSION + 4],
            &196_i32.to_le_bytes()
        );
        assert_eq!(
            &create[CREATE_PLAYER_OFF_BOT_CLIENT..CREATE_PLAYER_OFF_BOT_CLIENT + 2],
            &1_i16.to_le_bytes()
        );
        assert_eq!(
            &create[CREATE_PLAYER_OFF_UNIQUE_ID..CREATE_PLAYER_OFF_UNIQUE_ID + 4],
            &(-99_i32).to_le_bytes()
        );
        assert!(create[CREATE_PLAYER_OFF_VERSION_TAG
            ..CREATE_PLAYER_OFF_VERSION_TAG + VERSION_TAG_LENGTH - 1]
            .iter()
            .all(|&b| b == b'V'));
        assert_eq!(create[CREATE_PLAYER_OFF_VERSION_TAG + VERSION_TAG_LENGTH - 1], 0);
    }

    #[test]
    fn player_queue_helpers_and_truncation() {
        let req =
            build_create_player_packet(7, b"Alice", b"pw", b"@core", b"2.00", 200, 195, true, 123);
        let mut out_player = -1;
        let mut out_bot = false;
        let mut out_name = [0xAA_u8; CREATE_PLAYER_INFO_NAME_LENGTH];
        let mut out_mod = [0xBB_u8; MOD_LENGTH];
        let mut out_vtag = [0xCC_u8; VERSION_TAG_LENGTH];
        build_net_transport_create_player_info(
            9,
            &req,
            &mut out_player,
            &mut out_bot,
            &mut out_name,
            &mut out_mod,
            &mut out_vtag,
        );
        assert_eq!(out_player, 9);
        assert!(out_bot);
        assert_eq!(&out_name[..5], b"Alice");
        assert!(out_name[5..].iter().all(|&b| b == 0));
        assert_eq!(&out_mod[..5], b"@core");
        assert!(out_mod[5..].iter().all(|&b| b == 0));
        assert_eq!(&out_vtag[..4], b"2.00");
        assert!(out_vtag[4..].iter().all(|&b| b == 0));

        assert!(!was_net_transport_create_player_name_truncated(b"Alice\0ignored", &out_name));
        assert!(was_net_transport_create_player_name_truncated(b"Alice2", &out_name));
        assert_eq!(build_net_transport_delete_player_info(17), 17);
    }

    #[test]
    fn token_bucket_configure_consume_and_wraparound() {
        let mut b = TokenBucket::default();
        b.configure(2.0, 3.0);
        assert!(!b.initialized);
        assert_eq!(b.tokens, 3.0);

        // First call initializes last_ms and consumes 1 token from burst.
        assert!(b.try_consume(1000));
        assert!(b.initialized);
        assert_eq!(b.last_ms, 1000);
        assert_eq!(b.tokens, 2.0);

        assert!(b.try_consume(1000));
        assert!(b.try_consume(1000));
        assert!(!b.try_consume(1000));
        assert_eq!(b.tokens, 0.0);

        // 500ms at 2/sec = 1 token.
        assert!(b.try_consume(1500));
        assert!(!b.try_consume(1500));

        // 32-bit timestamp wraparound across u32::MAX.
        b.configure(1.0, 2.0);
        assert!(b.try_consume(u32::MAX - 400));
        assert!(b.try_consume(u32::MAX - 400));
        assert!(!b.try_consume(u32::MAX - 400));
        // 1000ms later (wrapping past 0 to 599).
        assert!(b.try_consume(599));
        assert!(!b.try_consume(599));

        // Burst cap prevents over-accumulation.
        assert!(b.try_consume(100_000));
        assert_eq!(b.tokens, 1.0);

        // Zero burst never allows consumption.
        b.configure(10.0, 0.0);
        assert!(!b.try_consume(1000));
        assert!(!b.try_consume(5000));

        // NaN rate poisons tokens and returns false.
        b.configure(f64::NAN, 2.0);
        assert!(!b.try_consume(1000));
        assert!(b.tokens.is_nan());
    }

    #[test]
    fn wire_bounds_predicates_and_edge_cases() {
        assert!(wire_valid_count(0, 0));
        assert!(wire_valid_count(5, 5));
        assert!(!wire_valid_count(-1, 5));
        assert!(!wire_valid_count(6, 5));
        assert!(!wire_valid_count(0, -1));

        assert!(wire_valid_length(0, 10));
        assert!(wire_valid_length(10, 10));
        assert!(!wire_valid_length(-1, 10));
        assert!(!wire_valid_length(11, 10));

        assert!(wire_mul_fits_int(0, 1));
        assert!(wire_mul_fits_int(i32::MAX, 1));
        assert!(!wire_mul_fits_int(i32::MAX, 2));
        assert!(!wire_mul_fits_int(-1, 4));
        assert!(!wire_mul_fits_int(4, 0));
        assert!(!wire_mul_fits_int(4, -2));

        assert!(wire_range_in_bounds(0, 0, 0));
        assert!(wire_range_in_bounds(5, 5, 10));
        assert!(!wire_range_in_bounds(5, 6, 10));
        assert!(!wire_range_in_bounds(i32::MAX, 1, i32::MAX));
        assert!(!wire_range_in_bounds(-1, 0, 10));
        assert!(!wire_range_in_bounds(0, -1, 10));
        assert!(!wire_range_in_bounds(0, 0, -1));

        assert_eq!(wire_trailing_element_count(100, 12, 8), 11);
        assert_eq!(wire_trailing_element_count(11, 12, 8), 0);
        assert_eq!(wire_trailing_element_count(100, 12, 0), 0);
        assert_eq!(wire_trailing_element_count(100, 12, -4), 0);

        // SerialWithinSpan with wraparound across u32::MAX.
        assert!(wire_serial_within_span(10, 5, 15, 0));
        assert!(wire_serial_within_span(20, 5, 15, 5));
        assert!(!wire_serial_within_span(21, 5, 15, 5));
        assert!(wire_serial_within_span(0, 5, 15, 5));
        assert!(!wire_serial_within_span(u32::MAX, 5, 15, 5));
        assert!(wire_serial_within_span(2, u32::MAX - 3, 5, 0));
        assert!(wire_serial_within_span(u32::MAX - 1, 2, 5, 4));
        assert!(!wire_serial_within_span(u32::MAX - 1, 2, 5, 3));

        assert!(wire_decode_count_fits(0, 0));
        assert!(wire_decode_count_fits(4, 4));
        assert!(!wire_decode_count_fits(-1, 4));
        assert!(!wire_decode_count_fits(5, 4));

        assert!(wire_segment_in_bounds(100, 4, 3, 75, 25));
        assert!(!wire_segment_in_bounds(100, 4, 4, 75, 25));
        assert!(!wire_segment_in_bounds(100, 4, -1, 0, 10));
        assert!(!wire_segment_in_bounds(100, 4, 0, 80, 25));
        assert!(!wire_segment_in_bounds(-1, 4, 0, 0, 0));
        assert!(!wire_segment_in_bounds(100, 0, 0, 0, 0));

        assert!(wire_valid_identifier(b"a", 1));
        assert!(wire_valid_identifier(b"_foo_Bar123", 11));
        assert!(wire_valid_identifier(b"abc\0!invalid", 3));
        assert!(!wire_valid_identifier(b"", 10));
        assert!(!wire_valid_identifier(b"\0abc", 10));
        assert!(!wire_valid_identifier(b"abc", 0));
        assert!(!wire_valid_identifier(b"abc", -1));
        assert!(!wire_valid_identifier(b"1abc", 10));
        assert!(!wire_valid_identifier(b"abcd", 3));
        assert!(!wire_valid_identifier(b"ab-c", 10));
    }

    #[test]
    fn session_catalog_helpers_and_edge_cases() {
        let ips = [0x0102_0304_u32, 0x0506_0708, 0x0102_0304];
        let ports = [2302_u16, 2302, 2314];
        let last_times = [100_u32, 200, 195];

        assert_eq!(session_catalog_find_by_endpoint(&ips, &ports, 0x0102_0304, 2302), 0);
        assert_eq!(session_catalog_find_by_endpoint(&ips, &ports, 0x0102_0304, 2314), 2);
        assert_eq!(session_catalog_find_by_endpoint(&ips, &ports, 0x0102_0304, 2315), -1);
        assert_eq!(session_catalog_find_by_endpoint(&[], &[], 0, 0), -1);

        // First matching entry wins even if it is stale (matches C++ early return).
        assert!(!session_catalog_has_recent_port_candidate(
            &ips,
            &ports,
            &last_times,
            0x0102_0304,
            2302,
            12,
            15,
            200,
            10,
        ));
        // Starting at 2314 matches index 2 (age = 5 < 10).
        assert!(session_catalog_has_recent_port_candidate(
            &ips,
            &ports,
            &last_times,
            0x0102_0304,
            2314,
            12,
            15,
            200,
            10,
        ));
        // Off-stride port does not match.
        assert!(!session_catalog_has_recent_port_candidate(
            &ips,
            &ports,
            &last_times,
            0x0102_0304,
            2303,
            12,
            15,
            200,
            10,
        ));
        // Zero interval never matches and does not divide by zero.
        assert!(!session_catalog_has_recent_port_candidate(
            &ips,
            &ports,
            &last_times,
            0x0102_0304,
            2302,
            0,
            15,
            100,
            10,
        ));

        // RemoveExpired age predicate with wraparound.
        assert!(!session_catalog_is_expired(100, 110, 10));
        assert!(session_catalog_is_expired(100, 111, 10));
        assert!(!session_catalog_is_expired(u32::MAX - 4, 5, 10));
        assert!(session_catalog_is_expired(u32::MAX - 4, 6, 10));

        // Ping EMA: (3 * old + new + 2) >> 2.
        assert_eq!(session_catalog_update_ping_ema(0, 0), 0);
        assert_eq!(session_catalog_update_ping_ema(0, 2), 1);
        assert_eq!(session_catalog_update_ping_ema(100, 100), 100);
        assert_eq!(session_catalog_update_ping_ema(40, 80), 50);
        assert_eq!(session_catalog_update_ping_ema(40, 41), 40);
        assert_eq!(session_catalog_update_ping_ema(40, 42), 41);
    }

    #[test]
    fn net_transport_address_decode_and_loopback() {
        assert_eq!(decode_net_transport_url_address(b"10.0.0.1", 2302), (&b"10.0.0.1"[..], 2302));
        assert_eq!(
            decode_net_transport_url_address(b"10.0.0.1:2314", 2302),
            (&b"10.0.0.1"[..], 2314)
        );
        // Uses last colon (`strrchr`), skips leading ASCII whitespace, stops at non-digit.
        assert_eq!(
            decode_net_transport_url_address(b"[::1]: +2305abc", 2302),
            (&b"[::1]"[..], 2305)
        );
        assert_eq!(decode_net_transport_url_address(b"host:-12", 2302), (&b"host"[..], -12));
        assert_eq!(decode_net_transport_url_address(b"host:notanum", 2302), (&b"host"[..], 0));
        assert_eq!(
            decode_net_transport_url_address(b"host:\0ignored:999", 2302),
            (&b"host"[..], 0)
        );
        assert_eq!(decode_net_transport_url_address(b":8080", 2302), (&b""[..], 8080));

        let mut buf = [0xAA_u8; 32];
        assert_eq!(format_default_loopback_address(2302, &mut buf), 14);
        assert_eq!(&buf[..15], b"127.0.0.1:2302\0");

        let mut small = [0xAA_u8; 6];
        assert_eq!(format_default_loopback_address(2302, &mut small), 5);
        assert_eq!(&small, b"127.0\0");

        let mut empty = [];
        assert_eq!(format_default_loopback_address(2302, &mut empty), 0);
    }

    #[test]
    fn client_session_age_and_termination_state() {
        assert_eq!(read_net_transport_client_last_msg_age_reported(1_500_000, 500_000), 1.0_f32);
        assert_eq!(
            read_net_transport_client_last_msg_age_reported(0, u64::MAX),
            1.0e-6_f32 * 1.0_f32
        );
        assert_eq!(read_net_transport_client_last_msg_age_reported(100, 100), 0.0_f32);

        // Bot is not terminated even if channel dropped.
        let (mut term, mut why) = (false, NTR_OTHER as i32);
        assert!(!update_net_transport_client_dropped_state(
            true,
            true,
            &mut term,
            &mut why,
            NTR_TIMEOUT as i32
        ));
        assert!(!term);
        assert_eq!(why, NTR_OTHER as i32);

        // Non-bot with dropped channel transitions to terminated/timeout.
        assert!(update_net_transport_client_dropped_state(
            false,
            true,
            &mut term,
            &mut why,
            NTR_TIMEOUT as i32
        ));
        assert!(term);
        assert_eq!(why, NTR_TIMEOUT as i32);

        // Missing channel returns true without mutating state.
        let (mut term2, mut why2) = (false, NTR_OTHER as i32);
        assert!(read_net_transport_client_session_terminated(
            false,
            false,
            false,
            &mut term2,
            &mut why2,
            NTR_TIMEOUT as i32
        ));
        assert!(!term2);
        assert_eq!(why2, NTR_OTHER as i32);

        // Present channel delegates to dropped-state logic.
        assert!(!read_net_transport_client_session_terminated(
            true,
            false,
            false,
            &mut term2,
            &mut why2,
            NTR_TIMEOUT as i32
        ));
        assert!(read_net_transport_client_session_terminated(
            true,
            false,
            true,
            &mut term2,
            &mut why2,
            NTR_TIMEOUT as i32
        ));
        assert!(term2);
        assert_eq!(why2, NTR_TIMEOUT as i32);
    }

    #[test]
    fn find_pending_create_player_cases() {
        assert_eq!(find_net_transport_pending_create_player(&[], 7), -1);
        assert_eq!(find_net_transport_pending_create_player(&[3, 7, 9, 7], 7), 1);
        assert_eq!(find_net_transport_pending_create_player(&[3, 7, 9], 9), 2);
        assert_eq!(find_net_transport_pending_create_player(&[3, 7, 9], 42), -1);
    }

    #[test]
    fn http_test_rewrite_valid_cases() {
        assert!(is_http_test_rewrite_valid(b"http://example.com/a", b"http://127.0.0.1:8080/a"));
        assert!(is_http_test_rewrite_valid(b"https://example.com/a", b"http://localhost:3000"));
        assert!(is_http_test_rewrite_valid(b"https://example.com", b"http://[::1]:9000/x"));
        assert!(!is_http_test_rewrite_valid(b"ftp://example.com", b"http://127.0.0.1:8080"));
        assert!(!is_http_test_rewrite_valid(b"HTTP://example.com", b"http://127.0.0.1:8080"));
        assert!(!is_http_test_rewrite_valid(b"http://example.com", b"https://127.0.0.1:8080"));
        assert!(!is_http_test_rewrite_valid(b"http://example.com", b"http://127.0.0.1/no-port"));
        assert!(!is_http_test_rewrite_valid(b"", b""));
    }

    #[test]
    fn client_control_message_dispatch_and_sizes() {
        let mut ack = CONNECT_RESULT_NONE;
        let mut pno = -1;
        let mut term = false;
        let mut why = NTR_OTHER as i32;

        // AckPlayerPacket with wrong length fails without mutating state.
        let ack_pkt = build_ack_player_packet(CONNECT_RESULT_OK, 42);
        assert!(!try_handle_net_transport_client_control_message(
            MAGIC_ACK_PLAYER,
            &ack_pkt[..11],
            &mut ack,
            &mut pno,
            &mut term,
            &mut why,
        ));
        assert_eq!((ack, pno, term, why), (CONNECT_RESULT_NONE, -1, false, NTR_OTHER as i32));

        // Valid AckPlayerPacket applies once.
        assert!(try_handle_net_transport_client_control_message(
            MAGIC_ACK_PLAYER,
            &ack_pkt,
            &mut ack,
            &mut pno,
            &mut term,
            &mut why,
        ));
        assert_eq!((ack, pno, term), (CONNECT_RESULT_OK, 42, false));

        // Second AckPlayerPacket is ignored.
        let ack_pkt2 = build_ack_player_packet(CONNECT_RESULT_ERROR, 99);
        assert!(!try_handle_net_transport_client_control_message(
            MAGIC_ACK_PLAYER,
            &ack_pkt2,
            &mut ack,
            &mut pno,
            &mut term,
            &mut why,
        ));
        assert_eq!((ack, pno), (CONNECT_RESULT_OK, 42));

        // TerminateSessionPacket sets terminated + parsed reason.
        let term_pkt = build_terminate_session_packet(NTR_KICKED);
        assert!(try_handle_net_transport_client_control_message(
            MAGIC_TERMINATE_SESSION,
            &term_pkt,
            &mut ack,
            &mut pno,
            &mut term,
            &mut why,
        ));
        assert!(term);
        assert_eq!(why, NTR_KICKED as i32);

        // Short TerminateSessionPacket still terminates with NTR_OTHER.
        let mut term2 = false;
        let mut why2 = NTR_BANNED as i32;
        assert!(try_handle_net_transport_client_control_message(
            MAGIC_TERMINATE_SESSION,
            &[1, 2, 3],
            &mut ack,
            &mut pno,
            &mut term2,
            &mut why2,
        ));
        assert!(term2);
        assert_eq!(why2, NTR_OTHER as i32);

        // Unknown magic returns false without mutating state.
        let mut term3 = false;
        let mut why3 = NTR_TIMEOUT as i32;
        assert!(!try_handle_net_transport_client_control_message(
            0x1234_5678,
            &term_pkt,
            &mut ack,
            &mut pno,
            &mut term3,
            &mut why3,
        ));
        assert!(!term3);
        assert_eq!(why3, NTR_TIMEOUT as i32);
    }

    #[test]
    fn player_ack_response_meta_flags() {
        let ok = build_player_ack_response_meta(true, 0x1000, 0x0001, 0x0002);
        assert_eq!(
            ok,
            PlayerAckResponseMeta { flags: 0x1001, set_distant: false, check_connectivity: true }
        );

        let fail = build_player_ack_response_meta(false, 0x1000, 0x0001, 0x0002);
        assert_eq!(
            fail,
            PlayerAckResponseMeta { flags: 0x1002, set_distant: true, check_connectivity: false }
        );

        let overlap = build_player_ack_response_meta(true, 0xFFFF, 0x0000, 0x0000);
        assert_eq!(overlap.flags, 0xFFFF);
        assert!(!overlap.set_distant);
        assert!(overlap.check_connectivity);
    }

    #[test]
    fn channel_metrics_conversions_and_wrapping() {
        let m = convert_channel_metrics(12_345, 9_999, 500, 0, -1, 2, 1_500_000, 2_000_000);
        assert_eq!(m.latency_avg_ms, 12);
        assert_eq!(m.latency_act_ms, 9);
        assert_eq!(m.latency_min_ms, 0);
        assert_eq!(m.throughput_grow_mode, b'c');
        assert_eq!(m.throughput_ping_mode, b'b');
        assert_eq!(m.throughput_loss_mode, b'e');
        assert_eq!(m.ack_wait_avg_sec, 1.0e-6_f32 * 1_500_000.0_f32);
        assert_eq!(m.ack_wait_max_sec, 1.0e-6_f32 * 2_000_000.0_f32);

        // Wrapping grow modes including extreme i32 values.
        let w =
            convert_channel_metrics(u32::MAX, u32::MAX, 0, -100, i32::MIN, i32::MAX, 0, u32::MAX);
        assert_eq!(w.latency_avg_ms, (u32::MAX / 1000) as i32);
        assert_eq!(w.latency_act_ms, u32::MAX / 1000);
        assert_eq!(w.latency_min_ms, 0);
        assert_eq!(w.throughput_grow_mode, (-100_i32).wrapping_add(b'c' as i32) as u8);
        assert_eq!(w.throughput_ping_mode, i32::MIN.wrapping_add(b'c' as i32) as u8);
        assert_eq!(w.throughput_loss_mode, i32::MAX.wrapping_add(b'c' as i32) as u8);
        assert_eq!(w.ack_wait_avg_sec, 0.0);
        assert_eq!(w.ack_wait_max_sec, 1.0e-6_f32 * (u32::MAX as f32));
    }

    #[test]
    fn net_transport_message_send_helpers() {
        assert_eq!(build_net_transport_guaranteed_message_flags(false), MSG_VIM_FLAG);
        assert_eq!(
            build_net_transport_guaranteed_message_flags(true),
            MSG_VIM_FLAG | MSG_URGENT_FLAG
        );

        assert_eq!(build_net_transport_broadcast_message_flags(false, false), 0);
        assert_eq!(build_net_transport_broadcast_message_flags(true, false), MSG_VIM_FLAG);
        assert_eq!(build_net_transport_broadcast_message_flags(false, true), MSG_URGENT_FLAG);
        assert_eq!(
            build_net_transport_broadcast_message_flags(true, true),
            MSG_VIM_FLAG | MSG_URGENT_FLAG
        );

        assert_eq!(net_transport_max_guaranteed_payload(1024), 512);
        assert_eq!(net_transport_max_guaranteed_payload(512), 512);
        assert_eq!(net_transport_max_guaranteed_payload(256), 256);
        assert_eq!(net_transport_max_guaranteed_payload(0), 0);
        assert_eq!(net_transport_max_guaranteed_payload(-10), -10);

        // Single fragment (exact fit).
        let mut chunks = Vec::new();
        assert!(send_net_transport_message_fragments(512, 512, MSG_VIM_FLAG, |sz, fl| {
            chunks.push((sz, fl));
            true
        }));
        assert_eq!(chunks, vec![(512, MSG_VIM_FLAG | MSG_PART_FLAG | MSG_CLOSING_FLAG)]);

        // Multi-fragment with remainder.
        chunks.clear();
        assert!(send_net_transport_message_fragments(1200, 512, MSG_VIM_FLAG, |sz, fl| {
            chunks.push((sz, fl));
            true
        }));
        assert_eq!(
            chunks,
            vec![
                (512, MSG_VIM_FLAG | MSG_PART_FLAG),
                (512, MSG_VIM_FLAG | MSG_PART_FLAG),
                (176, MSG_VIM_FLAG | MSG_PART_FLAG | MSG_CLOSING_FLAG),
            ]
        );

        // Callback failure stops immediately.
        chunks.clear();
        assert!(!send_net_transport_message_fragments(1200, 512, MSG_URGENT_FLAG, |sz, fl| {
            chunks.push((sz, fl));
            chunks.len() < 2
        }));
        assert_eq!(chunks.len(), 2);

        // Non-positive buffer_size or max_message guarded safely.
        let mut called = false;
        assert!(!send_net_transport_message_fragments(0, 512, 0, |_, _| {
            called = true;
            true
        }));
        assert!(!send_net_transport_message_fragments(100, 0, 0, |_, _| {
            called = true;
            true
        }));
        assert!(!send_net_transport_message_fragments(-5, 512, 0, |_, _| {
            called = true;
            true
        }));
        assert!(!send_net_transport_message_fragments(100, -1, 0, |_, _| {
            called = true;
            true
        }));
        assert!(!called);
    }

    #[test]
    fn net_transport_fragment_action_classification() {
        let part = MSG_PART_FLAG as u32;
        let close = MSG_CLOSING_FLAG as u32;
        let urgent = MSG_URGENT_FLAG as u32;

        assert_eq!(
            classify_net_transport_fragment_action(0),
            NetTransportFragmentAction::PassThrough
        );
        assert_eq!(
            classify_net_transport_fragment_action(urgent | close),
            NetTransportFragmentAction::PassThrough
        );
        assert_eq!(
            classify_net_transport_fragment_action(part),
            NetTransportFragmentAction::NormalAppend
        );
        assert_eq!(
            classify_net_transport_fragment_action(part | close),
            NetTransportFragmentAction::NormalClose
        );
        assert_eq!(
            classify_net_transport_fragment_action(part | urgent),
            NetTransportFragmentAction::UrgentAppend
        );
        assert_eq!(
            classify_net_transport_fragment_action(part | urgent | close),
            NetTransportFragmentAction::UrgentClose
        );
    }

    #[test]
    fn net_transport_player_allocation_and_monitor_helpers() {
        assert_eq!(net_transport_create_player_slot_end(10, 5), 15);
        assert_eq!(net_transport_create_player_slot_end(i32::MAX, 1), i32::MIN);
        assert_eq!(net_transport_create_player_slot_end(0, 0), 0);

        assert_eq!(
            evaluate_net_transport_create_player_slot(15, 15, 10, 0),
            CONNECT_RESULT_SESSION_FULL
        );
        assert_eq!(
            evaluate_net_transport_create_player_slot(10, 15, 2, 1),
            CONNECT_RESULT_SESSION_FULL
        );
        assert_eq!(evaluate_net_transport_create_player_slot(10, 15, 2, 0), CONNECT_RESULT_OK);
        assert_eq!(evaluate_net_transport_create_player_slot(10, 15, 0, 100), CONNECT_RESULT_OK);
        assert_eq!(
            evaluate_net_transport_create_player_slot(10, 15, 2, u32::MAX),
            CONNECT_RESULT_OK
        );

        assert!(should_net_transport_destroy_dropped_player(5, 1, true));
        assert!(!should_net_transport_destroy_dropped_player(1, 1, true));
        assert!(!should_net_transport_destroy_dropped_player(5, 1, false));
        assert!(!should_net_transport_destroy_dropped_player(1, 1, false));
    }
}
