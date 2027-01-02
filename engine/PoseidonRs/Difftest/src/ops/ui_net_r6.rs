//! Difftest op for Round 6 UI and world-networking ports:
//! - `AspectRatio` (`engine/Poseidon/UI/Settings/AspectRatio.cpp`)
//! - `ViewDistanceResolver` (`engine/Poseidon/UI/Settings/ViewDistance.hpp`)
//! - `NetTransportSessionPacketState` (`engine/Poseidon/Network/NetTransportSessionPacketState.cpp`)
//! - `NetTransportTermination` (`engine/Poseidon/Network/NetTransportTermination.cpp`)

use std::fmt::Write as _;
use std::path::Path;

use poseidon_net::world::{
    apply_session_player_delta, build_terminate_session_packet, init_session_packet,
    parse_terminate_reason, reset_session_packet, update_session_packet_description,
    LEN_MISSION_NAME, LEN_SESSION_NAME, MOD_LENGTH, NTR_BANNED, NTR_DISCONNECTED, NTR_KICKED,
    NTR_MISSING_ADDON, NTR_OTHER, NTR_TIMEOUT, NTR_VERSION, VERSION_TAG_LENGTH,
};
use poseidon_ui::{
    apply_centered_ui_band, build_settings_for_ratio, derive_view_distances, effective_view,
    infer_preset_from_settings, lateral_pillarbox_width, matches_preset, ratio_for_clamp,
    ratio_from_dimensions, resolve_live, resolve_policy, resolve_settings, resolve_view_distances,
    sanitize_ratio, suggest_dimensions, AspectSettings, DisplayStyle, LiveControls, PolicyInput,
    Preset, UltrawideClamp, ViewDistanceLimits,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_NET_R6];

pub const UI_NET_R6: Op = Op { name: "ui_net_r6", extension: "bin", seeds, prepare: no_setup, run };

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
fn push_f32(b: &mut Vec<u8>, v: f32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn push_bytes(b: &mut Vec<u8>, s: &[u8]) {
    push_i32(b, s.len() as i32);
    b.extend_from_slice(s);
}

fn settings_to_array(s: &AspectSettings) -> [f32; 10] {
    [
        s.left_fov,
        s.top_fov,
        s.ui_top_left_x,
        s.ui_top_left_y,
        s.ui_bottom_right_x,
        s.ui_bottom_right_y,
        s.world_left,
        s.world_top,
        s.world_right,
        s.world_bottom,
    ]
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

    // Seed group 0: AspectRatio basics, SuggestDimensions, BuildSettings, ApplyCenteredUiBand, MatchesPreset, LateralPillarboxWidth.
    for &(ratio, w, h, clamp_i, target_ratio, preset_i, tol) in &[
        (0.0_f32, 1920, 1080, 1, 4.0 / 3.0, 5, 0.01_f32),
        (-2.5_f32, 0, 1080, 0, 21.0 / 9.0, 0, 0.01_f32),
        (f32::NAN, 3440, 1440, 2, 16.0 / 9.0, 6, 0.02_f32),
        (16.0 / 9.0, 1024, 768, 1, 0.0, 8, 0.001_f32),
        (1.0_f32, 1280, 1024, 2, 4.0 / 3.0, 2, 0.01_f32),
        (5.0 / 4.0, 2560, 1080, 1, 21.0 / 9.0, 1, 0.01_f32),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_f32(&mut b, ratio);
        push_i32(&mut b, w);
        push_i32(&mut b, h);
        push_i32(&mut b, clamp_i);
        push_f32(&mut b, target_ratio);
        push_i32(&mut b, preset_i);
        push_f32(&mut b, tol);
        out.push(b);
    }

    // Seed group 1: ResolvePolicy, ResolveSettings, InferPresetFromSettings.
    for &(w, h, style_i, clamp_i, preset_i, custom_ratio) in &[
        (1921, 1080, 0, 1, 0, 0.0_f32),
        (3440, 1440, 0, 2, 5, 0.0_f32),
        (3440, 1440, 0, 0, 6, 0.0_f32),
        (3440, 1440, 1, 2, 7, 0.0_f32),
        (800, 600, 0, 1, 8, 2.5_f32),
        (1024, 768, 1, 0, 1, 0.0_f32),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_i32(&mut b, w);
        push_i32(&mut b, h);
        push_i32(&mut b, style_i);
        push_i32(&mut b, clamp_i);
        push_i32(&mut b, preset_i);
        push_f32(&mut b, custom_ratio);
        out.push(b);
    }

    // Seed group 2: ResolveLive.
    for &(w, h, ov, style_i, clamp_i, pillar, hud, manual, rl, rt, rr, rb) in &[
        (1920, 1080, 1, 0, 1, 0, 1, 1, 0.2_f32, 0.1_f32, 0.2_f32, 0.1_f32),
        (3440, 1440, 1, 0, 2, 1, 1, 0, 0.0_f32, 0.0_f32, 1.0_f32, 1.0_f32),
        (3440, 1440, 1, 0, 1, 0, 0, 0, 0.0_f32, 0.0_f32, 1.0_f32, 1.0_f32),
        (3440, 1440, 1, 1, 2, 0, 0, 0, 0.0_f32, 0.0_f32, 1.0_f32, 1.0_f32),
        (1920, 1080, 0, 0, 1, 0, 1, 0, -0.5_f32, -0.5_f32, 1.5_f32, 1.5_f32),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_i32(&mut b, w);
        push_i32(&mut b, h);
        push_u8(&mut b, ov);
        push_i32(&mut b, style_i);
        push_i32(&mut b, clamp_i);
        push_u8(&mut b, pillar);
        push_u8(&mut b, hud);
        push_u8(&mut b, manual);
        push_f32(&mut b, rl);
        push_f32(&mut b, rt);
        push_f32(&mut b, rr);
        push_f32(&mut b, rb);
        out.push(b);
    }

    // Seed group 3: ViewDistanceResolver.
    let d = ViewDistanceLimits::default();
    for &(pref, respect, has_m, m_view, min_s, obj_cap, derive_in) in &[
        (900.0_f32, 0, 1, 2000.0_f32, d.min_shadow, d.object_cap, 900.0_f32),
        (900.0_f32, 1, 1, 2000.0_f32, d.min_shadow, d.object_cap, 10.0_f32),
        (900.0_f32, 1, 0, 2000.0_f32, d.min_shadow, d.object_cap, 99999.0_f32),
        (f32::NAN, 0, 0, 0.0_f32, 200.0_f32, 150.0_f32, 1000.0_f32),
        (500.0_f32, 1, 1, f32::NAN, d.min_shadow, d.object_cap, f32::NAN),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        push_f32(&mut b, pref);
        push_u8(&mut b, respect);
        push_u8(&mut b, has_m);
        push_f32(&mut b, m_view);
        push_f32(&mut b, d.min_view);
        push_f32(&mut b, d.max_view);
        push_f32(&mut b, d.min_object);
        push_f32(&mut b, obj_cap);
        push_f32(&mut b, min_s);
        push_f32(&mut b, d.shadow_cap);
        push_f32(&mut b, d.object_ratio);
        push_f32(&mut b, d.shadow_ratio);
        push_f32(&mut b, derive_in);
        out.push(b);
    }

    // Seed group 4: NetTransportSessionPacketState.
    let long_name = vec![b'N'; LEN_SESSION_NAME + 12];
    let long_mission = vec![b'M'; LEN_MISSION_NAME + 8];
    let long_mod = vec![b'D'; MOD_LENGTH + 6];
    let long_tag = vec![b'V'; VERSION_TAG_LENGTH + 4];
    for &(va, vr, eq, maxp, pw, port, name, mod_s, tag_s, state, mission, d1, d2) in &[
        (
            199,
            196,
            1,
            32,
            1,
            2305_u16,
            b"TestServer".as_slice(),
            b"@mod1;@mod2".as_slice(),
            b"1.99".as_slice(),
            7,
            b"co10_test".as_slice(),
            3,
            -10,
        ),
        (
            200,
            198,
            0,
            64,
            0,
            2302_u16,
            long_name.as_slice(),
            long_mod.as_slice(),
            long_tag.as_slice(),
            12,
            long_mission.as_slice(),
            5,
            -2,
        ),
        (
            100,
            100,
            1,
            0,
            0,
            0_u16,
            b"".as_slice(),
            b"a\0hidden".as_slice(),
            b"v\0hidden".as_slice(),
            0,
            b"m\0hidden".as_slice(),
            -1,
            4,
        ),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 4);
        push_i32(&mut b, va);
        push_i32(&mut b, vr);
        push_u8(&mut b, eq);
        push_i32(&mut b, maxp);
        push_u8(&mut b, pw);
        push_u16(&mut b, port);
        push_bytes(&mut b, name);
        push_bytes(&mut b, mod_s);
        push_bytes(&mut b, tag_s);
        push_i32(&mut b, state);
        push_bytes(&mut b, mission);
        push_i32(&mut b, d1);
        push_i32(&mut b, d2);
        out.push(b);
    }

    // Seed group 5: NetTransportTermination.
    for &(reason, raw) in &[
        (NTR_TIMEOUT, b"".as_slice()),
        (NTR_DISCONNECTED, b"\x01\x02\x03\x04\x05\x06\x07".as_slice()),
        (NTR_KICKED, b"\x00\x00\x00\x00\x02\x00\x00\x00\xff".as_slice()),
        (NTR_BANNED, b"\xa1\x14\x78\x77\x03\x00\x00\x00".as_slice()),
        (NTR_MISSING_ADDON, b"\xde\xad\xbe\xef\x04\x00\x00\x00".as_slice()),
        (NTR_VERSION, b"\x00\x00\x00\x00\x05\x00\x00\x00".as_slice()),
        (NTR_OTHER, b"\x00\x00\x00\x00\x06\x00\x00\x00".as_slice()),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 5);
        push_u32(&mut b, reason);
        push_bytes(&mut b, raw);
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_aspect_basic(&mut cur, out),
        1 => run_aspect_policy(&mut cur, out),
        2 => run_aspect_live(&mut cur, out),
        3 => run_view_distance(&mut cur, out),
        4 => run_session_packet_state(&mut cur, out),
        5 => run_termination(&mut cur, out),
        _ => {}
    }
}

fn run_aspect_basic(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(ratio),
        Some(w),
        Some(h),
        Some(clamp_i),
        Some(target_ratio),
        Some(preset_i),
        Some(tol),
    ) = (
        cur.read_f32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_f32(),
        cur.read_i32(),
        cur.read_f32(),
    )
    else {
        return;
    };
    let clamp = UltrawideClamp::from_i32(clamp_i).unwrap_or(UltrawideClamp::ClampOff);
    let preset = Preset::from_i32(preset_i).unwrap_or(Preset::Auto);

    out.float("sanitized", sanitize_ratio(ratio));
    out.float("dim_ratio", ratio_from_dimensions(w, h));
    out.float("clamp_ratio", ratio_for_clamp(clamp));
    let (sw, sh) = suggest_dimensions(ratio);
    out.int("sug_w", sw);
    out.int("sug_h", sh);
    let mut built = build_settings_for_ratio(ratio);
    out.floats("built", &settings_to_array(&built));
    apply_centered_ui_band(&mut built, target_ratio, w, h);
    out.floats("band", &settings_to_array(&built));
    out.int("matches", i64::from(matches_preset(ratio, preset, tol)));
    out.float("pillar_w", lateral_pillarbox_width(w, h));
}

fn run_aspect_policy(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(w), Some(h), Some(style_i), Some(clamp_i), Some(preset_i), Some(custom_ratio)) = (
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_f32(),
    ) else {
        return;
    };
    let style = DisplayStyle::from_i32(style_i).unwrap_or(DisplayStyle::Modern);
    let clamp = UltrawideClamp::from_i32(clamp_i).unwrap_or(UltrawideClamp::ClampOff);
    let preset = Preset::from_i32(preset_i).unwrap_or(Preset::Auto);

    let p = resolve_policy(&PolicyInput {
        viewport_width: w,
        viewport_height: h,
        style,
        ultrawide_clamp: clamp,
    });
    out.float("vp_ratio", p.viewport_ratio);
    out.float("eff_ratio", p.effective_ratio);
    out.floats("policy", &settings_to_array(&p.settings));

    let rs = resolve_settings(preset, w, h, custom_ratio);
    out.floats("resolved", &settings_to_array(&rs));
    out.int("inferred", infer_preset_from_settings(&rs) as i64);
}

fn run_aspect_live(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(w),
        Some(h),
        Some(ov),
        Some(style_i),
        Some(clamp_i),
        Some(pillar),
        Some(hud),
        Some(manual),
        Some(rl),
        Some(rt),
        Some(rr),
        Some(rb),
    ) = (
        cur.read_i32(),
        cur.read_i32(),
        cur.read_u8(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_u8(),
        cur.read_u8(),
        cur.read_u8(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
    )
    else {
        return;
    };
    let c = LiveControls {
        override_enabled: ov != 0,
        style: DisplayStyle::from_i32(style_i).unwrap_or(DisplayStyle::Modern),
        clamp: UltrawideClamp::from_i32(clamp_i).unwrap_or(UltrawideClamp::ClampOff),
        pillarbox: pillar != 0,
        hud_clamp: hud != 0,
        manual_rect: manual != 0,
        rect_l: rl,
        rect_t: rt,
        rect_r: rr,
        rect_b: rb,
    };
    let s = resolve_live(&c, w, h);
    out.floats("live", &settings_to_array(&s));
}

fn run_view_distance(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(pref),
        Some(respect_u),
        Some(has_m_u),
        Some(m_view),
        Some(min_view),
        Some(max_view),
        Some(min_object),
        Some(object_cap),
        Some(min_shadow),
        Some(shadow_cap),
        Some(object_ratio),
        Some(shadow_ratio),
        Some(derive_in),
    ) = (
        cur.read_f32(),
        cur.read_u8(),
        cur.read_u8(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
    )
    else {
        return;
    };
    let limits = ViewDistanceLimits {
        min_view,
        max_view,
        min_object,
        object_cap,
        min_shadow,
        shadow_cap,
        object_ratio,
        shadow_ratio,
    };
    let respect = respect_u != 0;
    let mission = (has_m_u != 0).then_some(m_view);

    out.float("eff", effective_view(pref, respect, mission, &limits));
    let der = derive_view_distances(derive_in, &limits);
    out.floats("derived", &[der.view, der.objects, der.shadows]);
    let res = resolve_view_distances(pref, respect, mission, &limits);
    out.floats("resolved", &[res.view, res.objects, res.shadows]);
}

fn run_session_packet_state(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(va),
        Some(vr),
        Some(eq_u),
        Some(maxp),
        Some(pw_u),
        Some(port),
        Some(session_name),
        Some(mod_str),
        Some(ver_tag),
        Some(state),
        Some(mission_str),
        Some(d1),
        Some(d2),
    ) = (
        cur.read_i32(),
        cur.read_i32(),
        cur.read_u8(),
        cur.read_i32(),
        cur.read_u8(),
        cur.read_u16(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_bytes(),
        cur.read_i32(),
        cur.read_bytes(),
        cur.read_i32(),
        cur.read_i32(),
    )
    else {
        return;
    };

    let mut actual_version = 10;
    let mut required_version = 9;
    let mut game_state = 3;
    let mut max_players = 16;
    let mut num_players = 5;
    let mut password = 1_i16;
    let mut port_field = 2302_i16;
    let mut equal_mod_required = 1_i16;
    let mut name = [0xAA_u8; LEN_SESSION_NAME];
    let mut mission = [0xBB_u8; LEN_MISSION_NAME];
    let mut mod_buf = [0xCC_u8; MOD_LENGTH];
    let mut version_tag = [0xDD_u8; VERSION_TAG_LENGTH];

    reset_session_packet(
        &mut actual_version,
        &mut required_version,
        &mut game_state,
        &mut max_players,
        &mut num_players,
        &mut password,
        &mut port_field,
        &mut equal_mod_required,
        &mut name,
        &mut mission,
        &mut mod_buf,
        &mut version_tag,
    );
    out.int("rst_av", actual_version);
    out.int("rst_rv", required_version);
    out.int("rst_gs", game_state);
    out.int("rst_mp", max_players);
    out.int("rst_np", num_players);
    out.int("rst_pw", password);
    out.int("rst_port", port_field);
    out.int("rst_eq", equal_mod_required);
    out.int("rst_b0", name[0]);
    out.int("rst_m0", mission[0]);
    out.int("rst_d0", mod_buf[0]);
    out.int("rst_v0", version_tag[0]);

    name.fill(0x11);
    mission.fill(0x22);
    mod_buf.fill(0x33);
    version_tag.fill(0x44);
    init_session_packet(
        &mut actual_version,
        &mut required_version,
        &mut game_state,
        &mut max_players,
        &mut num_players,
        &mut password,
        &mut port_field,
        &mut equal_mod_required,
        &mut name,
        &mut mission,
        &mut mod_buf,
        &mut version_tag,
        va,
        vr,
        eq_u != 0,
        maxp,
        pw_u != 0,
        port,
        session_name,
        mod_str,
        ver_tag,
    );
    out.int("ini_av", actual_version);
    out.int("ini_rv", required_version);
    out.int("ini_gs", game_state);
    out.int("ini_mp", max_players);
    out.int("ini_np", num_players);
    out.int("ini_pw", password);
    out.int("ini_port", port_field);
    out.int("ini_eq", equal_mod_required);
    out.text("ini_name_hex", hex_string(&name).as_bytes());
    out.int("ini_mission0", mission[0]);
    out.text("ini_mod_hex", hex_string(&mod_buf).as_bytes());
    out.text("ini_vtag_hex", hex_string(&version_tag).as_bytes());

    mission.fill(0x55);
    update_session_packet_description(&mut game_state, &mut mission, state, mission_str);
    out.int("upd_gs", game_state);
    out.text("upd_mission_hex", hex_string(&mission).as_bytes());

    apply_session_player_delta(&mut num_players, d1);
    out.int("d1_np", num_players);
    apply_session_player_delta(&mut num_players, d2);
    out.int("d2_np", num_players);
}

fn run_termination(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(reason), Some(raw)) = (cur.read_u32(), cur.read_bytes()) else { return };
    let pkt = build_terminate_session_packet(reason);
    out.text("pkt_hex", hex_string(&pkt).as_bytes());
    out.int("parsed_built", parse_terminate_reason(&pkt));
    out.int("parsed_raw", parse_terminate_reason(raw));
}
