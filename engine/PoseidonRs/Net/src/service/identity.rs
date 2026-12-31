//! The number by which servers know a player.

use poseidon_core::text::until_nul;

/// `MachineIdToPlayerId`: 63 bits of a hash of the machine's id, without the white space around
/// it. 0 without an id. Never 999, which servers take for "unknown" as well.
///
/// The hash is FNV-1a, but for its start value, which lacks the last digit.
pub fn player_id(machine_id: &[u8]) -> u64 {
    let id = until_nul(machine_id);
    let start = id.iter().take_while(|&&c| c <= b' ').count();
    let end = id.iter().rposition(|&c| c > b' ').map_or(start, |last| last + 1);
    if start == end {
        return 0;
    }
    let hash = id[start..end].iter().fold(1_469_598_103_934_665_603u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(1_099_511_628_211)
    });
    match hash & i64::MAX as u64 {
        0 | 999 => 1,
        id => id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_ids() {
        for (machine, player) in [
            ("trident:squad_insignia_https:client1", 2_227_712_454_512_799_032),
            ("trident:squad_insignia_https:client2", 2_227_715_753_047_683_665),
            ("", 0),
            ("   \t\r\n", 0),
        ] {
            assert_eq!(player_id(machine.as_bytes()), player, "{machine}");
        }
    }

    #[test]
    fn white_space_does_not_matter() {
        assert_eq!(player_id(b"  a b\n"), player_id(b"a b"));
        assert_ne!(player_id(b"deadbeef"), player_id(b"deadbeee"));
    }
}
