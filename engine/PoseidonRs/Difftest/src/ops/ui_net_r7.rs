//! Difftest op for Round 7 UI and world-networking ports:
//! - `MouseConfig` (`engine/Poseidon/UI/Settings/MouseConfig.cpp`)
//! - `GraphicsConfig` (`engine/Poseidon/UI/Settings/GraphicsConfig.cpp`)
//! - `NetTransportClientHandshake` (`engine/Poseidon/Network/NetTransportClientHandshake.cpp`)
//! - `NetTransportEnumRequest` (`engine/Poseidon/Network/NetTransportEnumRequest.cpp`)
//! - `NetTransportEnumResponse` (`engine/Poseidon/Network/NetTransportEnumResponse.cpp`)

use std::fmt::Write as _;
use std::path::Path;

use poseidon_net::world::{
    build_net_transport_enum_port_list, build_net_transport_enum_request,
    build_net_transport_enum_response, compute_net_transport_enum_ping_ms,
    compute_net_transport_handshake_elapsed_seconds, compute_net_transport_handshake_next_retry,
    compute_net_transport_handshake_timeout, is_net_transport_enum_response_size,
    resolve_net_transport_handshake_result, should_continue_net_transport_handshake_wait,
    try_apply_net_transport_ack_player, try_parse_net_transport_enum_response,
    CONNECT_RESULT_ERROR, CONNECT_RESULT_NONE, CONNECT_RESULT_OK, CONNECT_RESULT_PASSWORD,
    MOD_LENGTH, SESSION_PACKET_1, SESSION_PACKET_2, SESSION_PACKET_3, SESSION_PACKET_4,
    SESSION_PACKET_SIZE, VERSION_TAG_LENGTH,
};
use poseidon_ui::{
    apply_graphics_preset_to_tiers, derive_graphics_preset_from_tiers,
    graphics_fps_cap_for_refresh_rate, migrate_graphics_config, migrate_mouse_sensitivity,
    normalize_graphics_config, normalize_mouse_config, pick_graphics_preset_from_ram,
    GraphicsConfigFields, MouseConfigTuning, GRAPHICS_PRESET_CUSTOM, GRAPHICS_PRESET_HIGH,
    GRAPHICS_PRESET_LOW, GRAPHICS_PRESET_MEDIUM, GRAPHICS_PRESET_ULTRA, GRAPHICS_TIER_EXTREME,
    GRAPHICS_TIER_HIGH, GRAPHICS_TIER_LOW, GRAPHICS_TIER_MEDIUM, GRAPHICS_TIER_OFF,
    GRAPHICS_TIER_ULTRA, GRAPHICS_VSYNC_ADAPTIVE, GRAPHICS_VSYNC_OFF, GRAPHICS_VSYNC_ON,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_NET_R7];

pub const UI_NET_R7: Op = Op { name: "ui_net_r7", extension: "bin", seeds, prepare: no_setup, run };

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
fn push_u16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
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

fn hex_string(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        let _ = write!(s, "{byte:02x}");
    }
    s
}

fn f64_hex(v: f64) -> String {
    format!("{:016x}", v.to_bits())
}

fn canon_f32(v: f32) -> f32 {
    if v.is_nan() {
        f32::from_bits(0x7fc0_0000)
    } else {
        v
    }
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed group 0: MouseConfig (MigrateSensitivity + Normalize).
    for &(ls, lbs, nbs, sx, sy, bs, mdpi, rdpi, sm, ae, mcs, ext) in &[
        (
            1.0_f32, 1.5_f32, 1.5_f32, 1.0_f32, 1.0_f32, 1.5_f32, 1600, 1600, 0.0_f32, 1.0_f32,
            1.0_f32, 0_u8,
        ),
        (1.0, 1.5, 0.75, 0.1, 2.5, 0.0, 50, 64000, 1.5, 0.5, 9.0, 0),
        (1.25, 1.5, 0.0, 0.01, 2.5, 5.0, 100, 32000, -0.2, 3.0, 0.05, 1),
        (1.25, 1.5, -2.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1, 0, f32::NAN, 1.5, 4.0, 1),
        (0.75, 2.0, f32::NAN, 0.5, 2.0, 3.0, 800, 1200, 0.95, 2.0, 0.1, 0),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_f32(&mut b, ls);
        push_f32(&mut b, lbs);
        push_f32(&mut b, nbs);
        push_f32(&mut b, sx);
        push_f32(&mut b, sy);
        push_f32(&mut b, bs);
        push_i32(&mut b, mdpi);
        push_i32(&mut b, rdpi);
        push_f32(&mut b, sm);
        push_f32(&mut b, ae);
        push_f32(&mut b, mcs);
        push_u8(&mut b, ext);
        out.push(b);
    }

    // Seed group 1: GraphicsConfig.
    for &(
        refresh_hz,
        ver,
        gamma_mig,
        fps_mig,
        ram_mb,
        preset_apply,
        qp,
        td,
        ol,
        sq,
        pq,
        vsync,
        fps,
        rs,
        msaa,
        bri,
        gam,
    ) in &[
        (
            0,
            0,
            1.0_f32,
            0,
            0,
            GRAPHICS_PRESET_LOW,
            GRAPHICS_PRESET_ULTRA,
            GRAPHICS_TIER_ULTRA,
            GRAPHICS_TIER_ULTRA,
            GRAPHICS_TIER_HIGH,
            GRAPHICS_TIER_HIGH,
            GRAPHICS_VSYNC_ON,
            0,
            1.0_f32,
            0,
            1.6_f32,
            1.2_f32,
        ),
        (
            75,
            0,
            1.0,
            0,
            4095,
            GRAPHICS_PRESET_MEDIUM,
            99,
            GRAPHICS_TIER_OFF,
            GRAPHICS_TIER_EXTREME,
            GRAPHICS_TIER_EXTREME,
            -1,
            42,
            75,
            0.5,
            6,
            5.0,
            f32::NAN,
        ),
        (
            165,
            1,
            1.5,
            0,
            4096,
            GRAPHICS_PRESET_HIGH,
            GRAPHICS_PRESET_CUSTOM,
            GRAPHICS_TIER_EXTREME,
            GRAPHICS_TIER_LOW,
            GRAPHICS_TIER_OFF,
            GRAPHICS_TIER_OFF,
            GRAPHICS_VSYNC_ADAPTIVE,
            0,
            2.0,
            8,
            0.4,
            2.3,
        ),
        (
            360,
            2,
            1.0,
            0,
            8192,
            GRAPHICS_PRESET_ULTRA,
            GRAPHICS_PRESET_LOW,
            GRAPHICS_TIER_MEDIUM,
            GRAPHICS_TIER_MEDIUM,
            GRAPHICS_TIER_LOW,
            GRAPHICS_TIER_LOW,
            GRAPHICS_VSYNC_OFF,
            145,
            2.5,
            3,
            -1.0,
            0.1,
        ),
        (
            -60,
            1,
            1.0,
            60,
            16384,
            GRAPHICS_PRESET_CUSTOM,
            -5,
            GRAPHICS_TIER_HIGH,
            GRAPHICS_TIER_HIGH,
            GRAPHICS_TIER_MEDIUM,
            GRAPHICS_TIER_LOW,
            1,
            -10,
            f32::INFINITY,
            99,
            1.0,
            3.0,
        ),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_i32(&mut b, refresh_hz);
        push_i32(&mut b, ver);
        push_f32(&mut b, gamma_mig);
        push_i32(&mut b, fps_mig);
        push_i32(&mut b, ram_mb);
        push_i32(&mut b, preset_apply);
        push_i32(&mut b, qp);
        push_i32(&mut b, td);
        push_i32(&mut b, ol);
        push_i32(&mut b, sq);
        push_i32(&mut b, pq);
        push_i32(&mut b, vsync);
        push_i32(&mut b, fps);
        push_f32(&mut b, rs);
        push_i32(&mut b, msaa);
        push_f32(&mut b, bri);
        push_f32(&mut b, gam);
        out.push(b);
    }

    // Seed group 2: NetTransportClientHandshake.
    for &(now, wait_now, ack_in, pkt_res, pkt_pno) in &[
        (10_000_000_u64, 11_500_000_u64, CONNECT_RESULT_NONE, CONNECT_RESULT_OK, 7),
        (10_000_000_u64, 18_000_000_u64, CONNECT_RESULT_NONE, CONNECT_RESULT_PASSWORD, 0),
        (u64::MAX - 100, u64::MAX.wrapping_add(400), CONNECT_RESULT_OK, CONNECT_RESULT_ERROR, 99),
        (0_u64, 500_000_u64, CONNECT_RESULT_NONE, CONNECT_RESULT_NONE, 42),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_u64(&mut b, now);
        push_u64(&mut b, wait_now);
        push_i32(&mut b, ack_in);
        push_i32(&mut b, pkt_res);
        push_i32(&mut b, pkt_pno);
        out.push(b);
    }

    // Seed group 3: NetTransportEnumRequest.
    for &(first_port, magic_app) in
        &[(2302_u16, 0x1234_5678_i32), (0_u16, -1_i32), (65530_u16, i32::MIN)]
    {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        push_u16(&mut b, first_port);
        push_i32(&mut b, magic_app);
        out.push(b);
    }

    // Seed group 4: NetTransportEnumResponse.
    let mut pkt_full = vec![0u8; SESSION_PACKET_SIZE];
    pkt_full[328..328 + MOD_LENGTH].fill(b'M');
    pkt_full[408..410].copy_from_slice(&3_i16.to_le_bytes());
    pkt_full[410..410 + VERSION_TAG_LENGTH].fill(b'V');

    let mut pkt_even_eq = pkt_full.clone();
    pkt_even_eq[408..410].copy_from_slice(&2_i16.to_le_bytes());

    for &(magic, req, num_players, check_len, ref raw, recv_t, req_t) in &[
        (
            0xfff1_e8ac_u32,
            77_u32,
            12_i32,
            SESSION_PACKET_1,
            pkt_full[..SESSION_PACKET_2].to_vec(),
            50_500_u64,
            10_000_u64,
        ),
        (0xfff1_e8ac, 123, 0, SESSION_PACKET_2, pkt_full[..SESSION_PACKET_3].to_vec(), 50_000, 0),
        (0xfff4_fe12, u32::MAX, -1, SESSION_PACKET_3, pkt_full.clone(), 10_999, 10_000),
        (0x0102_0304, 0, 64, SESSION_PACKET_4, pkt_even_eq, 0, 1_000),
        (0, 0, 0, SESSION_PACKET_4 + 1, pkt_full[..100].to_vec(), 1_000_000, 1_000),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 4);
        push_u32(&mut b, magic);
        push_u32(&mut b, req);
        push_i32(&mut b, num_players);
        push_i32(&mut b, check_len as i32);
        push_bytes(&mut b, raw);
        push_u64(&mut b, recv_t);
        push_u64(&mut b, req_t);
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_mouse_config(&mut cur, out),
        1 => run_graphics_config(&mut cur, out),
        2 => run_handshake(&mut cur, out),
        3 => run_enum_request(&mut cur, out),
        4 => run_enum_response(&mut cur, out),
        _ => {}
    }
}

fn run_mouse_config(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(ls),
        Some(lbs),
        Some(nbs),
        Some(sx),
        Some(sy),
        Some(bs),
        Some(mdpi),
        Some(rdpi),
        Some(sm),
        Some(ae),
        Some(mcs),
        Some(ext),
    ) = (
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_u8(),
    )
    else {
        return;
    };

    out.float("mig", canon_f32(migrate_mouse_sensitivity(ls, lbs, nbs)));
    let mut cfg = MouseConfigTuning {
        sensitivity_x: sx,
        sensitivity_y: sy,
        base_scale: bs,
        mouse_dpi: mdpi,
        reference_dpi: rdpi,
        smoothing: sm,
        accel_exponent: ae,
        menu_cursor_scale: mcs,
        extended_range: ext != 0,
    };
    let changed = normalize_mouse_config(&mut cfg);
    out.int("changed", i64::from(changed));
    out.floats(
        "floats",
        &[
            cfg.sensitivity_x,
            cfg.sensitivity_y,
            cfg.base_scale,
            cfg.smoothing,
            cfg.accel_exponent,
            cfg.menu_cursor_scale,
        ],
    );
    out.int("mdpi", cfg.mouse_dpi);
    out.int("rdpi", cfg.reference_dpi);
}

fn run_graphics_config(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(refresh_hz),
        Some(ver),
        Some(gamma_mig),
        Some(fps_mig),
        Some(ram_mb),
        Some(preset_apply),
        Some(qp),
        Some(td),
        Some(ol),
        Some(sq),
        Some(pq),
        Some(vsync),
        Some(fps),
        Some(rs),
        Some(msaa),
        Some(bri),
        Some(gam),
    ) = (
        cur.read_i32(),
        cur.read_i32(),
        cur.read_f32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_f32(),
        cur.read_i32(),
        cur.read_f32(),
        cur.read_f32(),
    )
    else {
        return;
    };

    out.int("cap_for_hz", graphics_fps_cap_for_refresh_rate(refresh_hz));

    let (mut mv, mut mg, mut mf) = (ver, gamma_mig, fps_mig);
    out.int("mig_ret", i64::from(migrate_graphics_config(&mut mv, &mut mg, &mut mf, refresh_hz)));
    out.int("mig_ver", mv);
    out.float("mig_gamma", mg);
    out.int("mig_fps", mf);

    out.int("ram_preset", pick_graphics_preset_from_ram(ram_mb));

    let (mut at, mut ao, mut as_, mut ap) = (td, ol, sq, pq);
    apply_graphics_preset_to_tiers(preset_apply, &mut at, &mut ao, &mut as_, &mut ap);
    out.int("app_t", at);
    out.int("app_o", ao);
    out.int("app_s", as_);
    out.int("app_p", ap);
    out.int("derived_app", derive_graphics_preset_from_tiers(at, ao, as_, ap));

    let mut cfg = GraphicsConfigFields {
        quality_preset: qp,
        terrain_detail: td,
        object_lod: ol,
        shadow_quality: sq,
        particles_quality: pq,
        vsync,
        fps_cap: fps,
        render_scale: rs,
        msaa_samples: msaa,
        brightness: bri,
        gamma: gam,
    };
    out.int("norm_ret", i64::from(normalize_graphics_config(&mut cfg)));
    out.int("n_qp", cfg.quality_preset);
    out.int("n_td", cfg.terrain_detail);
    out.int("n_ol", cfg.object_lod);
    out.int("n_sq", cfg.shadow_quality);
    out.int("n_pq", cfg.particles_quality);
    out.int("n_vsync", cfg.vsync);
    out.int("n_fps", cfg.fps_cap);
    out.int("n_msaa", cfg.msaa_samples);
    out.floats("n_floats", &[cfg.render_scale, cfg.brightness, cfg.gamma]);
}

fn run_handshake(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(now), Some(wait_now), Some(ack_in), Some(pkt_res), Some(pkt_pno)) =
        (cur.read_u64(), cur.read_u64(), cur.read_i32(), cur.read_i32(), cur.read_i32())
    else {
        return;
    };

    let timeout = compute_net_transport_handshake_timeout(now);
    out.text("timeout_hex", format!("{timeout:016x}").as_bytes());
    let retry = compute_net_transport_handshake_next_retry(now);
    out.text("retry_hex", format!("{retry:016x}").as_bytes());
    out.text(
        "elapsed_hex",
        f64_hex(compute_net_transport_handshake_elapsed_seconds(wait_now, timeout)).as_bytes(),
    );
    out.int(
        "cont_wait",
        i64::from(should_continue_net_transport_handshake_wait(ack_in, wait_now, timeout)),
    );

    let mut ack = ack_in;
    let mut pno = -999;
    let applied = try_apply_net_transport_ack_player(pkt_res, pkt_pno, &mut ack, &mut pno);
    out.int("applied", i64::from(applied));
    out.int("ack_after", ack);
    out.int("pno_after", pno);
    out.int("resolved", resolve_net_transport_handshake_result(ack));
}

fn run_enum_request(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(first_port), Some(magic_app)) = (cur.read_u16(), cur.read_i32()) else { return };
    let ports = build_net_transport_enum_port_list(first_port);
    let mut bytes = Vec::with_capacity(ports.len() * 2);
    for p in ports {
        bytes.extend_from_slice(&p.to_le_bytes());
    }
    out.text("ports_hex", hex_string(&bytes).as_bytes());
    let req = build_net_transport_enum_request(magic_app);
    out.text("req_hex", hex_string(&req).as_bytes());
}

fn run_enum_response(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(magic),
        Some(req),
        Some(num_players),
        Some(check_len),
        Some(raw),
        Some(recv_t),
        Some(req_t),
    ) = (
        cur.read_u32(),
        cur.read_u32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_bytes(),
        cur.read_u64(),
        cur.read_u64(),
    )
    else {
        return;
    };

    out.int("size_ok", i64::from(is_net_transport_enum_response_size(check_len.max(0) as usize)));

    let mut base = [0u8; SESSION_PACKET_SIZE];
    let n = raw.len().min(SESSION_PACKET_SIZE);
    base[..n].copy_from_slice(&raw[..n]);
    let built = build_net_transport_enum_response(&base, magic, req, num_players);
    out.text("built_hex", hex_string(&built).as_bytes());

    let mut out_pkt = [0xAA_u8; SESSION_PACKET_SIZE];
    let mut out_mod = [0xBB_u8; MOD_LENGTH];
    let mut out_vtag = [0xCC_u8; VERSION_TAG_LENGTH];
    let mut eq = true;
    let parsed = try_parse_net_transport_enum_response(
        raw,
        &mut out_pkt,
        &mut out_mod,
        &mut out_vtag,
        &mut eq,
    );
    out.int("parsed", i64::from(parsed));
    if parsed {
        out.text("pkt_hex", hex_string(&out_pkt).as_bytes());
        out.text("mod_hex", hex_string(&out_mod).as_bytes());
        out.text("vtag_hex", hex_string(&out_vtag).as_bytes());
        out.int("eq_mod", i64::from(eq));
    }

    out.int("ping_ms", compute_net_transport_enum_ping_ms(recv_t, req_t));
}
