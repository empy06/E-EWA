//! What goes over the wire: `MsgHeader` of `Foundation/Common/NetGlobal.hpp`, and
//! `Legacy/NetMessage`.
//!
//! Left out: `NetMessagePool`, which only saves allocations; `setFrom`, which is for putting
//! together the parts of a large message, and those are the sessions' own; `setBunch` and
//! `setOrdered`, as only the channels decide that; and being told of anything but the first
//! sending of a message, for which nobody asks.

use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;

use super::Address;

/// `MSG_..._FLAG`
pub mod flags {
    /// Guaranteed ("very important").
    pub const VIM: u16 = 0x8000;
    pub const URGENT: u16 = 0x4000;
    /// `control[1]` is the number of the guaranteed message before this one.
    pub const ORDERED: u16 = 0x2000;
    /// From a broadcast channel to an ordinary one, so the numbers in it are another channel's.
    pub const FROM_BROADCAST: u16 = 0x1000;
    /// For the broadcast channel, although there is an ordinary one.
    pub const TO_BROADCAST: u16 = 0x0800;
    /// An answer to [`INSTANT`]; `control[1]` is how long it took to give it, in microseconds.
    pub const DELAY: u16 = 0x0400;
    /// Asks for an answer at once, to measure the latency.
    pub const INSTANT: u16 = 0x0200;
    /// `control[1]` is the bandwidth from there to here that the other side measured.
    pub const BANDWIDTH: u16 = 0x0100;
    /// Was sent right after the message before it.
    pub const BUNCH: u16 = 0x0080;
    /// Of the channel itself; nobody gets to see it.
    pub const DUMMY: u16 = 0x0040;
    /// A part of a large message.
    pub const PART: u16 = 0x0020;
    /// The last part of it.
    pub const CLOSING: u16 = 0x0010;
    /// `MSG_MAGIC_FLAG`: a message between the sessions themselves.
    pub const MAGIC: u16 = 0x0001;

    /// Only the channels set these.
    pub(crate) const RESERVED: u16 = DELAY | BANDWIDTH | ORDERED | BUNCH | DUMMY;
}

pub(super) const HEADER: usize = 24;
/// What IP and UDP put in front.
pub(super) const UDP_HEADER: u32 = 28;

/// How much a message puts on the wire.
pub(super) fn wire_size(data: usize) -> u32 {
    (HEADER + data) as u32 + UDP_HEADER
}

/// Whether `control[1]` is in use, so that there is only room for 32 acknowledgements.
pub(super) fn short_ack(flags: u16) -> bool {
    flags & (flags::ORDERED | flags::DELAY | flags::BANDWIDTH) != 0
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 0 { value >> 1 } else { 0xedb8_8320 ^ (value >> 1) };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
};

/// Of a packet, as if the four bytes for the checksum were 0.
fn checksum(packet: &[u8]) -> u32 {
    let bytes = packet.iter().enumerate();
    !bytes.fold(!0, |crc, (place, &byte)| {
        let byte = if (4..8).contains(&place) { 0 } else { byte };
        CRC_TABLE[usize::from(crc as u8 ^ byte)] ^ (crc >> 8)
    })
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

#[derive(Clone, Copy)]
pub(super) struct Header {
    pub flags: u16,
    pub serial: u32,
    /// The highest number that is acknowledged.
    pub ack_origin: u32,
    /// 64 acknowledgements, or 32 and something else, by the flags. The lowest bit is for
    /// `ack_origin`, the others for the numbers below it.
    pub control: [u32; 2],
}

impl Header {
    /// `None` if this is no whole packet.
    pub fn read(packet: &[u8]) -> Option<Self> {
        let whole = packet.len() >= HEADER
            && usize::from(u16::from_le_bytes([packet[0], packet[1]])) == packet.len()
            && word(&packet[4..]) == checksum(packet);
        whole.then(|| Self {
            flags: u16::from_le_bytes([packet[2], packet[3]]),
            serial: word(&packet[8..]),
            ack_origin: word(&packet[12..]),
            control: [word(&packet[16..]), word(&packet[20..])],
        })
    }
}

/// How far a message has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    /// Waits to be sent.
    New,
    Pending,
    Sent,
    /// Sent more than once.
    Repeated,
    Failed,
    Acknowledged,
    /// Its time to be sent in was over.
    Obsolete,
    Cancelled,
}

/// Shared by a message and those who want to know what became of it.
#[derive(Debug, Default)]
pub struct Progress {
    status: AtomicU8,
    serial: AtomicU32,
}

impl Progress {
    pub fn status(&self) -> Status {
        const ALL: [Status; 8] = [
            Status::New,
            Status::Pending,
            Status::Sent,
            Status::Repeated,
            Status::Failed,
            Status::Acknowledged,
            Status::Obsolete,
            Status::Cancelled,
        ];
        ALL[usize::from(self.status.load(Ordering::Relaxed)) % ALL.len()]
    }

    /// The number of the message on its channel; 0 before it is first sent.
    pub fn serial(&self) -> u32 {
        self.serial.load(Ordering::Relaxed)
    }

    pub fn was_sent(&self) -> bool {
        matches!(self.status(), Status::Sent | Status::Repeated | Status::Acknowledged)
    }

    pub(super) fn set_status(&self, status: Status) {
        self.status.store(status as u8, Ordering::Relaxed);
    }

    pub(super) fn set_serial(&self, serial: u32) {
        self.serial.store(serial, Ordering::Relaxed);
    }
}

/// A message to send.
#[derive(Clone, Copy, Debug, Default)]
pub struct Outgoing<'a> {
    /// Those that belong to the channels are ignored.
    pub flags: u16,
    pub data: &'a [u8],
    /// For the broadcast channel, which has no other side of its own.
    pub to: Address,
    /// To be received after the last guaranteed message (the last urgent one, if this is urgent),
    /// and guaranteed too, if there is such a message: `setOrderedPrevious`.
    pub in_order: bool,
    /// Goes first, even without [`flags::URGENT`].
    pub urgent: bool,
    /// If not 0 and the message is not guaranteed, it is only worth sending for so many
    /// microseconds.
    pub timeout: u64,
    /// With this, [`super::Owner::sent`] is called once.
    pub tag: Option<u64>,
}

/// That a message has been sent for the first time, or never will be.
#[derive(Clone, Debug)]
pub struct Report {
    pub id: u32,
    pub tag: u64,
    /// At the time of the report.
    pub status: Status,
    pub progress: Arc<Progress>,
}

/// A message that came in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Received {
    pub id: u32,
    pub from: Address,
    pub flags: u16,
    pub serial: u32,
    /// When it came, in microseconds.
    pub time: u64,
    pub data: Vec<u8>,
}

/// A message on its way out.
pub(super) struct Message {
    pub id: u32,
    pub to: Address,
    pub flags: u16,
    pub ack_origin: u32,
    pub control: [u32; 2],
    pub data: Vec<u8>,
    pub progress: Arc<Progress>,
    /// When it was last sent.
    pub time: u64,
    pub ack_timeout: u64,
    pub timeout: u64,
    /// Asks for the latency, so it is remembered longer.
    pub wait_for_latency: bool,
    pub can_be_secondary: bool,
    /// Number and time of the message that this answers with [`flags::DELAY`].
    pub request: (u32, u64),
    /// The message before this one, if it had no number yet.
    pub after: Option<Arc<Progress>>,
    pub tag: Option<u64>,
}

impl Message {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            to: Address::default(),
            flags: 0,
            ack_origin: 1,
            control: [0; 2],
            data: Vec::new(),
            progress: Arc::default(),
            time: 0,
            ack_timeout: 0,
            timeout: 0,
            wait_for_latency: false,
            can_be_secondary: true,
            request: (0, 0),
            after: None,
            tag: None,
        }
    }

    pub fn has(&self, flags: u16) -> bool {
        self.flags & flags != 0
    }

    pub fn status(&self) -> Status {
        self.progress.status()
    }

    pub fn serial(&self) -> u32 {
        self.progress.serial()
    }

    pub fn wire_size(&self) -> u32 {
        wire_size(self.data.len())
    }

    pub fn packet(&self) -> Vec<u8> {
        let length = HEADER + self.data.len();
        let mut packet = Vec::with_capacity(length);
        packet.extend((length as u16).to_le_bytes());
        packet.extend(self.flags.to_le_bytes());
        for word in [0, self.serial(), self.ack_origin, self.control[0], self.control[1]] {
            packet.extend(word.to_le_bytes());
        }
        packet.extend(&self.data);
        let crc = checksum(&packet);
        packet[4..8].copy_from_slice(&crc.to_le_bytes());
        packet
    }

    /// The report about this message, if someone waits for it still.
    pub fn report(&mut self) -> Option<Report> {
        let tag = self.tag.take()?;
        Some(Report { id: self.id, tag, status: self.status(), progress: self.progress.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_is_read_back() {
        let mut message = Message::new(1);
        message.flags = flags::VIM | flags::PART;
        message.data = b"123456789".to_vec();
        message.control = [0x0403_0201, 0x0807_0605];
        message.progress.set_serial(0x1234);
        let packet = message.packet();
        assert_eq!(packet[..4], [33, 0, 0x20, 0x80]);
        assert_eq!(packet[8..24], [0x34, 0x12, 0, 0, 1, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]);
        let header = Header::read(&packet).unwrap();
        assert_eq!((header.flags, header.serial, header.ack_origin), (0x8020, 0x1234, 1));
        assert_eq!(header.control, message.control);
        for place in 0..packet.len() {
            let mut damaged = packet.clone();
            damaged[place] ^= 4;
            assert!(Header::read(&damaged).is_none());
            assert!(Header::read(&packet[..place]).is_none());
        }
    }

    #[test]
    fn checksum_is_the_usual_one() {
        let table_only = b"123456789"
            .iter()
            .fold(!0u32, |crc, &byte| CRC_TABLE[usize::from(crc as u8 ^ byte)] ^ (crc >> 8));
        assert_eq!(!table_only, 0xcbf4_3926);
    }

    #[test]
    fn status_survives_the_number() {
        let progress = Progress::default();
        assert_eq!(progress.status(), Status::New);
        for status in [Status::Sent, Status::Repeated, Status::Acknowledged] {
            progress.set_status(status);
            assert!(progress.status() == status && progress.was_sent());
        }
        for status in [Status::Pending, Status::Failed, Status::Obsolete, Status::Cancelled] {
            progress.set_status(status);
            assert!(progress.status() == status && !progress.was_sent());
        }
    }
}
