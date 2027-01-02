//! Difftest op for Round 11 UI and world-networking ports:
//! - `GraphicsApply` (`engine/Poseidon/UI/Settings/GraphicsApply.cpp`)
//! - `AutoComplete` (`engine/Poseidon/UI/Locale/AutoComplete.cpp`)
//! - `HttpTestRewrite` (`engine/Poseidon/Network/HttpTestRewrite.cpp`)
//! - `NetTransportClientControlMessage` (`engine/Poseidon/Network/NetTransportClientControlMessage.hpp`)

use std::path::Path;

use poseidon_net::world::{
    build_ack_player_packet, build_terminate_session_packet, is_http_test_rewrite_valid,
    try_handle_net_transport_client_control_message, CONNECT_RESULT_ERROR, CONNECT_RESULT_NONE,
    CONNECT_RESULT_OK, MAGIC_ACK_PLAYER, MAGIC_TERMINATE_SESSION, NTR_BANNED, NTR_KICKED,
    NTR_OTHER, NTR_TIMEOUT,
};
use poseidon_ui::{
    autocomplete_is_part_of_word, autocomplete_typed_word_start, autocomplete_word_filter,
    graphics_object_lod_tier_to_bias, graphics_terrain_grid_for_tier, graphics_vsync_to_interval,
    GRAPHICS_TIER_EXTREME, GRAPHICS_TIER_HIGH, GRAPHICS_TIER_LOW, GRAPHICS_TIER_MEDIUM,
    GRAPHICS_TIER_OFF, GRAPHICS_TIER_ULTRA, GRAPHICS_VSYNC_ADAPTIVE, GRAPHICS_VSYNC_OFF,
    GRAPHICS_VSYNC_ON,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_NET_R11];

pub const UI_NET_R11: Op =
    Op { name: "ui_net_r11", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_u32(&mut self) -> Option<u32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(u32::from_le_bytes(slice.try_into().ok()?))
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
fn push_i32(b: &mut Vec<u8>, v: i32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn push_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn push_bytes(b: &mut Vec<u8>, s: &[u8]) {
    push_i32(b, s.len() as i32);
    b.extend_from_slice(s);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed group 0: GraphicsApply (TerrainGridForTier, ObjectLodTierToBias, VsyncToInterval).
    let graphics_cases: &[(i32, i32)] = &[
        (GRAPHICS_TIER_OFF, GRAPHICS_VSYNC_OFF),
        (GRAPHICS_TIER_LOW, GRAPHICS_VSYNC_ON),
        (GRAPHICS_TIER_MEDIUM, GRAPHICS_VSYNC_ADAPTIVE),
        (GRAPHICS_TIER_HIGH, 3),
        (GRAPHICS_TIER_ULTRA, -1),
        (GRAPHICS_TIER_EXTREME, GRAPHICS_VSYNC_OFF),
        (-1, GRAPHICS_VSYNC_ON),
        (99, GRAPHICS_VSYNC_ADAPTIVE),
    ];
    for &(tier, vsync) in graphics_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_i32(&mut b, tier);
        push_i32(&mut b, vsync);
        out.push(b);
    }

    // Seed group 1: AutoComplete (IsPartOfWord, WordFilter, GetTypedWord start).
    let ac_cases: &[(u8, u8, &[u8], i32)] = &[
        (b'a', b'a', b"hello world", 5),
        (b'Z', b'Z', b"hello world", 11),
        (b'0', b'9', b"hello \"foo_bar", 14),
        (b'_', b'_', b"hello ", 6),
        (b'"', b'"', b"abc", 0),
        (b' ', b' ', b"abc", -3),
        (b'-', 0x00, b"a bc", 4),
        (0x80, 0xC3, b"foo_123+bar", 7),
        (0xFF, 0xFF, b"a bc", 100),
    ];
    for &(c, first, text, caret) in ac_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_u8(&mut b, c);
        push_u8(&mut b, first);
        push_bytes(&mut b, text);
        push_i32(&mut b, caret);
        out.push(b);
    }

    // Seed group 2: HttpTestRewrite (IsHttpTestRewriteValid).
    let rewrite_cases: &[(&[u8], &[u8])] = &[
        (b"http://example.com/a", b"http://127.0.0.1:8080/a"),
        (b"https://example.com/a", b"http://localhost:3000"),
        (b"https://example.com", b"http://[::1]:9000/x"),
        (b"ftp://example.com", b"http://127.0.0.1:8080"),
        (b"HTTP://example.com", b"http://127.0.0.1:8080"),
        (b"http://example.com", b"https://127.0.0.1:8080"),
        (b"http://example.com", b"http://127.0.0.1/no-port"),
        (b"", b""),
    ];
    for &(src, dst) in rewrite_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_bytes(&mut b, src);
        push_bytes(&mut b, dst);
        out.push(b);
    }

    // Seed group 3: NetTransportClientControlMessage.
    let ack_ok = build_ack_player_packet(CONNECT_RESULT_OK, 42);
    let ack_err = build_ack_player_packet(CONNECT_RESULT_ERROR, 99);
    let term_kicked = build_terminate_session_packet(NTR_KICKED);
    let term_banned = build_terminate_session_packet(NTR_BANNED);
    type CtrlCase<'a> = (u32, &'a [u8], i32, i32, bool, i32);
    let ctrl_cases: &[CtrlCase<'_>] = &[
        (MAGIC_ACK_PLAYER, &ack_ok[..11], CONNECT_RESULT_NONE, -1, false, NTR_OTHER as i32),
        (MAGIC_ACK_PLAYER, &ack_ok, CONNECT_RESULT_NONE, -1, false, NTR_OTHER as i32),
        (MAGIC_ACK_PLAYER, &ack_err, CONNECT_RESULT_OK, 42, false, NTR_OTHER as i32),
        (MAGIC_TERMINATE_SESSION, &term_kicked, CONNECT_RESULT_OK, 7, false, NTR_OTHER as i32),
        (MAGIC_TERMINATE_SESSION, &[1, 2, 3], CONNECT_RESULT_NONE, -1, false, NTR_BANNED as i32),
        (0x1234_5678, &term_banned, CONNECT_RESULT_NONE, 3, false, NTR_TIMEOUT as i32),
    ];
    for &(magic, payload, ack, pno, term, why) in ctrl_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        push_u32(&mut b, magic);
        push_bytes(&mut b, payload);
        push_i32(&mut b, ack);
        push_i32(&mut b, pno);
        push_u8(&mut b, u8::from(term));
        push_i32(&mut b, why);
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_graphics_apply(&mut cur, out),
        1 => run_autocomplete(&mut cur, out),
        2 => run_http_test_rewrite(&mut cur, out),
        3 => run_client_control_message(&mut cur, out),
        _ => {}
    }
}

fn run_graphics_apply(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(tier), Some(vsync)) = (cur.read_i32(), cur.read_i32()) else { return };
    out.float("terrain_grid", graphics_terrain_grid_for_tier(tier));
    out.float("object_lod_bias", graphics_object_lod_tier_to_bias(tier));
    out.int("vsync_interval", graphics_vsync_to_interval(vsync) as i64);
}

fn run_autocomplete(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(c), Some(first), Some(text), Some(caret)) =
        (cur.read_u8(), cur.read_u8(), cur.read_bytes(), cur.read_i32())
    else {
        return;
    };
    out.int("is_part_of_word", i64::from(autocomplete_is_part_of_word(c)));
    out.int("word_filter", i64::from(autocomplete_word_filter(first)));
    out.int("word_start", autocomplete_typed_word_start(text, caret) as i64);
}

fn run_http_test_rewrite(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(src), Some(dst)) = (cur.read_bytes(), cur.read_bytes()) else { return };
    out.int("valid", i64::from(is_http_test_rewrite_valid(src, dst)));
}

fn run_client_control_message(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(magic), Some(payload), Some(mut ack), Some(mut pno), Some(term_u8), Some(mut why)) = (
        cur.read_u32(),
        cur.read_bytes(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_u8(),
        cur.read_i32(),
    ) else {
        return;
    };
    let mut term = term_u8 != 0;
    let handled = try_handle_net_transport_client_control_message(
        magic, payload, &mut ack, &mut pno, &mut term, &mut why,
    );
    out.int("handled", i64::from(handled));
    out.int("ack_player", ack as i64);
    out.int("player_no", pno as i64);
    out.int("terminated", i64::from(term));
    out.int("why", why as i64);
}
