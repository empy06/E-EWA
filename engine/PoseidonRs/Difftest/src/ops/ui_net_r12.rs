//! Difftest op for Round 12 UI and world-networking ports:
//! - `MissionHtmlLocalization` (`engine/Poseidon/UI/Locale/MissionHtmlLocalization.cpp`)
//! - `InGameUIGroupUnitLabel` (`engine/Poseidon/UI/InGame/InGameUIGroupUnitLabel.hpp`)
//! - `NetTransportPlayerAckResponse` (`engine/Poseidon/Network/NetTransportPlayerAckResponse.hpp`)
//! - `NetTransportChannelInfo` (`engine/Poseidon/Network/NetTransportChannelInfo.hpp`)

use std::path::Path;

use poseidon_net::world::{build_player_ack_response_meta, convert_channel_metrics};
use poseidon_ui::{
    count_printf_conversions, format_group_unit_label, format_starts_with_placeholder,
    get_directory_path_len, is_stringtable_token_char, trailing_slash_byte,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_NET_R12];

pub const UI_NET_R12: Op =
    Op { name: "ui_net_r12", extension: "bin", seeds, prepare: no_setup, run };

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
fn push_u16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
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

    // Seed group 0: MissionHtmlLocalization helpers.
    type LocCase<'a> = (&'a [u8], &'a [u8], &'a [u8], u8);
    let loc_cases: &[LocCase<'_>] = &[
        (b"", b"", b"", b'a'),
        (b"plain text", b"mission.sqm", b"dir", b'Z'),
        (b"%%", b"a/b/c.html", b"dir/", b'0'),
        (b"%% %d", b"a\\b\\c.html", b"dir\\", b'_'),
        (b"Briefing: %s (%s, %d)", b"a/b\\c.html", b"a\\b", b'-'),
        (b" \t\n\x0b\x0c\r%s %10.2f", b"a\\b/c.html", b"a/b\\c", b'$'),
        (b"%-+ #012.34llx %zu %10.2f", b"/", b"a\\b/c", b'@'),
        (b"%", b"a/b/c", b"\\", 0x00),
        (b"%10", b"a/b\0c/d", b"/", 0x80),
        (b"%10.", b"\\leading", b"mixed\\path/end", 0xFF),
        (b"%10.2ll", b"dir/file", b"plain", b'9'),
        (b"a %d\0%s %d", b"x/y", b"x/y", b'z'),
        (b"%%%d%%", b"no_sep", b"x\\y", b'A'),
    ];
    for &(fmt, filename, path, ch) in loc_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_bytes(&mut b, fmt);
        push_bytes(&mut b, filename);
        push_bytes(&mut b, path);
        push_u8(&mut b, ch);
        out.push(b);
    }

    // Seed group 1: FormatGroupUnitLabel (including truncation cases).
    let label_cases: &[(i32, i32, bool, u32)] = &[
        (1, 0, true, 32),
        (12, 5, true, 32),
        (12, -1, true, 32),
        (12, 5, false, 32),
        (-3, 0, true, 32),
        (i32::MIN, i32::MAX, true, 32),
        (12345, 67890, true, 6),
        (12345, 67890, true, 1),
        (12345, 67890, true, 0),
        (0, 0, true, 4),
    ];
    for &(id, leader, show_suffix, out_size) in label_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_i32(&mut b, id);
        push_i32(&mut b, leader);
        push_u8(&mut b, u8::from(show_suffix));
        push_u32(&mut b, out_size);
        out.push(b);
    }

    // Seed group 2: BuildNetTransportPlayerAckResponseSetup metadata.
    let ack_cases: &[(bool, u16, u16, u16)] = &[
        (true, 0x0001, 0x0002, 0x0004),
        (false, 0x0001, 0x0002, 0x0004),
        (true, 0xF000, 0x00F0, 0x0F00),
        (false, 0xFFFF, 0x0000, 0x0000),
        (true, 0x0000, 0xABCD, 0x1234),
        (false, 0x0000, 0xABCD, 0x1234),
    ];
    for &(success, magic, vim, bcast) in ack_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_u8(&mut b, u8::from(success));
        push_u16(&mut b, magic);
        push_u16(&mut b, vim);
        push_u16(&mut b, bcast);
        out.push(b);
    }

    // Seed group 3: CollectNetTransportChannelMetrics conversions (including wrapping).
    type MetricCase = (u32, u32, u32, i32, i32, i32, u32, u32);
    let metric_cases: &[MetricCase] = &[
        (0, 0, 0, 0, 0, 0, 0, 0),
        (12_345, 9_999, 500, 0, -1, 2, 1_500_000, 2_000_000),
        (u32::MAX, u32::MAX, 1_000, -100, i32::MIN, i32::MAX, 1, u32::MAX),
        (999, 1_000, 1_001, 156, 255, -256, 42_000, 999_999),
    ];
    for &(avg_us, act_us, min_us, gm, gm_ping, gm_lost, ave_age, max_age) in metric_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        push_u32(&mut b, avg_us);
        push_u32(&mut b, act_us);
        push_u32(&mut b, min_us);
        push_i32(&mut b, gm);
        push_i32(&mut b, gm_ping);
        push_i32(&mut b, gm_lost);
        push_u32(&mut b, ave_age);
        push_u32(&mut b, max_age);
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_localization(&mut cur, out),
        1 => run_group_unit_label(&mut cur, out),
        2 => run_player_ack_response_meta(&mut cur, out),
        3 => run_channel_metrics(&mut cur, out),
        _ => {}
    }
}

fn run_localization(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(fmt), Some(filename), Some(path), Some(ch)) =
        (cur.read_bytes(), cur.read_bytes(), cur.read_bytes(), cur.read_u8())
    else {
        return;
    };
    out.int("conversions", count_printf_conversions(fmt) as i64);
    out.int("starts_with_placeholder", i64::from(format_starts_with_placeholder(fmt)));
    out.int("dir_len", get_directory_path_len(filename) as i64);
    out.int("trailing_slash", trailing_slash_byte(path) as i64);
    out.int("is_token_char", i64::from(is_stringtable_token_char(ch)));
}

fn run_group_unit_label(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(id), Some(leader), Some(show_u8), Some(out_size)) =
        (cur.read_i32(), cur.read_i32(), cur.read_u8(), cur.read_u32())
    else {
        return;
    };
    let show = show_u8 != 0;
    let formatted = format_group_unit_label(id, leader, show);
    let cap = (out_size as usize).min(256);
    if cap == 0 {
        out.bytes("label", b"");
        return;
    }
    let bytes = formatted.as_bytes();
    let n = bytes.len().min(cap - 1);
    out.bytes("label", &bytes[..n]);
}

fn run_player_ack_response_meta(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(success_u8), Some(magic), Some(vim), Some(bcast)) =
        (cur.read_u8(), cur.read_u16(), cur.read_u16(), cur.read_u16())
    else {
        return;
    };
    let meta = build_player_ack_response_meta(success_u8 != 0, magic, vim, bcast);
    out.int("flags", meta.flags as i64);
    out.int("set_distant", i64::from(meta.set_distant));
    out.int("check_connectivity", i64::from(meta.check_connectivity));
}

fn run_channel_metrics(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(avg_us),
        Some(act_us),
        Some(min_us),
        Some(gm),
        Some(gm_ping),
        Some(gm_lost),
        Some(ave_age),
        Some(max_age),
    ) = (
        cur.read_u32(),
        cur.read_u32(),
        cur.read_u32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_u32(),
        cur.read_u32(),
    )
    else {
        return;
    };
    let m = convert_channel_metrics(avg_us, act_us, min_us, gm, gm_ping, gm_lost, ave_age, max_age);
    out.int("latency_avg_ms", m.latency_avg_ms as i64);
    out.int("latency_act_ms", m.latency_act_ms as i64);
    out.int("latency_min_ms", m.latency_min_ms as i64);
    out.int("grow_mode", m.throughput_grow_mode as i64);
    out.int("ping_mode", m.throughput_ping_mode as i64);
    out.int("loss_mode", m.throughput_loss_mode as i64);
    out.float("ack_wait_avg_sec", m.ack_wait_avg_sec);
    out.float("ack_wait_max_sec", m.ack_wait_max_sec);
}
