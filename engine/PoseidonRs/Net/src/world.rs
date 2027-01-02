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
}
