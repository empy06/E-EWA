//! Rules of a game on the network: votes, roles, missions and files sent in pieces, bandwidth per player,
//! and per-message dispatch authorization.
//!
//! C++ sources replaced/mirrored:
//! - `NetworkServerAuth.hpp` -> [`auth`]
//! - `NetworkCustomAssets.hpp`, mission cache paths (`NetworkMissionTransfer.cpp`), `GetRelUploadPath` -> [`paths`]
//! - `NetworkFileTransfer.hpp`, `ReceiveFileSegment`/`HasReceivedFileSegment`/`UnfinishedFileBytes`/
//!   `IsReceivingFile`/`DropUnfinishedFiles` (`NetworkMisc.cpp`), bulk raw mission segments
//!   (`NetworkMissionTransfer.hpp`), `RequestMissingMissionRawSegments` (`NetworkClient.cpp`) -> [`segments`]
//! - `Vote`, `Voting`, `Votings` (`NetworkMisc.cpp`, `NetworkImplServer.hpp`) -> [`votes`]
//! - Mission transfer & remote-exec target decisions (`NetworkMissionTransfer.hpp/.cpp`) -> [`mission`]
//! - Per-player bandwidth estimation (`NetworkServerMission.cpp`, `NetworkClientActions.cpp`) -> [`bandwidth`]
//! - Per-message auth classification (`NetworkServerDispatch.hpp/.cpp`) -> [`dispatch`]
//!
//! `NetworkMissionTransfer.hpp` functions **ported** (used by the game):
//! - `AreTrackedNetworkMissionFilesValid`, `BuildNetworkMissionBriefingErrorMessage`,
//!   `BuildNetworkMissionMissingAddonMessage`, `BuildNetworkMissionTransferBankPath`,
//!   `BuildNetworkMissionTransferCacheBasePath`, `BuildNetworkMissionTransferCachePboPath`,
//!   `BuildNetworkMissionTransferCachePboPathFromTransferPath`, `CollectNetworkMissionFileRecipients`,
//!   `DecodeNetworkMissionBulkRawPayload`, `DoesNetworkMissionFileMatchHeader`,
//!   `EncodeNetworkMissionBulkRawRequest`, `GetNetworkMissionBulkMissingScanLimit`,
//!   `GetNetworkMissionBulkRetransmitDelayMs`, `GetNetworkMissionBulkRetransmitSegmentLimit`,
//!   `MarkNetworkMissionBulkRequestedRange`, `MarkNetworkMissionBulkSegmentSeen`,
//!   `NetworkMissionHeaderTransferSize`, `RemoteExecTargetSelectorReplaysTo`,
//!   `SendNetworkMissionRawFileSegmentRange` (range calculation), `ShouldResetNetworkMissionTransferBank`,
//!   `ShouldWaitForNetworkMissionBulkRetransmit`, `WasNetworkMissionBulkSegmentRequested`.
//!   (`ValidateNetworkMissionFileOnDisk` and `BuildNetworkMissionTransferFailureMessage` stay in C++ because they
//!   perform filesystem I/O and `snprintf` formatting.)
//!
//! `NetworkMissionTransfer.hpp` functions **left out** (only called by unit tests, not by the game):
//! - `ApplyNetworkMissionAddonAvailability`, `ApplyNetworkMissionBriefingEntry`, `ApplyNetworkMissionBriefingStart`,
//!   `ApplyNetworkMissionClientStateUpdate`, `ApplyNetworkMissionDebriefingReassign`,
//!   `ApplyNetworkMissionFileValidityReport`, `ApplyNetworkMissionJipFastTrack`,
//!   `ApplyNetworkMissionLoadIslandEntry`, `ApplyNetworkMissionPlayEntry`,
//!   `ApplyNetworkMissionTransferReceiveOutcome`, `ApplyNetworkMissionTransferSegmentReceivePlan`,
//!   `ApplyReceivedNetworkMissionFilePlan`, `AreNetworkMissionBriefingPlayersReady`,
//!   `AreNetworkMissionDebriefingPlayersReady`, `AreNetworkMissionPlayPlayersFinished`,
//!   `BroadcastNetworkMissionPlayerRoleUpdate`, `BuildNetworkMissionBriefingReport`,
//!   `BuildNetworkMissionFileValidityReport`, `BuildNetworkMissionPlayHideBodies`,
//!   `BuildNetworkMissionTransferFailureReport`, `BuildNetworkMissionTransferSegmentReceivePlan`,
//!   `CanAssignUnlockedNetworkMissionRole`, `CanEnterNetworkMissionBriefing`,
//!   `CanEnterNetworkMissionLoadIsland`, `CanEnterNetworkMissionPlay`,
//!   `CanEnterNetworkMissionTransferState`, `CanSendNetworkMissionFileToPlayer`,
//!   `CanTrackNetworkMissionFilePlayer`, `ComputeNetworkMissionElapsedMs`,
//!   `ComputeNetworkMissionHideBodiesBudget`, `ComputeNetworkMissionStartTickFromElapsed`,
//!   `CountNetworkMissionConnectedHumanClients`, `EncodeNetworkMissionBulkRawSegment`,
//!   `FindNetworkMissionRolePlayerIndex`, `GetNetworkMissionBulkTransferSegmentCount`,
//!   `GetNetworkMissionTransferSegmentCount`, `MarkTrackedNetworkMissionFilePlayersValid`,
//!   `NormalizeNetworkMissionRequestedRolePlayer`, `SendNetworkMissionFastTrackStates`,
//!   `SendNetworkMissionFileSegmentToRecipients`, `SendNetworkMissionFileSegments`,
//!   `SendNetworkMissionRawFileSegments`, `ShouldFastTrackNetworkMissionJip`,
//!   `ShouldReportNetworkMissionBriefingLoadError`, `ShouldResetNetworkMissionValidityOnPrepareRole`,
//!   `ShouldSendNetworkMissionFileForFastTrack`.
//!
//! C++ fixes at `4ff23fd` matched here:
//! - `dd47570`: unfinished received files capped at `MAX_TRANSFER_BYTES + 64 MiB`; per-player server uploads
//!   capped at `64 * MaxCustomFileSize` and dropped on player destroy.
//! - `29c612d`: `Votings::check` copies and removes a satisfied vote before invoking the apply callback.

pub mod auth;
pub mod bandwidth;
pub mod dispatch;
pub mod mission;
pub mod paths;
pub mod segments;
pub mod votes;

#[cfg(test)]
mod tests {
    use super::mission::{remote_exec_target_replays_to, RemoteExecTarget};
    use super::segments::{apply_received_segment, segment, Piece, Received, Receiver};
    use super::votes::Votings;

    #[test]
    fn segment_math_and_progress() {
        assert_eq!(segment(2500, 1024, 2), (2048, 452));
        let (mut got, mut rcv, mut rem) = (false, 0, 2);
        assert!(!apply_received_segment(&mut got, 100, &mut rcv, &mut rem));
        assert!(got && rcv == 100 && rem == 1);
        assert!(!apply_received_segment(&mut got, 100, &mut rcv, &mut rem));
        assert!(rcv == 100 && rem == 1);

        let mut r = Receiver::new();
        assert_eq!(r.progress(), None);
        let p0 = Piece { total_size: 8, total_segments: 2, segment: 0, offset: 0, data: b"ABCD" };
        assert_eq!(r.receive(b"tmp/f.bin", &p0), Received::Partial);
        assert_eq!(r.progress(), Some((4, 8)));
        let p1 = Piece { total_size: 8, total_segments: 2, segment: 1, offset: 4, data: b"EFGH" };
        assert_eq!(r.receive(b"tmp/f.bin", &p1), Received::Complete(b"ABCDEFGH".to_vec()));
        assert_eq!(r.progress(), None);
    }

    #[test]
    fn remote_exec_group_and_array() {
        let target =
            RemoteExecTarget::Array(vec![RemoteExecTarget::Scalar(2), RemoteExecTarget::Group(42)]);
        assert!(remote_exec_target_replays_to(&target, 7, 1, &|id| if id == 42 { 7 } else { 0 }));
        assert!(!remote_exec_target_replays_to(&target, 8, 1, &|id| if id == 42 { 7 } else { 0 }));
    }

    #[test]
    fn votings_check_allows_reentrant_clear() {
        let mut v = Votings::new();
        assert!(v.add(b"a", 0.4, 1, Some(b"x"), false, &[1, 2]).is_some());
        assert!(v.add(b"b", 0.9, 1, Some(b"y"), false, &[1, 2]).is_none());
        assert!(v.add(b"c", 0.9, 1, Some(b"z"), false, &[1, 2]).is_none());
        let mut applied = Vec::new();
        v.check(&[1], |vs, vote| {
            applied.push(vote.id);
            vs.clear();
        });
        assert_eq!(applied.len(), 1);
        assert!(v.items().is_empty());
    }
}
