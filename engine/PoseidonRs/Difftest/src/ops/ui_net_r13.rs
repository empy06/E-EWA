//! Difftest op for Round 13 UI and world-networking ports:
//! - `LanguageRegistry::ParseCodepage` (`engine/Poseidon/UI/Locale/LanguageRegistry.cpp`)
//! - `MissionLanguageDetector` path helpers (`engine/Poseidon/UI/Locale/MissionLanguageDetector.cpp`)
//! - `NetTransportMessageSend` helpers (`engine/Poseidon/Network/NetTransportMessageSend.hpp`)

use std::path::Path;

use poseidon_net::world::{
    build_net_transport_broadcast_message_flags, build_net_transport_guaranteed_message_flags,
    net_transport_max_guaranteed_payload, send_net_transport_message_fragments,
};
use poseidon_ui::{
    ensure_trailing_slash, is_mission_relative_asset_path, normalize_mission_relative_path,
    parse_codepage, CODEPAGE_CP1250, CODEPAGE_CP1251, CODEPAGE_CP1252, CODEPAGE_UTF8,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_NET_R13];

pub const UI_NET_R13: Op =
    Op { name: "ui_net_r13", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_u16(&mut self) -> Option<u16> {
        let slice = self.data.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(u16::from_le_bytes(slice.try_into().ok()?))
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
fn push_u16(b: &mut Vec<u8>, v: u16) {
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

    // Seed group 0: ParseCodepage.
    let cp_cases: &[(&[u8], i32)] = &[
        (b"", CODEPAGE_CP1252),
        (b"\0CP1250", CODEPAGE_CP1251),
        (b"CP1250", CODEPAGE_UTF8),
        (b"cp1250", CODEPAGE_UTF8),
        (b"Cp1251", CODEPAGE_UTF8),
        (b"CP1252", CODEPAGE_UTF8),
        (b"utf8", CODEPAGE_CP1252),
        (b"UTF-8", CODEPAGE_CP1252),
        (b"utf-8\0extra", CODEPAGE_CP1252),
        (b"unknown", CODEPAGE_CP1250),
        (b"CP1250 ", CODEPAGE_CP1251),
    ];
    for &(s, fallback) in cp_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_bytes(&mut b, s);
        push_i32(&mut b, fallback);
        out.push(b);
    }

    // Seed group 1: MissionLanguageDetector path helpers.
    let path_cases: &[&[u8]] = &[
        b"",
        b"/",
        b"\\",
        b"///\\\\\\",
        b"dir",
        b"dir/",
        b"dir\\",
        b"a\\b",
        b"foo.ogg",
        b"/foo.ogg",
        b"\\foo.ogg",
        b"sound/foo.ogg",
        b"sound\\foo.ogg",
        b"\\Sound\\Radio\\Msg01.OGG",
        b"/a/B\\c/",
        b"foo.ogg\0sound/bar.ogg",
        b"\0/bar",
    ];
    for &p in path_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_bytes(&mut b, p);
        out.push(b);
    }

    // Seed group 2: NetTransportMessageSend flags and maxGuaranteedPayload clamp.
    let flag_cases: &[(bool, bool, i32)] = &[
        (false, false, 1024),
        (true, false, 512),
        (false, true, 256),
        (true, true, 0),
        (true, true, -10),
    ];
    for &(guaranteed, urgent, max_message) in flag_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_u8(&mut b, u8::from(guaranteed));
        push_u8(&mut b, u8::from(urgent));
        push_i32(&mut b, max_message);
        out.push(b);
    }

    // Seed group 3: SendNetTransportMessageFragments.
    let frag_cases: &[(i32, i32, u16, i32)] = &[
        (512, 512, 0x8000, -1),
        (1200, 512, 0x8000, -1),
        (1200, 512, 0xC000, 2),
        (1, 512, 0x0000, -1),
        (0, 512, 0x8000, -1),
        (100, 0, 0x8000, -1),
        (-5, 512, 0x8000, -1),
        (100, -1, 0x8000, -1),
    ];
    for &(buf_size, max_msg, base_flags, fail_after) in frag_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        push_i32(&mut b, buf_size);
        push_i32(&mut b, max_msg);
        push_u16(&mut b, base_flags);
        push_i32(&mut b, fail_after);
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_parse_codepage(&mut cur, out),
        1 => run_mission_paths(&mut cur, out),
        2 => run_send_flags(&mut cur, out),
        3 => run_send_fragments(&mut cur, out),
        _ => {}
    }
}

fn run_parse_codepage(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(s), Some(fallback)) = (cur.read_bytes(), cur.read_i32()) else {
        return;
    };
    out.int("codepage", parse_codepage(s, fallback) as i64);
}

fn run_mission_paths(cur: &mut Cursor<'_>, out: &mut Dump) {
    let Some(p) = cur.read_bytes() else {
        return;
    };
    out.text("trailing", &ensure_trailing_slash(p));
    out.int("is_rel_asset", i64::from(is_mission_relative_asset_path(p)));
    out.text("normalized", &normalize_mission_relative_path(p));
}

fn run_send_flags(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(guaranteed_u8), Some(urgent_u8), Some(max_msg)) =
        (cur.read_u8(), cur.read_u8(), cur.read_i32())
    else {
        return;
    };
    let guaranteed = guaranteed_u8 != 0;
    let urgent = urgent_u8 != 0;
    out.int("guaranteed_flags", build_net_transport_guaranteed_message_flags(urgent) as i64);
    out.int(
        "broadcast_flags",
        build_net_transport_broadcast_message_flags(guaranteed, urgent) as i64,
    );
    out.int("max_guaranteed_payload", net_transport_max_guaranteed_payload(max_msg) as i64);
}

fn run_send_fragments(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(buf_size), Some(max_msg), Some(base_flags), Some(fail_after)) =
        (cur.read_i32(), cur.read_i32(), cur.read_u16(), cur.read_i32())
    else {
        return;
    };
    if buf_size > 0
        && max_msg > 0
        && (i64::from(buf_size) + i64::from(max_msg) - 1) / i64::from(max_msg) > 256
    {
        return;
    }
    let mut sizes = Vec::new();
    let mut flags = Vec::new();
    let mut idx = 0_i32;
    let ok = send_net_transport_message_fragments(buf_size, max_msg, base_flags, |sz, fl| {
        sizes.push(sz);
        flags.push(fl);
        let cont = fail_after < 0 || idx + 1 < fail_after;
        idx += 1;
        cont
    });
    out.int("ok", i64::from(ok));
    out.int("count", sizes.len() as i64);
    for (i, (&sz, &fl)) in sizes.iter().zip(flags.iter()).enumerate() {
        out.int(&format!("sz_{i}"), sz as i64);
        out.int(&format!("fl_{i}"), fl as i64);
    }
}
