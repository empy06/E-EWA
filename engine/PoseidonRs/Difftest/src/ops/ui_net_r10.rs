//! Difftest op for Round 10 UI and world-networking ports:
//! - `ControlsConfig` (`engine/Poseidon/UI/Settings/ControlsConfig.cpp`)
//! - `ContextControlsConfig` (`engine/Poseidon/UI/Settings/ContextControlsConfig.cpp`)
//! - `NetTransportAddress` (`engine/Poseidon/Network/NetTransportAddress.hpp`)
//! - `NetTransportClientSession` (`engine/Poseidon/Network/NetTransportClientSession.cpp`)
//! - `NetTransportPlayerQueuePolicy` (`engine/Poseidon/Network/NetTransportPlayerQueuePolicy.hpp`)

use std::path::Path;

use poseidon_net::world::{
    decode_net_transport_url_address, find_net_transport_pending_create_player,
    format_default_loopback_address, read_net_transport_client_last_msg_age_reported,
    read_net_transport_client_session_terminated, update_net_transport_client_dropped_state,
    NTR_OTHER, NTR_TIMEOUT,
};
use poseidon_ui::{
    context_controls_prefix, has_any_modifier, is_kbm_code, normalize_modifier_list,
    should_seed_context_defaults, INPUT_DEVICE_KEYBOARD, INPUT_DEVICE_MASK, INPUT_DEVICE_MOUSE,
    INPUT_DEVICE_STICK, INPUT_DEVICE_STICK_AXIS, INPUT_DEVICE_STICK_POV,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_NET_R10];

pub const UI_NET_R10: Op =
    Op { name: "ui_net_r10", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_u64(&mut self) -> Option<u64> {
        let slice = self.data.get(self.pos..self.pos + 8)?;
        self.pos += 8;
        Some(u64::from_le_bytes(slice.try_into().ok()?))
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
fn push_u64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn push_bytes(b: &mut Vec<u8>, s: &[u8]) {
    push_i32(b, s.len() as i32);
    b.extend_from_slice(s);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed group 0: ControlsConfig (IsKbmCode, normalize_modifier_list, has_any_modifier).
    let controls_cases: &[(i32, &[i32], usize)] = &[
        (-1, &[], 3),
        (INPUT_DEVICE_KEYBOARD | 0x1e, &[42], 4),
        (INPUT_DEVICE_MOUSE | 2, &[-1, 5, 9, -1], 2),
        (INPUT_DEVICE_STICK | 0, &[-1, -1], 2),
        (INPUT_DEVICE_STICK_AXIS | 3, &[0], 1),
        (INPUT_DEVICE_STICK_POV | 4, &[10, 20, 30], 0),
    ];
    for &(code, mods, target_len) in controls_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_i32(&mut b, code);
        push_i32(&mut b, mods.len() as i32);
        for &m in mods {
            push_i32(&mut b, m);
        }
        push_i32(&mut b, target_len as i32);
        out.push(b);
    }

    // Seed group 1: ContextControlsConfig (ContextPrefix, should_seed_context_defaults).
    for &(ctx, ver) in &[
        (0, -1),
        (1, 0),
        (2, 1),
        (3, 2),
        (4, 3),
        (5, 4),
        (6, 0),
        (7, 2),
        (8, 3),
        (9, 1),
        (10, 3),
        (11, 2),
        (12, 3),
        (13, 0),
        (-1, 5),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_i32(&mut b, ctx);
        push_i32(&mut b, ver);
        out.push(b);
    }

    // Seed group 2: NetTransportAddress (DecodeNetTransportUrlAddress, loopback format).
    let addr_cases: &[(&[u8], i32, i32)] = &[
        (b"10.0.0.1", 2302, 2302),
        (b"10.0.0.1:2314", 2302, 2314),
        (b"[::1]: +2305abc", 2302, 0),
        (b"host:-12", 2302, -1),
        (b"host:notanum", 2302, 65535),
        (b":8080", 2302, 8080),
        (b"", 2302, 12345),
    ];
    for &(addr, default_port, fmt_port) in addr_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_bytes(&mut b, addr);
        push_i32(&mut b, default_port);
        push_i32(&mut b, fmt_port);
        out.push(b);
    }

    // Seed group 3: NetTransportClientSession.
    let session_cases: &[(u64, u64, bool, bool, bool, bool, i32)] = &[
        (1_500_000, 500_000, true, false, false, false, NTR_OTHER as i32),
        (0, u64::MAX, true, true, true, false, NTR_OTHER as i32),
        (2_000_000, 2_000_000, true, false, true, false, NTR_OTHER as i32),
        (5_000_000, 1_000_000, false, false, false, false, NTR_OTHER as i32),
        (5_000_000, 1_000_000, false, false, true, true, NTR_TIMEOUT as i32),
    ];
    for &(now, last_rep, has_ch, am_bot, dropped, init_term, init_why) in session_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        push_u64(&mut b, now);
        push_u64(&mut b, last_rep);
        push_u8(&mut b, u8::from(has_ch));
        push_u8(&mut b, u8::from(am_bot));
        push_u8(&mut b, u8::from(dropped));
        push_u8(&mut b, u8::from(init_term));
        push_i32(&mut b, init_why);
        out.push(b);
    }

    // Seed group 4: NetTransportPlayerQueuePolicy (FindNetTransportPendingCreatePlayer).
    let queue_cases: &[(&[i32], i32)] =
        &[(&[], 7), (&[3, 7, 9, 7], 7), (&[3, 7, 9], 9), (&[3, 7, 9], 42), (&[0, -1, 5], -1)];
    for &(ids, target) in queue_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 4);
        push_i32(&mut b, ids.len() as i32);
        for &id in ids {
            push_i32(&mut b, id);
        }
        push_i32(&mut b, target);
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_controls_config(&mut cur, out),
        1 => run_context_controls_config(&mut cur, out),
        2 => run_net_transport_address(&mut cur, out),
        3 => run_net_transport_client_session(&mut cur, out),
        4 => run_net_transport_player_queue_policy(&mut cur, out),
        _ => {}
    }
}

fn run_controls_config(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(code), Some(count)) = (cur.read_i32(), cur.read_i32()) else { return };
    if !(0..=64).contains(&count) {
        return;
    }
    let mut mods = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let Some(m) = cur.read_i32() else { return };
        mods.push(m);
    }
    let Some(target_len) = cur.read_i32() else { return };
    if !(0..=64).contains(&target_len) {
        return;
    }

    out.int(
        "is_kbm",
        i64::from(is_kbm_code(code, INPUT_DEVICE_MASK, INPUT_DEVICE_KEYBOARD, INPUT_DEVICE_MOUSE)),
    );
    out.int("has_any_before", i64::from(has_any_modifier(&mods)));
    normalize_modifier_list(&mut mods, target_len as usize);
    out.int("norm_len", mods.len() as i64);
    for (i, &m) in mods.iter().enumerate() {
        out.int(&format!("mod_{i}"), m as i64);
    }
    out.int("has_any_after", i64::from(has_any_modifier(&mods)));
}

fn run_context_controls_config(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(ctx), Some(ver)) = (cur.read_i32(), cur.read_i32()) else { return };
    let prefix = context_controls_prefix(ctx);
    let prefix_str = std::str::from_utf8(&prefix[..prefix.len() - 1]).unwrap_or("");
    out.str("prefix", prefix_str);
    out.int("seed_defaults", i64::from(should_seed_context_defaults(ver)));
}

fn run_net_transport_address(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(addr), Some(default_port), Some(fmt_port)) =
        (cur.read_bytes(), cur.read_i32(), cur.read_i32())
    else {
        return;
    };
    let (ip, port) = decode_net_transport_url_address(addr, default_port);
    out.str("ip", &String::from_utf8_lossy(ip));
    out.int("port", port as i64);

    let mut buf = [0u8; 64];
    let n = format_default_loopback_address(fmt_port, &mut buf);
    out.str("loopback", &String::from_utf8_lossy(&buf[..n]));
}

fn run_net_transport_client_session(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(now),
        Some(last_rep),
        Some(has_ch),
        Some(am_bot),
        Some(dropped),
        Some(init_term),
        Some(init_why),
    ) = (
        cur.read_u64(),
        cur.read_u64(),
        cur.read_u8(),
        cur.read_u8(),
        cur.read_u8(),
        cur.read_u8(),
        cur.read_i32(),
    )
    else {
        return;
    };

    out.float("age_reported", read_net_transport_client_last_msg_age_reported(now, last_rep));

    let (mut t1, mut w1) = (init_term != 0, init_why);
    let r1 = update_net_transport_client_dropped_state(
        am_bot != 0,
        dropped != 0,
        &mut t1,
        &mut w1,
        NTR_TIMEOUT as i32,
    );
    out.int("drop_ret", i64::from(r1));
    out.int("drop_term", i64::from(t1));
    out.int("drop_why", w1 as i64);

    let (mut t2, mut w2) = (init_term != 0, init_why);
    let r2 = read_net_transport_client_session_terminated(
        has_ch != 0,
        am_bot != 0,
        dropped != 0,
        &mut t2,
        &mut w2,
        NTR_TIMEOUT as i32,
    );
    out.int("term_ret", i64::from(r2));
    out.int("term_state", i64::from(t2));
    out.int("term_why", w2 as i64);
}

fn run_net_transport_player_queue_policy(cur: &mut Cursor<'_>, out: &mut Dump) {
    let Some(count) = cur.read_i32() else { return };
    if !(0..=64).contains(&count) {
        return;
    }
    let mut ids = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let Some(id) = cur.read_i32() else { return };
        ids.push(id);
    }
    let Some(target) = cur.read_i32() else { return };
    out.int("found_idx", find_net_transport_pending_create_player(&ids, target) as i64);
}
