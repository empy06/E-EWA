//! Mission transfer and remote-exec target decisions used by the game: `NetworkMissionTransfer.hpp` and
//! `NetworkMissionTransfer.cpp`.
//!
//! Functions only called by unit tests are intentionally left out; see the list in `rules/mod.rs`.

use poseidon_core::text::eq_ignore_case;

/// `DoesNetworkMissionFileMatchHeader`.
pub fn does_file_match_header(
    file_size: u64,
    file_crc: i32,
    expected_size_l: i32,
    expected_size_h: i32,
    expected_crc: i32,
) -> bool {
    expected_size_l == (file_size & 0xffff_ffff) as i32
        && expected_size_h == (file_size >> 32) as i32
        && expected_crc == file_crc
}

/// `NetworkMissionHeaderTransferSize`: combines low/high 32-bit sizes and saturates to `i32::MAX`.
pub fn header_transfer_size(file_size_l: i32, file_size_h: i32) -> i32 {
    let size = (u64::from(file_size_h as u32) << 32) | u64::from(file_size_l as u32);
    if size > i32::MAX as u64 {
        i32::MAX
    } else {
        size as i32
    }
}

/// `ShouldResetNetworkMissionTransferBank`.
pub fn should_reset_bank(segment_offset: i32) -> bool {
    segment_offset == 0
}

/// Minimal player view for mission file recipient and validity checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissionPlayer {
    pub dpid: i32,
    pub state: i32,
    pub mission_file_valid: bool,
    pub has_role: bool,
}

/// `CollectNetworkMissionFileRecipients`: returns the dpids of players that need the mission file.
pub fn collect_file_recipients(
    players: &[MissionPlayer],
    bot_client: i32,
    min_transfer_state: i32,
) -> Vec<i32> {
    players
        .iter()
        .filter(|p| p.dpid != bot_client && p.state >= min_transfer_state && !p.mission_file_valid)
        .map(|p| p.dpid)
        .collect()
}

/// `AreTrackedNetworkMissionFilesValid`: returns `(all_valid, tracked_count)`.
/// Stops early on the first invalid tracked player, keeping the count seen so far (matching C++).
pub fn are_tracked_files_valid(
    players: &[MissionPlayer],
    bot_client: i32,
    min_transfer_state: i32,
) -> (bool, i32) {
    let mut tracked = 0;
    for p in players {
        if p.dpid == bot_client || !p.has_role || p.state < min_transfer_state {
            continue;
        }
        tracked += 1;
        if !p.mission_file_valid {
            return (false, tracked);
        }
    }
    (true, tracked)
}

/// `RemoteExecTargetSelector` from `NetworkMissionTransfer.hpp`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteExecTarget {
    Scalar(i32),
    Object(i32),
    Group(i32),
    Array(Vec<RemoteExecTarget>),
    Other,
}

/// `RemoteExecTargetSelectorReplaysTo`.
pub fn remote_exec_target_replays_to(
    selector: &RemoteExecTarget,
    dpnid: i32,
    ai_player: i32,
    get_object_owner: &impl Fn(i32) -> i32,
) -> bool {
    match selector {
        RemoteExecTarget::Scalar(target) => {
            if *target == 2 {
                return false;
            }
            if *target > 0 {
                return *target == dpnid;
            }
            if *target < 0 && *target != -2 {
                return target.wrapping_neg() != dpnid;
            }
            true
        }
        RemoteExecTarget::Object(id) | RemoteExecTarget::Group(id) => {
            let owner = get_object_owner(*id);
            owner != 0 && owner != ai_player && owner == dpnid
        }
        RemoteExecTarget::Array(items) => items
            .iter()
            .any(|item| remote_exec_target_replays_to(item, dpnid, ai_player, get_object_owner)),
        RemoteExecTarget::Other => false,
    }
}

/// `BuildNetworkMissionTransferBankPath`: strips a trailing `.pbo` (ASCII case-insensitive).
pub fn mission_bank_path(transfer_path: &[u8]) -> Vec<u8> {
    match transfer_path.iter().rposition(|&c| c == b'.') {
        Some(dot) if eq_ignore_case(&transfer_path[dot..], b".pbo") => {
            transfer_path[..dot].to_vec()
        }
        _ => transfer_path.to_vec(),
    }
}

/// `BuildNetworkMissionBriefingErrorMessage`.
pub fn mission_briefing_error_message<'a>(
    load_error: &'a [u8],
    missing_addon: &'a [u8],
) -> &'a [u8] {
    if !load_error.is_empty() {
        load_error
    } else {
        missing_addon
    }
}

/// `BuildNetworkMissionMissingAddonMessage`.
pub fn mission_missing_addon_message(base: &[u8], missing_addons: &[&[u8]]) -> Vec<u8> {
    let mut out = base.to_vec();
    for (i, addon) in missing_addons.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(b", ");
        }
        out.extend_from_slice(addon);
    }
    out
}
