//! Difftest op for Round 8 UI and world-networking ports:
//! - `DisplayConfig` (`engine/Poseidon/UI/Settings/DisplayConfig.cpp`)
//! - `NetTransportPlayerHandshake` (`engine/Poseidon/Network/NetTransportPlayerHandshake.cpp`)
//! - `NetTransportPlayerQueue` (`engine/Poseidon/Network/NetTransportPlayerQueue.cpp`)

use std::fmt::Write as _;
use std::path::Path;

use poseidon_net::world::{
    build_ack_player_packet, build_create_player_packet, build_net_transport_create_player_info,
    build_net_transport_delete_player_info, build_reconnect_player_packet,
    was_net_transport_create_player_name_truncated, CONNECT_RESULT_ERROR, CONNECT_RESULT_OK,
    CONNECT_RESULT_PASSWORD, CONNECT_RESULT_VERSION, CREATE_PLAYER_INFO_NAME_LENGTH,
    LEN_PASSWORD_NAME, LEN_PLAYER_NAME, MOD_LENGTH, VERSION_TAG_LENGTH,
};
use poseidon_ui::{
    is_display_windowed_size, normalize_display_monitor_and_mode,
    normalize_display_refresh_and_aspect, normalize_display_resolution,
    DISPLAY_STYLE_COUNT, DISPLAY_STYLE_LEGACY, DISPLAY_STYLE_MODERN,
    DISPLAY_WINDOW_MODE_BORDERLESS, DISPLAY_WINDOW_MODE_FULLSCREEN, DISPLAY_WINDOW_MODE_WINDOWED,
    ULTRAWIDE_CLAMP_16X9, ULTRAWIDE_CLAMP_21X9, ULTRAWIDE_CLAMP_COUNT, ULTRAWIDE_CLAMP_OFF,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_NET_R8];

pub const UI_NET_R8: Op = Op { name: "ui_net_r8", extension: "bin", seeds, prepare: no_setup, run };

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
fn push_bytes(b: &mut Vec<u8>, s: &[u8]) {
    push_i32(b, s.len() as i32);
    b.extend_from_slice(s);
}

fn hex_string(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        let _ = write!(s, "{byte:02x}");
    }
    s
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed group 0: DisplayConfig (IsWindowedSize + Normalize with lazy env tracking).
    let cases: &[(i32, i32, i32, i32, i32, i32, i32, i32, &[(i32, i32)], &[i32])] = &[
        (
            2,
            0,
            DISPLAY_WINDOW_MODE_BORDERLESS,
            0,
            0,
            0,
            DISPLAY_STYLE_MODERN,
            ULTRAWIDE_CLAMP_21X9,
            &[(1920, 1080)],
            &[60, 144],
        ),
        (
            2,
            1,
            DISPLAY_WINDOW_MODE_WINDOWED,
            800,
            600,
            0,
            DISPLAY_STYLE_LEGACY,
            ULTRAWIDE_CLAMP_16X9,
            &[(1920, 1080)],
            &[60, 144],
        ),
        (
            2,
            5,
            99,
            800,
            600,
            144,
            DISPLAY_STYLE_COUNT,
            ULTRAWIDE_CLAMP_COUNT,
            &[(1920, 1080)],
            &[60, 144],
        ),
        (
            1,
            -1,
            DISPLAY_WINDOW_MODE_FULLSCREEN,
            1920,
            0,
            75,
            -1,
            -1,
            &[(1920, 1080)],
            &[60, 144],
        ),
        (
            0,
            0,
            DISPLAY_WINDOW_MODE_FULLSCREEN,
            2560,
            1440,
            60,
            DISPLAY_STYLE_MODERN,
            ULTRAWIDE_CLAMP_OFF,
            &[],
            &[],
        ),
        (
            3,
            2,
            DISPLAY_WINDOW_MODE_FULLSCREEN,
            1920,
            1080,
            -30,
            DISPLAY_STYLE_LEGACY,
            ULTRAWIDE_CLAMP_21X9,
            &[(1280, 720), (1920, 1080)],
            &[60, 120],
        ),
    ];

    for &(mc, mon, wm, rw, rh, rr, ds, uw, res_list, rate_list) in cases {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_i32(&mut b, mc);
        push_i32(&mut b, mon);
        push_i32(&mut b, wm);
        push_i32(&mut b, rw);
        push_i32(&mut b, rh);
        push_i32(&mut b, rr);
        push_i32(&mut b, ds);
        push_i32(&mut b, uw);
        push_i32(&mut b, res_list.len() as i32);
        for &(w, h) in res_list {
            push_i32(&mut b, w);
            push_i32(&mut b, h);
        }
        push_i32(&mut b, rate_list.len() as i32);
        for &r in rate_list {
            push_i32(&mut b, r);
        }
        out.push(b);
    }

    // Seed group 1: NetTransportPlayerHandshake.
    let long_name = vec![b'N'; LEN_PLAYER_NAME + 8];
    let long_pass = vec![b'P'; LEN_PASSWORD_NAME + 8];
    let long_mod = vec![b'M'; MOD_LENGTH + 8];
    let long_vtag = vec![b'V'; VERSION_TAG_LENGTH + 8];

    for &(res, pno, magic_app, name, pass, mod_s, vtag, va, vr, bot, uid) in &[
        (
            CONNECT_RESULT_OK,
            1,
            0x1234_5678_i32,
            b"Alice".as_slice(),
            b"secret".as_slice(),
            b"@modA;@modB".as_slice(),
            b"1.99".as_slice(),
            199,
            196,
            0_u8,
            42,
        ),
        (
            CONNECT_RESULT_PASSWORD,
            -5,
            -1,
            long_name.as_slice(),
            long_pass.as_slice(),
            long_mod.as_slice(),
            long_vtag.as_slice(),
            200,
            190,
            1,
            -999,
        ),
        (
            CONNECT_RESULT_VERSION,
            0,
            0,
            b"".as_slice(),
            b"".as_slice(),
            b"".as_slice(),
            b"".as_slice(),
            0,
            0,
            0,
            0,
        ),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_i32(&mut b, res);
        push_i32(&mut b, pno);
        push_i32(&mut b, magic_app);
        push_bytes(&mut b, name);
        push_bytes(&mut b, pass);
        push_bytes(&mut b, mod_s);
        push_bytes(&mut b, vtag);
        push_i32(&mut b, va);
        push_i32(&mut b, vr);
        push_u8(&mut b, bot);
        push_i32(&mut b, uid);
        out.push(b);
    }

    // Seed group 2: NetTransportPlayerQueue.
    for &(player, name, mod_s, vtag, bot, alt_info_name) in &[
        (7, b"Bob".as_slice(), b"@core".as_slice(), b"2.01".as_slice(), 0_u8, b"Bob".as_slice()),
        (
            19,
            long_name.as_slice(),
            long_mod.as_slice(),
            long_vtag.as_slice(),
            1,
            b"Truncated".as_slice(),
        ),
        (-3, b"".as_slice(), b"".as_slice(), b"".as_slice(), 1, b"".as_slice()),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_i32(&mut b, player);
        push_bytes(&mut b, name);
        push_bytes(&mut b, mod_s);
        push_bytes(&mut b, vtag);
        push_u8(&mut b, bot);
        push_bytes(&mut b, alt_info_name);
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_display_config(&mut cur, out),
        1 => run_player_handshake(&mut cur, out),
        2 => run_player_queue(&mut cur, out),
        _ => {}
    }
}

fn run_display_config(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(mc),
        Some(mon),
        Some(wm),
        Some(rw),
        Some(rh),
        Some(rr),
        Some(ds),
        Some(uw),
        Some(res_count),
    ) = (
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
    )
    else {
        return;
    };
    if res_count < 0 || res_count > 64 {
        return;
    }
    let mut res_list = Vec::with_capacity(res_count as usize);
    for _ in 0..res_count {
        let (Some(w), Some(h)) = (cur.read_i32(), cur.read_i32()) else { return };
        res_list.push((w, h));
    }
    let Some(rate_count) = cur.read_i32() else { return };
    if rate_count < 0 || rate_count > 64 {
        return;
    }
    let mut rate_list = Vec::with_capacity(rate_count as usize);
    for _ in 0..rate_count {
        let Some(r) = cur.read_i32() else { return };
        rate_list.push(r);
    }

    out.int("is_win", i64::from(is_display_windowed_size(rw, rh)));

    let (m, wm, c1) = normalize_display_monitor_and_mode(mon, mc, wm);
    let mut res_calls = 0_i64;
    let (rw, rh, c2) = if rw != 0 || rh != 0 {
        res_calls += 1;
        normalize_display_resolution(wm, rw, rh, &res_list)
    } else {
        (rw, rh, false)
    };
    let mut rate_calls = 0_i64;
    let rates_slice: &[i32] = if rr != 0 {
        rate_calls += 1;
        &rate_list
    } else {
        &[]
    };
    let (rr, ds, uw, c3) = normalize_display_refresh_and_aspect(rr, rates_slice, ds, uw);

    out.int("changed", i64::from(c1 || c2 || c3));
    out.int("mon", m);
    out.int("wm", wm);
    out.int("rw", rw);
    out.int("rh", rh);
    out.int("rr", rr);
    out.int("ds", ds);
    out.int("uw", uw);
    out.int("res_calls", res_calls);
    out.int("rate_calls", rate_calls);
}

fn run_player_handshake(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(res),
        Some(pno),
        Some(magic_app),
        Some(name),
        Some(pass),
        Some(mod_s),
        Some(vtag),
        Some(va),
        Some(vr),
        Some(bot),
        Some(uid),
    ) = (
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_u8(),
        cur.read_i32(),
    )
    else {
        return;
    };

    out.text("ack_hex", hex_string(&build_ack_player_packet(res, pno)).as_bytes());
    out.text("recon_hex", hex_string(&build_reconnect_player_packet(pno)).as_bytes());
    let create =
        build_create_player_packet(magic_app, name, pass, mod_s, vtag, va, vr, bot != 0, uid);
    out.text("create_hex", hex_string(&create).as_bytes());
}

fn run_player_queue(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(player), Some(name), Some(mod_s), Some(vtag), Some(bot), Some(alt_info_name)) = (
        cur.read_i32(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_u8(),
        cur.read_bytes(),
    ) else {
        return;
    };

    let req = build_create_player_packet(0, name, b"", mod_s, vtag, 0, 0, bot != 0, 0);
    let mut out_player = -1;
    let mut out_bot = false;
    let mut out_name = [0xAA_u8; CREATE_PLAYER_INFO_NAME_LENGTH];
    let mut out_mod = [0xBB_u8; MOD_LENGTH];
    let mut out_vtag = [0xCC_u8; VERSION_TAG_LENGTH];
    build_net_transport_create_player_info(
        player,
        &req,
        &mut out_player,
        &mut out_bot,
        &mut out_name,
        &mut out_mod,
        &mut out_vtag,
    );

    out.int("player", out_player);
    out.int("bot", i64::from(out_bot));
    out.text("name_hex", hex_string(&out_name).as_bytes());
    out.text("mod_hex", hex_string(&out_mod).as_bytes());
    out.text("vtag_hex", hex_string(&out_vtag).as_bytes());
    let req_name = &req[8..8 + LEN_PLAYER_NAME];
    out.int(
        "trunc_same",
        i64::from(was_net_transport_create_player_name_truncated(req_name, &out_name)),
    );
    out.int(
        "trunc_alt",
        i64::from(was_net_transport_create_player_name_truncated(req_name, alt_info_name)),
    );
    out.int("del_player", build_net_transport_delete_player_info(player));
}
