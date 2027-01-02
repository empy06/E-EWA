//! Difftest op for Round 5 UI and world-networking ports:
//! - `HtmlTextWrap` (`IsWrapWhitespace`, `ComputeWrapBreaks`)
//! - `OptionsScrollList` (`SlotForControlIdc`, permissions, UTF-8/marquee/format)
//! - `GamepadConfig` (`IsGamepadCode`, `Normalize`)
//! - `AudioConfig` (`Normalize` volume clamp)
//! - `NetTransportMessageAge` (`ComputeNetTransportMessageAge`)
//! - `NetTransportPlayerValidationPolicy`
//! - `NetTransportSessionPolicy` (`IsNetTransportSessionFull`, fallback session name)

use std::path::Path;

use poseidon_net::world::{
    build_net_transport_session_name_fallback, compute_net_transport_message_age,
    evaluate_net_transport_create_player_request, is_net_transport_session_full,
};
use poseidon_ui::{
    can_row_adjust_value, can_row_invoke_action, can_row_open_binding, can_row_receive_focus,
    compute_wrap_breaks, format_cell, format_marquee, format_truncated, is_gamepad_code,
    is_wrap_whitespace, marquee_offset, normalize_audio_volumes, normalize_gamepad_config,
    slot_for_control_idc, utf8_length, RowKind, INPUT_DEVICE_STICK, INPUT_DEVICE_STICK_AXIS,
    INPUT_DEVICE_STICK_POV,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_NET_R5];

pub const UI_NET_R5: Op = Op { name: "ui_net_r5", extension: "bin", seeds, prepare: no_setup, run };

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
        Some(self.read_i32()? as u32)
    }

    fn read_u64(&mut self) -> Option<u64> {
        let slice = self.data.get(self.pos..self.pos + 8)?;
        self.pos += 8;
        Some(u64::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.read_u32()?))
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
fn push_u64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn push_f32(b: &mut Vec<u8>, v: f32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn push_bytes(b: &mut Vec<u8>, s: &[u8]) {
    push_i32(b, s.len() as i32);
    b.extend_from_slice(s);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 1: HtmlTextWrap (tag 0).
    for &(text, line_width) in &[
        ("яяя яяя".as_bytes(), 3.5_f32),
        (b"hello world foo bar", 6.0_f32),
        (b"superlongword", 3.0_f32),
        (b"", 5.0_f32),
        (b"a\tb\nc", 1.5_f32),
        (b"ab", 0.5_f32),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_f32(&mut b, line_width);
        push_bytes(&mut b, text);
        out.push(b);
    }

    // Seed 2: OptionsScrollList (tag 1).
    for &(idc, kind, disabled, inner, marquee, elapsed, offset, outsz, text) in &[
        (499, 0, false, 6, false, 0_u32, 0_i32, 64_i32, "Полный экран".as_bytes()),
        (500, 4, false, 4, true, 1200_u32, -1_i32, 64_i32, "АБВГДЕ".as_bytes()),
        (549, 2, true, 5, true, 999_u32, 2_i32, 64_i32, "hello world".as_bytes()),
        (589, 5, false, 6, false, 1500_u32, 0_i32, 5_i32, "Полный экран".as_bytes()),
        (590, 6, false, 3, true, u32::MAX, 100_i32, 32_i32, "abcde".as_bytes()),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_i32(&mut b, idc);
        push_i32(&mut b, kind);
        push_u8(&mut b, u8::from(disabled));
        push_i32(&mut b, inner);
        push_u8(&mut b, u8::from(marquee));
        push_u32(&mut b, elapsed);
        push_i32(&mut b, offset);
        push_i32(&mut b, outsz);
        push_bytes(&mut b, text);
        out.push(b);
    }

    // Seed 3: GamepadConfig + AudioConfig (tag 2).
    for &(code, ds, dt, ls, m, e, s) in &[
        (-1, 0.21_f32, 0.10_f32, 1.0_f32, 0, 50, 100),
        (INPUT_DEVICE_STICK, -0.5_f32, f32::INFINITY, 0.0_f32, -10, 50, 150),
        (INPUT_DEVICE_STICK_AXIS | 2, 0.6_f32, -0.1_f32, 9.0_f32, 200, -1, 100),
        (INPUT_DEVICE_STICK_POV | 0x8000, f32::NAN, 0.2_f32, 0.1_f32, 50, 50, 50),
        (0x0001_0001, 0.0_f32, 0.5_f32, 5.0_f32, 100, 0, 101),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_i32(&mut b, code);
        push_f32(&mut b, ds);
        push_f32(&mut b, dt);
        push_f32(&mut b, ls);
        push_i32(&mut b, m);
        push_i32(&mut b, e);
        push_i32(&mut b, s);
        out.push(b);
    }

    // Seed 4: NetTransportMessageAge (tag 3).
    for &(now, last) in &[
        (100_u64, 200_u64),
        (500_u64, 500_u64),
        (200_000_000_u64, 0_u64),
        (200_000_001_u64, 0_u64),
        ((1_u64 << 32) + 42, 0_u64),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        push_u64(&mut b, now);
        push_u64(&mut b, last);
        out.push(b);
    }

    // Seed 5: NetTransportPlayerValidationPolicy (tag 4).
    type ValidationCase = (
        i32,
        i32,
        i32,
        &'static [u8],
        &'static [u8],
        &'static [u8],
        i32,
        i32,
        &'static [u8],
        &'static [u8],
        &'static [u8],
        i32,
    );
    let val_cases: [ValidationCase; 5] = [
        (100, 110, 1, b"ModA", b"V1", b"secret", 100, 110, b"moda", b"v1", b"secret", 32),
        (100, 110, 0, b"", b"v1", b"", 100, 99, b"", b"v1", b"", 32),
        (100, 105, 0, b"", b"v1", b"", 106, 120, b"", b"v1", b"", 32),
        (100, 100, 2, b"ModA", b"v1", b"abcdef", 100, 100, b"ModB", b"v1", b"abcxyz", 3),
        (100, 100, 1, b"ModA", b"v1", b"abcdef", 100, 100, b"ModB", b"v1", b"abcdef", 6),
    ];
    for &(sr, sa, eqm, sm, st, sp, rr, ra, rm, rt, rp, cap) in &val_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 4);
        push_i32(&mut b, sr);
        push_i32(&mut b, sa);
        push_i32(&mut b, eqm);
        push_bytes(&mut b, sm);
        push_bytes(&mut b, st);
        push_bytes(&mut b, sp);
        push_i32(&mut b, rr);
        push_i32(&mut b, ra);
        push_bytes(&mut b, rm);
        push_bytes(&mut b, rt);
        push_bytes(&mut b, rp);
        push_i32(&mut b, cap);
        out.push(b);
    }

    // Seed 6: NetTransportSessionPolicy (tag 5).
    for &(max_players, user_count, init_name, host_name, outsz) in &[
        (0, 100_u32, b"init".as_slice(), b"host".as_slice(), 32_i32),
        (2, 0_u32, b"init".as_slice(), b"".as_slice(), 32_i32),
        (2, 1_u32, b"long_init_name".as_slice(), b"".as_slice(), 8_i32),
        (2, u32::MAX, b"init".as_slice(), b"myhost".as_slice(), 5_i32),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 5);
        push_i32(&mut b, max_players);
        push_u32(&mut b, user_count);
        push_bytes(&mut b, init_name);
        push_bytes(&mut b, host_name);
        push_i32(&mut b, outsz);
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_wrap(&mut cur, out),
        1 => run_scroll(&mut cur, out),
        2 => run_config(&mut cur, out),
        3 => run_msg_age(&mut cur, out),
        4 => run_player_val(&mut cur, out),
        5 => run_session_policy(&mut cur, out),
        _ => {}
    }
}

fn run_wrap(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(line_width), Some(text)) = (cur.read_f32(), cur.read_bytes()) else { return };
    let breaks = compute_wrap_breaks(text, line_width, |ch| {
        if is_wrap_whitespace(ch) {
            0.5_f32
        } else {
            1.0_f32
        }
    });
    out.int("count", breaks.len() as i64);
    for (i, off) in breaks.iter().enumerate() {
        out.int(&format!("b{i}"), *off as i64);
    }
}

fn run_scroll(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(idc),
        Some(kind_i),
        Some(disabled_u),
        Some(inner),
        Some(marquee_u),
        Some(elapsed),
        Some(offset),
        Some(outsz_i),
        Some(text),
    ) = (
        cur.read_i32(),
        cur.read_i32(),
        cur.read_u8(),
        cur.read_i32(),
        cur.read_u8(),
        cur.read_u32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_bytes(),
    )
    else {
        return;
    };
    let disabled = disabled_u != 0;
    let marquee = marquee_u != 0;
    let kind_opt = RowKind::from_i32(kind_i);
    let outsz = outsz_i.clamp(1, 256) as usize;
    let inner = inner.clamp(0, 128);

    out.int("slot", slot_for_control_idc(idc));
    out.int("focus", i64::from(kind_opt.map_or(true, can_row_receive_focus)));
    out.int("adjust", i64::from(kind_opt.is_some_and(|k| can_row_adjust_value(k, disabled))));
    out.int("action", i64::from(kind_opt.is_some_and(|k| can_row_invoke_action(k, disabled))));
    out.int("binding", i64::from(kind_opt.is_some_and(|k| can_row_open_binding(k, disabled))));
    let len = utf8_length(text);
    out.int("utf8_len", len);
    out.int("marquee_off", marquee_offset(elapsed, len, inner));

    let mut buf = vec![0u8; outsz];
    let n1 = format_truncated(text, inner, &mut buf);
    out.text("trunc", &buf[..n1]);
    let n2 = format_marquee(text, offset, inner, &mut buf);
    out.text("marquee", &buf[..n2]);
    let n3 = format_cell(text, inner, marquee, elapsed, &mut buf);
    out.text("cell", &buf[..n3]);
}

fn run_config(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(code),
        Some(mut ds),
        Some(mut dt),
        Some(mut ls),
        Some(mut m),
        Some(mut e),
        Some(mut s),
    ) = (
        cur.read_i32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
    )
    else {
        return;
    };
    out.int("is_gamepad", i64::from(is_gamepad_code(code)));
    let gp_changed = normalize_gamepad_config(&mut ds, &mut dt, &mut ls);
    out.int("gp_changed", i64::from(gp_changed));
    out.floats("gp", &[ds, dt, ls]);

    let au_changed = normalize_audio_volumes(&mut m, &mut e, &mut s);
    out.int("au_changed", i64::from(au_changed));
    out.int("music", m);
    out.int("effects", e);
    out.int("speech", s);
}

fn run_msg_age(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(now), Some(last)) = (cur.read_u64(), cur.read_u64()) else { return };
    let res = compute_net_transport_message_age(now, last);
    out.float("age_sec", res.age_sec);
    out.int("is_negative", i64::from(res.is_negative));
    out.int("is_overflow", i64::from(res.is_overflow));
}

fn run_player_val(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(sr),
        Some(sa),
        Some(eqm),
        Some(sm),
        Some(st),
        Some(sp),
        Some(rr),
        Some(ra),
        Some(rm),
        Some(rt),
        Some(rp),
        Some(cap),
    ) = (
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_i32(),
    )
    else {
        return;
    };
    let cap = cap.clamp(0, 256) as usize;
    let res = evaluate_net_transport_create_player_request(
        sr, sa, eqm, sm, st, sp, rr, ra, rm, rt, rp, cap,
    );
    out.int("result", res);
}

fn run_session_policy(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(max_players), Some(user_count), Some(init_name), Some(host_name), Some(outsz_i)) =
        (cur.read_i32(), cur.read_u32(), cur.read_bytes(), cur.read_bytes(), cur.read_i32())
    else {
        return;
    };
    out.int("full", i64::from(is_net_transport_session_full(max_players, user_count)));
    let outsz = outsz_i.clamp(1, 512) as usize;
    let mut buf = vec![0u8; outsz];
    let n = build_net_transport_session_name_fallback(init_name, host_name, &mut buf);
    out.text("name", &buf[..n]);
}
