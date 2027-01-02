//! Difftest op for Round 9 UI and world-networking ports:
//! - `DisplayStartupOverrides` (`engine/Poseidon/UI/Settings/DisplayStartupOverrides.hpp`)
//! - `GameSettingsConfig::ClampPreferredViewDistance` (`engine/Poseidon/UI/Settings/GameSettingsConfig.cpp`)
//! - `RateLimit::TokenBucket` (`engine/Poseidon/Network/RateLimit.hpp`)
//! - `WireBounds` (`engine/Poseidon/Network/WireBounds.hpp`)
//! - `NetTransportSessionCatalog` (`engine/Poseidon/Network/NetTransportSessionCatalog.cpp`)

use std::path::Path;

use poseidon_net::world::{
    session_catalog_find_by_endpoint, session_catalog_has_recent_port_candidate,
    session_catalog_is_expired, session_catalog_update_ping_ema, wire_decode_count_fits,
    wire_mul_fits_int, wire_range_in_bounds, wire_segment_in_bounds, wire_serial_within_span,
    wire_trailing_element_count, wire_valid_count, wire_valid_identifier, wire_valid_length,
    TokenBucket,
};
use poseidon_ui::{
    apply_display_startup_overrides, build_display_startup_overrides,
    clamp_preferred_view_distance, DisplayStartupOverrideRequest, DISPLAY_WINDOW_MODE_BORDERLESS,
    DISPLAY_WINDOW_MODE_FULLSCREEN, DISPLAY_WINDOW_MODE_WINDOWED,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_NET_R9];

pub const UI_NET_R9: Op = Op { name: "ui_net_r9", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_i64(&mut self) -> Option<i64> {
        let slice = self.data.get(self.pos..self.pos + 8)?;
        self.pos += 8;
        Some(i64::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.read_u32()?))
    }

    fn read_f64(&mut self) -> Option<f64> {
        let slice = self.data.get(self.pos..self.pos + 8)?;
        self.pos += 8;
        Some(f64::from_le_bytes(slice.try_into().ok()?))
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
fn push_i64(b: &mut Vec<u8>, v: i64) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn push_f32(b: &mut Vec<u8>, v: f32) {
    b.extend_from_slice(&v.to_bits().to_le_bytes());
}
fn push_f64(b: &mut Vec<u8>, v: f64) {
    b.extend_from_slice(&v.to_bits().to_le_bytes());
}
fn push_bytes(b: &mut Vec<u8>, s: &[u8]) {
    push_i32(b, s.len() as i32);
    b.extend_from_slice(s);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed group 0: DisplayStartupOverrides.
    type DisplayCase = (u8, Option<i32>, Option<i32>, Option<i32>, i32, i32, i32, i32, i32);
    let display_cases: &[DisplayCase] = &[
        (0, None, None, None, 800, 600, DISPLAY_WINDOW_MODE_BORDERLESS, 1920, 1080),
        (
            1,
            Some(DISPLAY_WINDOW_MODE_WINDOWED),
            None,
            None,
            1024,
            768,
            DISPLAY_WINDOW_MODE_FULLSCREEN,
            1920,
            1080,
        ),
        (1, None, Some(1280), None, 800, 600, DISPLAY_WINDOW_MODE_WINDOWED, 1280, 600),
        (
            0,
            Some(DISPLAY_WINDOW_MODE_FULLSCREEN),
            Some(2560),
            Some(1440),
            800,
            600,
            DISPLAY_WINDOW_MODE_WINDOWED,
            800,
            600,
        ),
    ];
    for &(explicit, wm, rw, rh, dw, dh, cfg_wm, cfg_rw, cfg_rh) in display_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_u8(&mut b, explicit);
        push_u8(&mut b, u8::from(wm.is_some()));
        push_i32(&mut b, wm.unwrap_or(0));
        push_u8(&mut b, u8::from(rw.is_some()));
        push_i32(&mut b, rw.unwrap_or(0));
        push_u8(&mut b, u8::from(rh.is_some()));
        push_i32(&mut b, rh.unwrap_or(0));
        push_i32(&mut b, dw);
        push_i32(&mut b, dh);
        push_i32(&mut b, cfg_wm);
        push_i32(&mut b, cfg_rw);
        push_i32(&mut b, cfg_rh);
        out.push(b);
    }

    // Seed group 1: ClampPreferredViewDistance.
    for &d in &[
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -100.0_f32,
        0.0_f32,
        99.9_f32,
        100.0_f32,
        900.0_f32,
        2345.5_f32,
        5000.0_f32,
        9999.0_f32,
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_f32(&mut b, d);
        out.push(b);
    }

    // Seed group 2: RateLimit::TokenBucket.
    let bucket_cases: &[(f64, f64, &[u32])] = &[
        (2.0, 3.0, &[1000, 1000, 1000, 1000, 1500, 1500]),
        (1.0, 2.0, &[u32::MAX - 400, u32::MAX - 400, u32::MAX - 400, 599, 599, 100_000]),
        (10.0, 0.0, &[0, 1000, 5000]),
        (f64::NAN, 2.0, &[1000, 2000]),
    ];
    for &(rate, burst, times) in bucket_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_f64(&mut b, rate);
        push_f64(&mut b, burst);
        push_i32(&mut b, times.len() as i32);
        for &t in times {
            push_u32(&mut b, t);
        }
        out.push(b);
    }

    // Seed group 3: WireBounds (all 9 predicates).
    type WireCase = (
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        u32,
        u32,
        u32,
        i64,
        i32,
        i32,
        i32,
        i32,
        i32,
        &'static [u8],
        i32,
    );
    let wire_cases: &[WireCase] = &[
        (5, 5, 100, 4, 5, 10, 10, 5, 15, 0, 100, 4, 3, 75, 25, b"_valid_Name1", 16),
        (-1, 5, i32::MAX, 2, i32::MAX, 1, 21, 5, 15, 5, 100, 4, 4, 75, 25, b"1bad", 16),
        (3, 10, 10, 0, 0, 0, u32::MAX - 1, 2, 5, 3, 100, 4, 0, 80, 25, b"toolong", 4),
        (0, 0, 100, -4, 0, -1, 2, u32::MAX - 3, 5, 0, 12, 12, 0, 0, 12, b"", 8),
    ];
    for &(
        cnt,
        cap,
        a,
        elem,
        off,
        span,
        serial,
        lo,
        hi,
        sspan,
        tot_sz,
        tot_seg,
        cur_seg,
        seg_off,
        seg_sz,
        ident,
        max_len,
    ) in wire_cases
    {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        push_i32(&mut b, cnt);
        push_i32(&mut b, cap);
        push_i32(&mut b, a);
        push_i32(&mut b, elem);
        push_i32(&mut b, off);
        push_i32(&mut b, span);
        push_u32(&mut b, serial);
        push_u32(&mut b, lo);
        push_u32(&mut b, hi);
        push_i64(&mut b, sspan);
        push_i32(&mut b, tot_sz);
        push_i32(&mut b, tot_seg);
        push_i32(&mut b, cur_seg);
        push_i32(&mut b, seg_off);
        push_i32(&mut b, seg_sz);
        push_bytes(&mut b, ident);
        push_i32(&mut b, max_len);
        out.push(b);
    }

    // Seed group 4: NetTransportSessionCatalog.
    let catalog_entries: &[(u32, u16, u32)] =
        &[(0x0102_0304, 2302, 100), (0x0506_0708, 2302, 200), (0x0102_0304, 2314, 195)];
    for &(q_ip, q_port, interval, to_try, now_s, min_retry, max_age, old_ping, new_ping) in &[
        (0x0102_0304_u32, 2302_u16, 12_u16, 15_i32, 200_u32, 10_u32, 100_u32, 40_u32, 80_u32),
        (0x0102_0304, 2314, 12, 15, 200, 10, 5, 40, 42),
        (0x0102_0304, 2303, 12, 15, 200, 10, 4, 0, 2),
        (0x0909_0909, 2302, 0, 15, u32::MAX, 10, 10, 100, 100),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 4);
        push_i32(&mut b, catalog_entries.len() as i32);
        for &(ip, port, lt) in catalog_entries {
            push_u32(&mut b, ip);
            push_u16(&mut b, port);
            push_u32(&mut b, lt);
        }
        push_u32(&mut b, q_ip);
        push_u16(&mut b, q_port);
        push_u16(&mut b, interval);
        push_i32(&mut b, to_try);
        push_u32(&mut b, now_s);
        push_u32(&mut b, min_retry);
        push_u32(&mut b, max_age);
        push_u32(&mut b, old_ping);
        push_u32(&mut b, new_ping);
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_display_startup_overrides(&mut cur, out),
        1 => run_clamp_view_distance(&mut cur, out),
        2 => run_token_bucket(&mut cur, out),
        3 => run_wire_bounds(&mut cur, out),
        4 => run_session_catalog(&mut cur, out),
        _ => {}
    }
}

fn run_display_startup_overrides(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(explicit),
        Some(has_wm),
        Some(wm),
        Some(has_rw),
        Some(rw),
        Some(has_rh),
        Some(rh),
        Some(dw),
        Some(dh),
        Some(cfg_wm),
        Some(cfg_rw),
        Some(cfg_rh),
    ) = (
        cur.read_u8(),
        cur.read_u8(),
        cur.read_i32(),
        cur.read_u8(),
        cur.read_i32(),
        cur.read_u8(),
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

    let req = DisplayStartupOverrideRequest {
        window_flag_explicit: explicit != 0,
        window_mode: (has_wm != 0).then_some(wm),
        resolution_width: (has_rw != 0).then_some(rw),
        resolution_height: (has_rh != 0).then_some(rh),
        default_window_width: dw,
        default_window_height: dh,
    };
    let ov = build_display_startup_overrides(&req);
    out.int("has_wm", i64::from(ov.window_mode.is_some()));
    out.int("ov_wm", ov.window_mode.unwrap_or(0));
    out.int("has_rw", i64::from(ov.resolution_width.is_some()));
    out.int("ov_rw", ov.resolution_width.unwrap_or(0));
    out.int("has_rh", i64::from(ov.resolution_height.is_some()));
    out.int("ov_rh", ov.resolution_height.unwrap_or(0));

    let (mut m, mut w, mut h) = (cfg_wm, cfg_rw, cfg_rh);
    let changed = apply_display_startup_overrides(&mut m, &mut w, &mut h, &ov);
    out.int("changed", i64::from(changed));
    out.int("cfg_wm", m);
    out.int("cfg_rw", w);
    out.int("cfg_rh", h);
}

fn run_clamp_view_distance(cur: &mut Cursor<'_>, out: &mut Dump) {
    let Some(d) = cur.read_f32() else { return };
    out.float("clamped", clamp_preferred_view_distance(d));
}

fn run_token_bucket(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(rate), Some(burst), Some(count)) = (cur.read_f64(), cur.read_f64(), cur.read_i32())
    else {
        return;
    };
    if !(0..=64).contains(&count) {
        return;
    }
    let mut bucket = TokenBucket::default();
    bucket.configure(rate, burst);
    let mut mask = 0_i64;
    for i in 0..count {
        let Some(t) = cur.read_u32() else { return };
        if bucket.try_consume(t) {
            mask |= 1_i64 << i;
        }
    }
    out.int("mask", mask);
    out.int("tokens", bucket.tokens.to_bits() as i64);
    out.int("last_ms", bucket.last_ms as i64);
    out.int("init", i64::from(bucket.initialized));
}

fn run_wire_bounds(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(cnt),
        Some(cap),
        Some(a),
        Some(elem),
        Some(off),
        Some(span),
        Some(serial),
        Some(lo),
        Some(hi),
        Some(sspan),
        Some(tot_sz),
        Some(tot_seg),
        Some(cur_seg),
        Some(seg_off),
        Some(seg_sz),
        Some(ident),
        Some(max_len),
    ) = (
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_u32(),
        cur.read_u32(),
        cur.read_u32(),
        cur.read_i64(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_bytes(),
        cur.read_i32(),
    )
    else {
        return;
    };

    out.int("valid_count", i64::from(wire_valid_count(cnt, cap)));
    out.int("valid_len", i64::from(wire_valid_length(cnt, cap)));
    out.int("mul_fits", i64::from(wire_mul_fits_int(a, elem)));
    out.int("range_ok", i64::from(wire_range_in_bounds(off, span, a)));
    out.int("trailing", wire_trailing_element_count(a, off, elem));
    out.int("serial_ok", i64::from(wire_serial_within_span(serial, lo, hi, sspan)));
    out.int("decode_ok", i64::from(wire_decode_count_fits(cnt, a)));
    out.int("seg_ok", i64::from(wire_segment_in_bounds(tot_sz, tot_seg, cur_seg, seg_off, seg_sz)));
    out.int("ident_ok", i64::from(wire_valid_identifier(ident, max_len)));
}

fn run_session_catalog(cur: &mut Cursor<'_>, out: &mut Dump) {
    let Some(count) = cur.read_i32() else { return };
    if !(0..=16).contains(&count) {
        return;
    }
    let mut ips = Vec::with_capacity(count as usize);
    let mut ports = Vec::with_capacity(count as usize);
    let mut last_times = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let (Some(ip), Some(port), Some(lt)) = (cur.read_u32(), cur.read_u16(), cur.read_u32())
        else {
            return;
        };
        ips.push(ip);
        ports.push(port);
        last_times.push(lt);
    }
    let (
        Some(q_ip),
        Some(q_port),
        Some(interval),
        Some(to_try),
        Some(now_s),
        Some(min_retry),
        Some(max_age),
        Some(old_ping),
        Some(new_ping),
    ) = (
        cur.read_u32(),
        cur.read_u16(),
        cur.read_u16(),
        cur.read_i32(),
        cur.read_u32(),
        cur.read_u32(),
        cur.read_u32(),
        cur.read_u32(),
        cur.read_u32(),
    )
    else {
        return;
    };

    out.int("find_idx", session_catalog_find_by_endpoint(&ips, &ports, q_ip, q_port));
    out.int(
        "has_recent",
        i64::from(session_catalog_has_recent_port_candidate(
            &ips,
            &ports,
            &last_times,
            q_ip,
            q_port,
            interval,
            to_try,
            now_s,
            min_retry,
        )),
    );
    let mut expired_mask = 0_i64;
    for (i, &lt) in last_times.iter().enumerate() {
        if session_catalog_is_expired(lt, now_s, max_age) {
            expired_mask |= 1_i64 << i;
        }
    }
    out.int("expired_mask", expired_mask);
    out.int("ping_ema", session_catalog_update_ping_ema(old_ping, new_ping) as i64);
}
