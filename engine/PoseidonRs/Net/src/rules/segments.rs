//! Files sent in pieces: `NetworkFileTransfer.hpp`, the receiving side of `NetworkComponent` in `NetworkMisc.cpp`
//! (`ReceiveFileSegment`, `HasReceivedFileSegment`), the pieces of missions sent as raw packets
//! (`NetworkMissionTransfer.hpp`) and what the client asks for again (`RequestMissingMissionRawSegments` in
//! `NetworkClient.cpp`).

use crate::message::{range_in_bounds, segment_in_bounds, valid_count};

/// `NetworkFileTransferSegmentSize`, also for missions sent as messages.
pub const SEGMENT_SIZE: i32 = 1024;
/// `NetworkMissionBulkTransferSegmentSize`: pieces of a mission sent as raw packets.
pub const BULK_SEGMENT_SIZE: i32 = 900;
/// `NetworkMissionBulkRetransmitMaxSegments`: the most pieces one request asks for.
pub const BULK_RETRANSMIT_MAX_SEGMENTS: i32 = 64;
/// `NetworkMissionBulkActiveRetransmitMaxSegments`: the same while pieces still come in.
pub const BULK_ACTIVE_RETRANSMIT_MAX_SEGMENTS: i32 = 8;
/// `NetworkMissionBulkInFlightSegmentGuard`: pieces that may still be on the way.
pub const BULK_IN_FLIGHT_SEGMENT_GUARD: i32 = 8;
/// `NetworkMissionBulkRetransmitDelayMs`.
pub const BULK_RETRANSMIT_DELAY_MS: u32 = 150;
/// `NetworkMissionBulkRepeatedRetransmitDelayMs`.
pub const BULK_REPEATED_RETRANSMIT_DELAY_MS: u32 = 1000;
/// `NetworkMissionBulkRawMagic`: "MPBO".
pub const BULK_RAW_MAGIC: i32 = 0x4d50_424f;
/// `kMaxTransferBytes` of `ReceiveFileSegment`.
pub const MAX_TRANSFER_BYTES: i32 = 256 * 1024 * 1024;
/// `kMaxUnfinishedBytes` of `ReceiveFileSegment`: the largest transfer plus 64 MiB.
pub const MAX_UNFINISHED_BYTES: i64 = MAX_TRANSFER_BYTES as i64 + 64 * 1024 * 1024;
/// Maximum number of unfinished uploads a single player may keep on the server.
pub const MAX_PLAYER_UNFINISHED_FILES: i64 = 64;
/// `kMaxTransferSegments` of `ReceiveFileSegment`, and the limit of `MarkNetworkMissionBulkSegmentSeen`.
pub const MAX_TRANSFER_SEGMENTS: i32 = 1024 * 1024;
/// `sizeof(NetworkMissionBulkRawHeader)`: seven `int`.
pub const BULK_RAW_HEADER_SIZE: usize = 28;

/// `GetNetworkFileTransferSegmentCount`.
///
/// DIVERGENCE: `totalSize + maxSegmentSize - 1` overflows in C++ for sizes near `INT_MAX`, which is undefined; the
/// compiled code wraps, and so does this.
pub fn segment_count(total_size: i32, max_segment_size: i32) -> i32 {
    if total_size <= 0 {
        return 0;
    }
    total_size.wrapping_add(max_segment_size).wrapping_sub(1) / max_segment_size
}

/// Where piece `index` of `SendNetworkFileTransferSegments` starts, and its size.
pub fn segment(total_size: i32, max_segment_size: i32, index: i32) -> (i32, i32) {
    let offset = index.wrapping_mul(max_segment_size);
    (offset, max_segment_size.min(total_size.wrapping_sub(offset)))
}

/// `ApplyReceivedNetworkFileTransferSegment`: counts a piece once. True once none is left.
pub fn apply_received_segment(
    received: &mut bool,
    segment_size: i32,
    received_bytes: &mut i32,
    remaining_segments: &mut i32,
) -> bool {
    if !*received {
        *received = true;
        *received_bytes = received_bytes.wrapping_add(segment_size);
        *remaining_segments -= 1;
    }
    *remaining_segments <= 0
}

/// One piece of a file, as `TransferFileMessage` has it.
#[derive(Clone, Copy, Debug)]
pub struct Piece<'a> {
    pub total_size: i32,
    pub total_segments: i32,
    pub segment: i32,
    pub offset: i32,
    pub data: &'a [u8],
}

impl Piece<'_> {
    fn data_size(&self) -> Option<i32> {
        i32::try_from(self.data.len()).ok()
    }
}

/// A file that is coming in: `ReceivingFile`.
#[derive(Clone, Debug, Default)]
pub struct ReceivingFile {
    pub name: Vec<u8>,
    pub segments: Vec<bool>,
    pub data: Vec<u8>,
    /// Bytes received, for statistics.
    pub received: i32,
}

/// What became of a piece: what `ReceiveFileSegment` returns before it writes the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Received {
    /// -1: the piece does not fit.
    Refused,
    /// 0: more is to come.
    Partial,
    /// The last piece: the file, which is no longer kept here. C++ writes it and returns +1, or -1 if that fails.
    Complete(Vec<u8>),
}

/// The files that `NetworkComponent` is receiving, in the order they began.
#[derive(Clone, Debug, Default)]
pub struct Receiver {
    files: Vec<ReceivingFile>,
}

fn receiving_file_starts_with(file_name: &[u8], prefix: &[u8], user_dir: &[u8]) -> bool {
    let starts_ci = |haystack: &[u8], needle: &[u8]| {
        haystack.len() >= needle.len()
            && poseidon_core::text::eq_ignore_case(&haystack[..needle.len()], needle)
    };
    if starts_ci(file_name, prefix) {
        return true;
    }
    let mut in_user = Vec::with_capacity(user_dir.len() + prefix.len());
    in_user.extend_from_slice(user_dir);
    in_user.extend_from_slice(prefix);
    starts_ci(file_name, &in_user)
}

/// Whether a server may accept a new unfinished upload segment for a player (`NetworkServerMsgOnMessage.cpp`).
pub fn server_upload_unfinished_allowed(
    is_receiving: bool,
    has_upload_dir: bool,
    unfinished_bytes: i64,
    total_size: i32,
    max_custom_file_size: i64,
) -> bool {
    if is_receiving || !has_upload_dir {
        return true;
    }
    let max_unfinished = MAX_PLAYER_UNFINISHED_FILES.saturating_mul(max_custom_file_size);
    unfinished_bytes.saturating_add(i64::from(total_size)) <= max_unfinished
}

impl Receiver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn files(&self) -> &[ReceivingFile] {
        &self.files
    }

    /// Bytes of unfinished files whose names start with `prefix` (ASCII case-insensitive), matching either
    /// directly or under `user_dir`. Empty `prefix` sums all unfinished files.
    pub fn unfinished_bytes(&self, prefix: &[u8], user_dir: &[u8]) -> i64 {
        let mut bytes: i64 = 0;
        for file in &self.files {
            if prefix.is_empty() || receiving_file_starts_with(&file.name, prefix, user_dir) {
                bytes = bytes.saturating_add(i64::try_from(file.data.len()).unwrap_or(i64::MAX));
            }
        }
        bytes
    }

    /// Whether a file with the exact resolved name `path` is currently being received.
    pub fn is_receiving(&self, path: &[u8]) -> bool {
        self.files.iter().any(|file| file.name == path)
    }

    /// Bytes received so far for the in-flight file with exact name `path`, if present.
    pub fn pending_bytes(&self, path: &[u8]) -> Option<i32> {
        self.files.iter().find(|file| file.name == path).map(|file| file.received)
    }

    /// Drops all unfinished files whose names start with `prefix` (ASCII case-insensitive), matching either
    /// directly or under `user_dir`.
    pub fn drop_unfinished(&mut self, prefix: &[u8], user_dir: &[u8]) {
        self.files.retain(|file| !receiving_file_starts_with(&file.name, prefix, user_dir));
    }

    /// `ReceiveFileSegment` for a piece of the file at `path`, after C++ put the user's folder before a path that
    /// [`crate::rules::paths::is_safe_transferred_asset_path`] accepts.
    pub fn receive(&mut self, path: &[u8], piece: &Piece) -> Received {
        let Some(size) = piece.data_size() else { return Received::Refused };
        if !segment_in_bounds(
            piece.total_size,
            piece.total_segments,
            piece.segment,
            piece.offset,
            size,
        ) || !valid_count(piece.total_size, MAX_TRANSFER_BYTES)
            || !valid_count(piece.total_segments, MAX_TRANSFER_SEGMENTS)
        {
            return Received::Refused;
        }
        let index = match self.files.iter().position(|file| file.name == path) {
            Some(index) => index,
            None => {
                // Unfinished received files together take at most MAX_UNFINISHED_BYTES.
                if self.unfinished_bytes(b"", b"").saturating_add(i64::from(piece.total_size))
                    > MAX_UNFINISHED_BYTES
                {
                    return Received::Refused;
                }
                // Both are checked above: they are not negative and stay below their limits.
                let (Ok(segments), Ok(total)) =
                    (usize::try_from(piece.total_segments), usize::try_from(piece.total_size))
                else {
                    return Received::Refused;
                };
                self.files.push(ReceivingFile {
                    name: path.to_vec(),
                    segments: vec![false; segments],
                    data: vec![0; total],
                    received: 0,
                });
                self.files.len() - 1
            }
        };
        let file = &mut self.files[index];
        // A file that is resumed keeps the size it began with.
        let (Ok(segment), Ok(offset)) =
            (usize::try_from(piece.segment), usize::try_from(piece.offset))
        else {
            return Received::Refused;
        };
        let data_size = i32::try_from(file.data.len()).unwrap_or(i32::MAX);
        if segment >= file.segments.len() || !range_in_bounds(piece.offset, size, data_size) {
            return Received::Refused;
        }
        let mut remaining =
            i32::try_from(file.segments.iter().filter(|&&got| !got).count()).unwrap_or(i32::MAX);
        let complete = apply_received_segment(
            &mut file.segments[segment],
            size,
            &mut file.received,
            &mut remaining,
        );
        file.data[offset..offset + piece.data.len()].copy_from_slice(piece.data);
        if !complete {
            return Received::Partial;
        }
        Received::Complete(self.files.remove(index).data)
    }

    /// `HasReceivedFileSegment`.
    pub fn has_segment(&self, path: &[u8], segment: i32) -> bool {
        let Ok(segment) = usize::try_from(segment) else { return false };
        self.files
            .iter()
            .find(|file| file.name == path && segment < file.segments.len())
            .is_some_and(|file| file.segments[segment])
    }

    /// What `NetworkClient::GetTransferStats` shows: bytes received and size of the last file, or of none.
    pub fn progress(&self) -> Option<(i32, i32)> {
        let file = self.files.last()?;
        Some((file.received, i32::try_from(file.data.len()).unwrap_or(i32::MAX)))
    }

    /// The first file of this name.
    pub fn file(&self, name: &[u8]) -> Option<&ReceivingFile> {
        self.files.iter().find(|file| file.name == name)
    }
}

/// What kind of raw packet: `NetworkMissionBulkRawKind`, as a number because others may send any.
pub const BULK_RAW_DATA: i32 = 1;
pub const BULK_RAW_REQUEST: i32 = 2;

/// `NetworkMissionBulkRawPacket`, read from a raw packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkRawPacket<'a> {
    pub kind: i32,
    pub total_size: i32,
    pub total_segments: i32,
    pub segment: i32,
    pub offset: i32,
    pub segment_count: i32,
    pub transfer_path: Vec<u8>,
    pub data: &'a [u8],
}

fn put(out: &mut Vec<u8>, values: &[i32]) {
    values.iter().for_each(|value| out.extend(value.to_le_bytes()));
}

/// `EncodeNetworkMissionBulkRawSegment`: a piece of the mission, or `None` if it does not fit or has no path.
pub fn encode_bulk_segment(path: &[u8], piece: &Piece) -> Option<Vec<u8>> {
    let size = piece.data_size()?;
    if !segment_in_bounds(piece.total_size, piece.total_segments, piece.segment, piece.offset, size)
        || path.is_empty()
    {
        return None;
    }
    let path_size = i32::try_from(path.len()).ok()?;
    let mut out = Vec::with_capacity(BULK_RAW_HEADER_SIZE + path.len() + piece.data.len());
    let header = [
        BULK_RAW_DATA,
        piece.total_size,
        piece.total_segments,
        piece.segment,
        piece.offset,
        0,
        path_size,
    ];
    put(&mut out, &header);
    out.extend_from_slice(path);
    out.extend_from_slice(piece.data);
    Some(out)
}

/// `EncodeNetworkMissionBulkRawRequest`: ask for pieces again.
pub fn encode_bulk_request(
    first_segment: i32,
    req_segment_count: i32,
    expected_size: i32,
) -> Option<Vec<u8>> {
    if first_segment < 0 || req_segment_count <= 0 || expected_size < 0 {
        return None;
    }
    let mut out = Vec::with_capacity(BULK_RAW_HEADER_SIZE);
    let header = [
        BULK_RAW_REQUEST,
        expected_size,
        segment_count(expected_size, BULK_SEGMENT_SIZE),
        first_segment,
        0,
        req_segment_count.min(BULK_RETRANSMIT_MAX_SEGMENTS),
        0,
    ];
    put(&mut out, &header);
    Some(out)
}

/// `DecodeNetworkMissionBulkRawPayload`: a raw packet from another player, or `None` if it makes no sense.
///
/// C++ fills its packet also when it refuses one; callers do not look at it then.
pub fn decode_bulk(payload: &[u8]) -> Option<BulkRawPacket<'_>> {
    if payload.len() < BULK_RAW_HEADER_SIZE || i32::try_from(payload.len()).is_err() {
        return None;
    }
    let int =
        |i: usize| i32::from_le_bytes(payload[4 * i..4 * i + 4].try_into().expect("four bytes"));
    let (kind, path_size) = (int(0), int(6));
    let mut packet = BulkRawPacket {
        kind,
        total_size: int(1),
        total_segments: int(2),
        segment: int(3),
        offset: int(4),
        segment_count: int(5),
        transfer_path: Vec::new(),
        data: &[],
    };
    let rest = &payload[BULK_RAW_HEADER_SIZE..];
    match kind {
        BULK_RAW_DATA => {
            let path_len =
                usize::try_from(path_size).ok().filter(|&len| len > 0 && len <= rest.len())?;
            // RString(text, length) stops at a NUL.
            let path = &rest[..path_len];
            packet.transfer_path = poseidon_core::text::until_nul(path).to_vec();
            packet.data = &rest[path_len..];
            let data_size = i32::try_from(packet.data.len()).ok()?;
            segment_in_bounds(
                packet.total_size,
                packet.total_segments,
                packet.segment,
                packet.offset,
                data_size,
            )
            .then_some(packet)
        }
        BULK_RAW_REQUEST => {
            packet.data = rest;
            let ok = packet.segment >= 0
                && packet.segment_count > 0
                && packet.total_size >= 0
                && path_size == 0
                && packet.total_segments == segment_count(packet.total_size, BULK_SEGMENT_SIZE)
                && rest.is_empty();
            ok.then_some(packet)
        }
        _ => None,
    }
}

/// `GetNetworkMissionBulkRetransmitDelayMs`: longer when the same pieces were asked for before.
///
/// DIVERGENCE: the ends of the ranges overflow in C++ for numbers near `INT_MAX`, which is undefined; they wrap here,
/// as in the compiled code. The client asks only for pieces it has.
pub fn bulk_retransmit_delay(
    first: i32,
    count: i32,
    previous_first: i32,
    previous_count: i32,
) -> u32 {
    let end = first.wrapping_add(count);
    let previous_end = previous_first.wrapping_add(previous_count);
    if first < previous_end && previous_first < end {
        BULK_REPEATED_RETRANSMIT_DELAY_MS
    } else {
        BULK_RETRANSMIT_DELAY_MS
    }
}

/// `ShouldWaitForNetworkMissionBulkRetransmit`. Times are milliseconds of `GlobalTickCount`, 0 for never.
pub fn bulk_should_wait(
    now: u32,
    first_segment_time: u32,
    last_request_time: u32,
    last_segment_time: u32,
    delay: u32,
) -> bool {
    let mut previous = first_segment_time;
    for time in [last_request_time, last_segment_time] {
        if time != 0 && (previous == 0 || time > previous) {
            previous = time;
        }
    }
    previous != 0 && now.wrapping_sub(previous) < delay
}

/// `GetNetworkMissionBulkMissingScanLimit`: the last piece to look at for gaps, or a negative number for none.
pub fn bulk_missing_scan_limit(
    total_segments: i32,
    highest_received: i32,
    now: u32,
    last_segment_time: u32,
    active_delay: u32,
    quiet_delay: u32,
) -> i32 {
    if total_segments <= 0 || highest_received < 0 {
        return -1;
    }
    let last = total_segments - 1;
    if highest_received >= last {
        return last;
    }
    let since = now.wrapping_sub(last_segment_time);
    if last_segment_time != 0 && since < active_delay {
        return highest_received.min(last);
    }
    if last_segment_time != 0 && since < quiet_delay {
        return (highest_received - BULK_IN_FLIGHT_SEGMENT_GUARD).min(last);
    }
    last
}

/// `GetNetworkMissionBulkRetransmitSegmentLimit`.
pub fn bulk_retransmit_segment_limit(now: u32, last_segment_time: u32, delay: u32) -> i32 {
    if last_segment_time != 0 && now.wrapping_sub(last_segment_time) < delay {
        BULK_ACTIVE_RETRANSMIT_MAX_SEGMENTS
    } else {
        BULK_RETRANSMIT_MAX_SEGMENTS
    }
}

/// An array of flags that C++ owns, as `AutoArray<bool>`.
pub trait Flags {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Makes it `len` long, all false.
    fn reset(&mut self, len: usize);
    fn get(&self, index: usize) -> bool;
    fn set(&mut self, index: usize);
}

impl Flags for Vec<bool> {
    fn len(&self) -> usize {
        <[bool]>::len(self)
    }
    fn reset(&mut self, len: usize) {
        self.clear();
        self.resize(len, false);
    }
    fn get(&self, index: usize) -> bool {
        self[index]
    }
    fn set(&mut self, index: usize) {
        self[index] = true;
    }
}

fn reset_unless(flags: &mut impl Flags, total: usize) {
    if flags.len() != total {
        flags.reset(total);
    }
}

/// `MarkNetworkMissionBulkRequestedRange`: notes pieces asked for again. Returns how many were not noted before.
pub fn bulk_mark_requested_range(
    requested: &mut impl Flags,
    total_segments: i32,
    first: i32,
    count: i32,
) -> i32 {
    if total_segments <= 0 || first < 0 || count <= 0 || first >= total_segments {
        return 0;
    }
    let Ok(total) = usize::try_from(total_segments) else { return 0 };
    reset_unless(requested, total);
    // DIVERGENCE: `first + count` overflows in C++ for `first` near `INT_MAX`, which is undefined; it wraps here as in
    // the compiled code, and then nothing is marked. The client passes at most its 1024 * 1024 pieces.
    let end = total_segments.min(first.wrapping_add(count.min(BULK_RETRANSMIT_MAX_SEGMENTS)));
    let mut marked = 0;
    for segment in first..end {
        let segment = segment as usize; // between `first` >= 0 and `total_segments`
        if !requested.get(segment) {
            requested.set(segment);
            marked += 1;
        }
    }
    marked
}

/// `WasNetworkMissionBulkSegmentRequested`.
pub fn bulk_was_requested(requested: &impl Flags, segment: i32) -> bool {
    usize::try_from(segment)
        .is_ok_and(|segment| segment < requested.len() && requested.get(segment))
}

/// `MarkNetworkMissionBulkSegmentSeen`: true the first time.
pub fn bulk_mark_seen(seen: &mut impl Flags, total_segments: i32, segment: i32) -> bool {
    if total_segments <= 0
        || total_segments > MAX_TRANSFER_SEGMENTS
        || segment < 0
        || segment >= total_segments
    {
        return false;
    }
    let (Ok(total), Ok(segment)) = (usize::try_from(total_segments), usize::try_from(segment))
    else {
        return false;
    };
    reset_unless(seen, total);
    if seen.get(segment) {
        return false;
    }
    seen.set(segment);
    true
}

/// What the client knows of a mission that comes in raw packets, for [`bulk_missing_request`].
#[derive(Clone, Copy, Debug, Default)]
pub struct BulkTimes {
    pub now: u32,
    pub first_segment_time: u32,
    pub last_segment_time: u32,
    pub last_request_time: u32,
    pub highest_received: i32,
    pub last_request_first: i32,
    pub last_request_count: i32,
}

/// The pieces to ask for again and the delay used for them, from the loop of `RequestMissingMissionRawSegments` over
/// the pieces of the file: `None` if it asks for nothing now.
pub fn bulk_missing_request(segments: &[bool], times: &BulkTimes) -> Option<(i32, i32, u32)> {
    let total = i32::try_from(segments.len()).ok()?;
    let scan_limit = bulk_missing_scan_limit(
        total,
        times.highest_received,
        times.now,
        times.last_segment_time,
        BULK_RETRANSMIT_DELAY_MS,
        BULK_REPEATED_RETRANSMIT_DELAY_MS,
    );
    let scan_limit = usize::try_from(scan_limit).ok()?;
    let limit =
        bulk_retransmit_segment_limit(times.now, times.last_segment_time, BULK_RETRANSMIT_DELAY_MS);
    let mut first: Option<usize> = None;
    let mut missing = 0;
    for (segment, &got) in segments.iter().enumerate().take(scan_limit + 1) {
        if got {
            if first.is_some() {
                break;
            }
            continue;
        }
        first.get_or_insert(segment);
        missing += 1;
        if missing >= limit {
            break;
        }
    }
    let first = i32::try_from(first?).ok()?;
    let delay =
        bulk_retransmit_delay(first, missing, times.last_request_first, times.last_request_count);
    if bulk_should_wait(
        times.now,
        times.first_segment_time,
        times.last_request_time,
        times.last_segment_time,
        delay,
    ) {
        return None;
    }
    Some((first, missing, delay))
}

/// The pieces `SendNetworkMissionRawFileSegmentRange` sends: from `first`, at most `count` and 64, inside the file.
/// Empty for a request that does not fit.
pub fn bulk_resend_range(
    total_size: i32,
    first: i32,
    count: i32,
    have_data: bool,
) -> std::ops::Range<i32> {
    let total_segments = segment_count(total_size, BULK_SEGMENT_SIZE);
    if !have_data || total_size < 0 || first < 0 || count <= 0 || first >= total_segments {
        return 0..0;
    }
    // `first` is below the number of pieces, so this does not overflow.
    first..total_segments.min(first.wrapping_add(count.min(BULK_RETRANSMIT_MAX_SEGMENTS)))
}
