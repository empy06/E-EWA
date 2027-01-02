//! Difftest op for Round 14 UI locale and world-networking ports:
//! - `SupportedLanguages` alias prefix matching (`engine/Poseidon/UI/Locale/SupportedLanguages.cpp`)
//! - `NetTransportFragmentQueue` dispatch classifier (`engine/Poseidon/Network/NetTransportFragmentQueue.hpp`)
//! - `NetTransportPlayerAllocation` slot check (`engine/Poseidon/Network/NetTransportPlayerAllocation.hpp`)
//! - `NetTransportPlayerMonitor` dropped-player predicate (`engine/Poseidon/Network/NetTransportPlayerMonitor.hpp`)

use std::path::Path;

use poseidon_net::world::{
    classify_net_transport_fragment_action, evaluate_net_transport_create_player_slot,
    net_transport_create_player_slot_end, should_net_transport_destroy_dropped_player,
    MSG_CLOSING_FLAG, MSG_PART_FLAG, MSG_URGENT_FLAG,
};
use poseidon_ui::{is_posix_locale_alias_match, is_supported_language_alias_match};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_NET_R14];

pub const UI_NET_R14: Op =
    Op { name: "ui_net_r14", extension: "bin", seeds, prepare: no_setup, run };

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn read_u8(&mut self) -> Option<u8> {
        let &b = self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_u32(&mut self) -> Option<u32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(u32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.read_i32()?;
        if len < 0 {
            return None;
        }
        let end = self.pos.checked_add(len as usize)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }
}

fn push_u8(b: &mut Vec<u8>, v: u8) {
    b.push(v);
}
fn push_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn push_i32(b: &mut Vec<u8>, v: i32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn push_bytes(b: &mut Vec<u8>, s: &[u8]) {
    push_i32(b, s.len() as i32);
    b.extend_from_slice(s);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed group 0: SupportedLanguages alias prefix matchers.
    let alias_cases: &[(&[u8], &[u8])] = &[
        (b"en", b""),
        (b"e", b"en"),
        (b"en", b"en"),
        (b"EN", b"en"),
        (b"en_US", b"en"),
        (b"En.UTF-8", b"en"),
        (b"en@latin", b"en"),
        (b"en-GB", b"en"),
        (b"eng", b"en"),
        (b"en/US", b"en"),
        (b"EN_US.UTF-8", b"en"),
        (b"cs_CZ", b"cs"),
        (b"cs-CZ", b"cs"),
        (b"pt_BR", b"pt_BR"),
        (b"pt_br", b"pt_BR"),
    ];
    for &(lang, alias) in alias_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_bytes(&mut b, lang);
        push_bytes(&mut b, alias);
        out.push(b);
    }

    // Seed group 1: NetTransportFragmentQueue dispatch classifier.
    let part = MSG_PART_FLAG as u32;
    let close = MSG_CLOSING_FLAG as u32;
    let urgent = MSG_URGENT_FLAG as u32;
    let flag_cases: &[u32] = &[
        0,
        close,
        urgent,
        urgent | close,
        part,
        part | close,
        part | urgent,
        part | urgent | close,
        part | urgent | close | 0x8000,
    ];
    for &flags in flag_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_u32(&mut b, flags);
        out.push(b);
    }

    // Seed group 2: NetTransportPlayerAllocation slot end & result check.
    let alloc_cases: &[(i32, i32, i32, i32, u32)] = &[
        (10, 5, 10, 16, 0),
        (10, 5, 15, 16, 0),
        (10, 5, 10, 2, 1),
        (10, 5, 10, 2, 0),
        (10, 5, 10, 0, 100),
        (10, 5, 10, 2, u32::MAX),
        (i32::MAX, 1, i32::MAX, 10, 0),
        (0, 0, 0, 10, 0),
    ];
    for &(unique_id, unique_to_try, player, max_players, user_count) in alloc_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_i32(&mut b, unique_id);
        push_i32(&mut b, unique_to_try);
        push_i32(&mut b, player);
        push_i32(&mut b, max_players);
        push_u32(&mut b, user_count);
        out.push(b);
    }

    // Seed group 3: NetTransportPlayerMonitor ShouldNetTransportDestroyDroppedPlayer.
    let monitor_cases: &[(i32, i32, bool)] = &[
        (5, 1, true),
        (1, 1, true),
        (5, 1, false),
        (1, 1, false),
        (0, 0, true),
        (-1, 0, true),
    ];
    for &(player, bot_id, dropped) in monitor_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        push_i32(&mut b, player);
        push_i32(&mut b, bot_id);
        push_u8(&mut b, u8::from(dropped));
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_locale_alias(&mut cur, out),
        1 => run_fragment_action(&mut cur, out),
        2 => run_player_allocation(&mut cur, out),
        3 => run_player_monitor(&mut cur, out),
        _ => {}
    }
}

fn run_locale_alias(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(lang), Some(alias)) = (cur.read_bytes(), cur.read_bytes()) else {
        return;
    };
    out.int("supported_match", i64::from(is_supported_language_alias_match(lang, alias)));
    out.int("posix_match", i64::from(is_posix_locale_alias_match(lang, alias)));
}

fn run_fragment_action(cur: &mut Cursor<'_>, out: &mut Dump) {
    let Some(flags) = cur.read_u32() else {
        return;
    };
    out.int("action", classify_net_transport_fragment_action(flags) as i64);
}

fn run_player_allocation(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(unique_id),
        Some(unique_to_try),
        Some(player),
        Some(max_players),
        Some(user_count),
    ) = (cur.read_i32(), cur.read_i32(), cur.read_i32(), cur.read_i32(), cur.read_u32())
    else {
        return;
    };
    let player_end = net_transport_create_player_slot_end(unique_id, unique_to_try);
    out.int("player_end", player_end as i64);
    out.int(
        "result",
        evaluate_net_transport_create_player_slot(player, player_end, max_players, user_count)
            as i64,
    );
}

fn run_player_monitor(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(player), Some(bot_id), Some(dropped_u8)) =
        (cur.read_i32(), cur.read_i32(), cur.read_u8())
    else {
        return;
    };
    out.int(
        "destroy",
        i64::from(should_net_transport_destroy_dropped_player(player, bot_id, dropped_u8 != 0)),
    );
}
