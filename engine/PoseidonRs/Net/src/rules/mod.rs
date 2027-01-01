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
