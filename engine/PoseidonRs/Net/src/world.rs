//! World networking leaf math:
//! - `NetworkObject::CalculateErrorCoef` (`engine/Poseidon/Network/Network.cpp`)
//! - `CalculateMinMaxAvg` (`engine/Poseidon/Network/NetworkServerSimulate.cpp`,
//!   `engine/Poseidon/Network/NetworkImplServer.hpp`)
//! - `NetworkFileTransfer` segment math (`engine/Poseidon/Network/NetworkFileTransfer.hpp`)
//! - `RemoteExecTargetSelector` binary codec (`engine/Poseidon/Network/NetworkScriptValueCodec.cpp`)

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
}
