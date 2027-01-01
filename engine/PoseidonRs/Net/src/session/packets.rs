//! The packets of the sessions themselves, as `NetTransportNetDecls.hpp` lays them out: packed, and
//! numbers in little-endian. Each starts with a magic number, and goes with
//! [`flags::MAGIC`](crate::channel::flags::MAGIC).

/// Asks for [`SessionPacket`]s. Client to anyone.
pub const ENUM_REQUEST: u32 = 0xeee1_91ae;
/// A [`SessionPacket`].
pub const ENUM_RESPONSE: u32 = 0xfff1_e8ac;
/// A [`CreatePlayerPacket`]. Client to the broadcast channel of the server.
pub const CREATE_PLAYER: u32 = 0xccca_1e12;
/// An [`AckPlayerPacket`]. Server to client.
pub const ACK_PLAYER: u32 = 0xaaa5_1a7e;
/// A [`ReconnectPlayerPacket`]. Client to the broadcast channel of the server.
pub const RECONNECT_PLAYER: u32 = 0x1110_44ec;
/// Server to client, maybe with a reason after it.
pub const TERMINATE_SESSION: u32 = 0x7778_14a1;
/// Client to server: the player leaves.
pub const DESTROY_PLAYER: u32 = 0xddd1_5072;

pub const SESSION_NAME: usize = 256;
pub const MISSION_NAME: usize = 40;
pub const PLAYER_NAME: usize = 40;
pub const PASSWORD: usize = 40;
pub const MOD: usize = 80;
pub const VERSION_TAG: usize = 24;

/// `EnumPacket`
pub const ENUM_PACKET: usize = 8;
/// `SESSION_PACKET_1`, up to `numPlayers`, which old versions did not send.
pub const SESSION_PACKET_1: usize = 320;
/// `SESSION_PACKET_2`, up to the mods.
pub const SESSION_PACKET_2: usize = 328;
/// `SESSION_PACKET_3`, up to the version tag.
pub const SESSION_PACKET_3: usize = 410;
/// `SESSION_PACKET_4`: all of it.
pub const SESSION_PACKET: usize = 434;
pub const CREATE_PLAYER_PACKET: usize = 206;
pub const ACK_PLAYER_PACKET: usize = 12;
pub const RECONNECT_PLAYER_PACKET: usize = 8;

/// Offsets in a [`SessionPacket`].
mod at {
    pub const NAME: usize = 4;
    pub const ACTUAL: usize = 260;
    pub const REQUIRED: usize = 264;
    pub const MISSION: usize = 268;
    pub const STATE: usize = 308;
    pub const MAX_PLAYERS: usize = 312;
    pub const PASSWORD: usize = 316;
    pub const PORT: usize = 318;
    pub const PLAYERS: usize = 320;
    pub const REQUEST: usize = 324;
    pub const MOD: usize = 328;
    pub const EQUAL_MOD: usize = 408;
    pub const TAG: usize = 410;
}

pub(super) fn u32_at(data: &[u8], at: usize) -> u32 {
    let mut word = [0; 4];
    word.copy_from_slice(&data[at..at + 4]);
    u32::from_le_bytes(word)
}

pub(super) fn i32_at(data: &[u8], at: usize) -> i32 {
    u32_at(data, at) as i32
}

fn i16_at(data: &[u8], at: usize) -> i16 {
    i16::from_le_bytes([data[at], data[at + 1]])
}

/// `strncpy(field, text, size)` and a NUL in the last byte: at most `size - 1` bytes, the rest 0.
fn put_text(out: &mut [u8], text: &[u8]) {
    let text = poseidon_core::text::until_nul(text);
    let length = text.len().min(out.len() - 1);
    out[..length].copy_from_slice(&text[..length]);
    out[length..].fill(0);
}

/// A string that C++ reads from `data` at `at`, up to `size - 1` bytes: `strncpy` into a buffer
/// of `size` and a NUL at its end. It may go on past its field.
pub(super) fn text_at(data: &[u8], at: usize, size: usize) -> Vec<u8> {
    let text = poseidon_core::text::until_nul(&data[at.min(data.len())..]);
    text[..text.len().min(size - 1)].to_vec()
}

/// `stricmp(own, field) == 0`, where `own` is a string that ends and `field` comes from outside. Only
/// as far as `own` goes is read, so never past a field that is longer than `own`.
pub(super) fn same_ignoring_case(own: &[u8], field: &[u8]) -> bool {
    let own = poseidon_core::text::until_nul(own);
    own.len() < field.len()
        && own.eq_ignore_ascii_case(&field[..own.len()])
        && field[own.len()] == 0
}

/// The description of a game, as the server sends it. `SessionPacket`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionPacket {
    pub magic: u32,
    pub name: Vec<u8>,
    pub actual_version: i32,
    pub required_version: i32,
    pub mission: Vec<u8>,
    pub game_state: i32,
    /// Players + 2, or 0 for no limit.
    pub max_players: i32,
    pub password: i16,
    pub port: i16,
    pub players: i32,
    /// The serial number of the [`ENUM_REQUEST`] that this answers.
    pub request: u32,
    pub mods: Vec<u8>,
    pub equal_mod_required: i16,
    pub version_tag: Vec<u8>,
}

impl SessionPacket {
    /// All of it, also what follows the end of each text.
    pub fn bytes(&self) -> [u8; SESSION_PACKET] {
        let mut out = [0; SESSION_PACKET];
        out[..4].copy_from_slice(&self.magic.to_le_bytes());
        put_text(&mut out[at::NAME..at::ACTUAL], &self.name);
        out[at::ACTUAL..][..4].copy_from_slice(&self.actual_version.to_le_bytes());
        out[at::REQUIRED..][..4].copy_from_slice(&self.required_version.to_le_bytes());
        put_text(&mut out[at::MISSION..at::STATE], &self.mission);
        out[at::STATE..][..4].copy_from_slice(&self.game_state.to_le_bytes());
        out[at::MAX_PLAYERS..][..4].copy_from_slice(&self.max_players.to_le_bytes());
        out[at::PASSWORD..][..2].copy_from_slice(&self.password.to_le_bytes());
        out[at::PORT..][..2].copy_from_slice(&self.port.to_le_bytes());
        out[at::PLAYERS..][..4].copy_from_slice(&self.players.to_le_bytes());
        out[at::REQUEST..][..4].copy_from_slice(&self.request.to_le_bytes());
        put_text(&mut out[at::MOD..at::EQUAL_MOD], &self.mods);
        out[at::EQUAL_MOD..][..2].copy_from_slice(&self.equal_mod_required.to_le_bytes());
        put_text(&mut out[at::TAG..], &self.version_tag);
        out
    }

    /// What `enumReceive` takes from an answer of [`SESSION_PACKET_2`] bytes or more, as C++
    /// reads it: the name can go on into the fields after it, up to 255 bytes; the mods and the
    /// tag are only there in longer answers.
    pub fn read(data: &[u8]) -> Option<Self> {
        if data.len() < SESSION_PACKET_2 {
            return None;
        }
        let long = data.len() >= SESSION_PACKET_3;
        Some(Self {
            magic: u32_at(data, 0),
            // DIVERGENCE: `snprintf("%s")` in C++ reads on until a NUL, also past the packet;
            // what it keeps is the same, as the packet is longer than 255 bytes.
            name: text_at(data, at::NAME, SESSION_NAME),
            actual_version: i32_at(data, at::ACTUAL),
            required_version: i32_at(data, at::REQUIRED),
            mission: text_at(&data[..at::STATE], at::MISSION, MISSION_NAME),
            game_state: i32_at(data, at::STATE),
            max_players: i32_at(data, at::MAX_PLAYERS),
            password: i16_at(data, at::PASSWORD),
            port: i16_at(data, at::PORT),
            players: i32_at(data, at::PLAYERS),
            request: u32_at(data, at::REQUEST),
            mods: if long { text_at(&data[..at::EQUAL_MOD], at::MOD, MOD) } else { Vec::new() },
            equal_mod_required: if long { i16_at(data, at::EQUAL_MOD) & 1 } else { 0 },
            version_tag: if data.len() >= SESSION_PACKET {
                text_at(data, at::TAG, VERSION_TAG)
            } else {
                Vec::new()
            },
        })
    }
}

/// A client asks to join. `CreatePlayerPacket`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreatePlayerPacket {
    pub application: i32,
    pub name: Vec<u8>,
    pub password: Vec<u8>,
    pub mods: Vec<u8>,
    pub actual_version: i32,
    pub required_version: i32,
    pub bot: i16,
    /// The number the player would like, and the server counts up from it.
    pub unique_id: i32,
    pub version_tag: Vec<u8>,
}

impl CreatePlayerPacket {
    const NAME: usize = 8;
    const PASSWORD: usize = 48;
    const MOD: usize = 88;
    const ACTUAL: usize = 168;
    const REQUIRED: usize = 172;
    const BOT: usize = 176;
    const ID: usize = 178;
    const TAG: usize = 182;

    pub fn bytes(&self) -> [u8; CREATE_PLAYER_PACKET] {
        let mut out = [0; CREATE_PLAYER_PACKET];
        out[..4].copy_from_slice(&CREATE_PLAYER.to_le_bytes());
        out[4..8].copy_from_slice(&self.application.to_le_bytes());
        put_text(&mut out[Self::NAME..Self::PASSWORD], &self.name);
        put_text(&mut out[Self::PASSWORD..Self::MOD], &self.password);
        put_text(&mut out[Self::MOD..Self::ACTUAL], &self.mods);
        out[Self::ACTUAL..][..4].copy_from_slice(&self.actual_version.to_le_bytes());
        out[Self::REQUIRED..][..4].copy_from_slice(&self.required_version.to_le_bytes());
        out[Self::BOT..][..2].copy_from_slice(&self.bot.to_le_bytes());
        out[Self::ID..][..4].copy_from_slice(&self.unique_id.to_le_bytes());
        put_text(&mut out[Self::TAG..], &self.version_tag);
        out
    }
}

/// A [`CreatePlayerPacket`] that came in, with its texts as they are.
pub(super) struct CreatePlayerRequest<'a>(pub &'a [u8]);

impl CreatePlayerRequest<'_> {
    pub fn application(&self) -> i32 {
        i32_at(self.0, 4)
    }

    pub fn actual_version(&self) -> i32 {
        i32_at(self.0, CreatePlayerPacket::ACTUAL)
    }

    pub fn required_version(&self) -> i32 {
        i32_at(self.0, CreatePlayerPacket::REQUIRED)
    }

    pub fn bot(&self) -> bool {
        i16_at(self.0, CreatePlayerPacket::BOT) != 0
    }

    pub fn unique_id(&self) -> i32 {
        i32_at(self.0, CreatePlayerPacket::ID)
    }

    pub fn password(&self) -> &[u8] {
        &self.0[CreatePlayerPacket::PASSWORD..CreatePlayerPacket::MOD]
    }

    pub fn mods(&self) -> &[u8] {
        &self.0[CreatePlayerPacket::MOD..CreatePlayerPacket::ACTUAL]
    }

    pub fn version_tag(&self) -> &[u8] {
        &self.0[CreatePlayerPacket::TAG..]
    }

    /// `strncpy` into `CreatePlayerInfo::name` (56 bytes): a name without an end goes on into the
    /// password.
    pub fn name(&self) -> Vec<u8> {
        text_at(self.0, CreatePlayerPacket::NAME, 56)
    }
}

/// The answer to [`CREATE_PLAYER`] and [`RECONNECT_PLAYER`].
pub fn ack_player(result: i32, player: i32) -> [u8; ACK_PLAYER_PACKET] {
    let mut out = [0; ACK_PLAYER_PACKET];
    out[..4].copy_from_slice(&ACK_PLAYER.to_le_bytes());
    out[4..8].copy_from_slice(&result.to_le_bytes());
    out[8..].copy_from_slice(&player.to_le_bytes());
    out
}

pub fn magic_and(magic: u32, number: i32) -> [u8; 8] {
    let mut out = [0; 8];
    out[..4].copy_from_slice(&magic.to_le_bytes());
    out[4..].copy_from_slice(&number.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_reads_back() {
        let session = SessionPacket {
            magic: ENUM_RESPONSE,
            name: b"Name".to_vec(),
            actual_version: 200,
            required_version: 196,
            mission: b"Mission".to_vec(),
            game_state: 3,
            max_players: 12,
            password: 1,
            port: 2302,
            players: 4,
            request: 77,
            mods: b"@one".to_vec(),
            equal_mod_required: 1,
            version_tag: b"tag".to_vec(),
        };
        let bytes = session.bytes();
        assert_eq!(SessionPacket::read(&bytes), Some(session.clone()));
        let short = SessionPacket::read(&bytes[..SESSION_PACKET_2]).unwrap();
        assert_eq!(
            (short.mods.len(), short.version_tag.len(), short.equal_mod_required),
            (0, 0, 0)
        );
        assert_eq!(SessionPacket::read(&bytes[..SESSION_PACKET_1]), None);
    }

    #[test]
    fn texts_without_an_end() {
        let mut bytes = [b'x'; SESSION_PACKET];
        bytes[at::ACTUAL] = 0;
        let read = SessionPacket::read(&bytes).unwrap();
        assert_eq!(read.name.len(), 255);
        assert_eq!(read.mission.len(), 39);
        assert_eq!(read.version_tag.len(), 23);
        let mut create = CreatePlayerPacket { name: vec![b'n'; 60], ..Default::default() }.bytes();
        create[CreatePlayerPacket::PASSWORD - 1] = b'n';
        create[CreatePlayerPacket::PASSWORD..][..3].copy_from_slice(b"pwd");
        assert_eq!(CreatePlayerRequest(&create).name(), [&[b'n'; 40][..], b"pwd"].concat());
    }

    #[test]
    fn names_compare_as_in_c() {
        assert!(same_ignoring_case(b"Tag", b"tAg\0zz"));
        assert!(!same_ignoring_case(b"Tag", b"tagz"));
        assert!(!same_ignoring_case(b"Tag", b"tag"));
        assert!(same_ignoring_case(b"", b"\0"));
    }
}
