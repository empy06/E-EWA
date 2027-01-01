//! Differential comparison op `rules` for `poseidon_net::rules`.
//! The C++ side is in `oracle/ops/rules.cpp`.

use std::path::Path;

use poseidon_core::text::until_nul;
use poseidon_net::rules::auth::{self, MissionStates, RemoteExecPolicy};
use poseidon_net::rules::bandwidth::{
    estimate_client_bandwidth, estimate_server_bandwidth, ClientBandwidthInput,
    ServerBandwidthInput,
};
use poseidon_net::rules::dispatch::{classify_auth, ServerOriginTypes};
use poseidon_net::rules::mission::{self, MissionPlayer, RemoteExecTarget};
use poseidon_net::rules::paths;
use poseidon_net::rules::segments::{self, BulkTimes, Piece, Received, Receiver};
use poseidon_net::rules::votes::{AppliedVote, Votings};

use crate::dump::Dump;

use super::{no_setup, Op};

pub const RULES: Op = Op { name: "rules", extension: "bin", seeds, prepare: no_setup, run };

pub const OPS: &[Op] = &[RULES];

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn u8(&mut self) -> Option<u8> {
        let &b = self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn bool(&mut self) -> Option<bool> {
        Some(self.u8()? & 1 != 0)
    }

    fn i32(&mut self) -> Option<i32> {
        let end = self.pos.checked_add(4)?;
        let s = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(i32::from_le_bytes(s.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(self.i32()? as u32)
    }

    fn i64(&mut self) -> Option<i64> {
        let end = self.pos.checked_add(8)?;
        let s = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(i64::from_le_bytes(s.try_into().ok()?))
    }

    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.u32()?))
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.u8()? as usize;
        let end = self.pos.checked_add(len)?;
        let s = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }
}

const STATES: MissionStates =
    MissionStates { prepare_ok: 1, transfer_mission: 2, load_island: 3, briefing: 4, play: 5 };

const AI_PLAYER: i32 = 1;
const NO_PLAYER: i32 = 0;

fn b(out: &mut Dump, key: &str, value: bool) {
    out.int(key, i64::from(value));
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut c = Cursor::new(data);
    let mut receiver = Receiver::new();
    let mut votings = Votings::new();
    let mut seen: Vec<bool> = Vec::new();
    let mut requested: Vec<bool> = Vec::new();

    for _ in 0..256 {
        let Some(tag) = c.u8() else { break };
        match tag % 10 {
            // 0: auth predicates
            0 => {
                let (Some(dedicated), Some(voted), Some(from), Some(gm), Some(bot), Some(policy_n)) =
                    (c.bool(), c.bool(), c.i32(), c.i32(), c.i32(), c.i32())
                else {
                    break;
                };
                let (Some(sum), Some(n), Some(thr), Some(first), Some(second), Some(rest)) =
                    (c.i32(), c.i32(), c.f32(), c.i32(), c.i32(), c.i32())
                else {
                    break;
                };
                let (Some(cur), Some(new_p), Some(state), Some(req_state), Some(has_role)) =
                    (c.i32(), c.i32(), c.i32(), c.i32(), c.bool())
                else {
                    break;
                };
                let (Some(name), Some(a0), Some(a1)) = (c.bytes(), c.bytes(), c.bytes()) else {
                    break;
                };
                let name = until_nul(name);
                let allowed = [until_nul(a0), until_nul(a1)];
                b(out, "auth_login", auth::admin_login_allowed(dedicated, gm, voted, AI_PLAYER));
                b(out, "auth_gm", auth::command_from_game_master(dedicated, from, gm));
                b(out, "auth_pw", auth::command_from_password_admin(dedicated, from, gm, voted));
                b(out, "auth_re_srv", auth::remote_exec_server_authorized(from, gm, AI_PLAYER));
                b(
                    out,
                    "auth_re_cli",
                    auth::remote_exec_client_authorized(
                        from,
                        gm,
                        bot,
                        AI_PLAYER,
                        RemoteExecPolicy::from_number(policy_n),
                        allowed.iter().copied(),
                        name,
                    ),
                );
                out.int("auth_rights", auth::admin_rights(0x0f, from == gm, voted, 1, 2) as i64);
                b(out, "auth_adm_bot", auth::command_from_admin_or_bot(from, gm, bot));
                b(out, "auth_sel", auth::select_player_authorized(from, new_p, gm, bot));
                b(out, "auth_vote_open", auth::voting_open(dedicated, gm, AI_PLAYER));
                b(out, "auth_vote_thr", auth::vote_threshold_met(sum, n, thr));
                b(out, "auth_vote_sel", auth::vote_selection_complete(first, second, rest));
                b(
                    out,
                    "auth_swap",
                    auth::role_swap_allowed(cur, new_p, from, AI_PLAYER, NO_PLAYER),
                );
                b(out, "auth_self", auth::role_self_refresh_allowed(cur, new_p, from));
                b(out, "auth_dup", auth::role_duplicate_clear_required(cur, new_p));
                b(out, "auth_lock", auth::should_lock_role(new_p, from, AI_PLAYER, NO_PLAYER));
                b(
                    out,
                    "auth_catchup",
                    auth::delayed_role_should_start_mission_catch_up(
                        voted, state, req_state, has_role, &STATES,
                    ),
                );
                b(
                    out,
                    "auth_stale",
                    auth::should_ignore_stale_mission_ready_state(req_state, cur, state, &STATES),
                );
                b(
                    out,
                    "auth_bcast",
                    auth::should_broadcast_mission_state(
                        state, voted, req_state, has_role, &STATES,
                    ),
                );
                b(out, "auth_accept", auth::client_before_load_island(state, STATES.load_island));
                b(
                    out,
                    "auth_relay",
                    auth::relay_eligible(new_p, state, from, STATES.transfer_mission),
                );
            }
            // 1: path builders & validators
            1 => {
                let (
                    Some(nick),
                    Some(pic),
                    Some(url),
                    Some(tmp),
                    Some(pid),
                    Some(asset),
                    Some(cache),
                ) = (c.bytes(), c.bytes(), c.bytes(), c.bytes(), c.i32(), c.bytes(), c.bytes())
                else {
                    break;
                };
                let (nick, pic, url, tmp, asset, cache) = (
                    until_nul(nick),
                    until_nul(pic),
                    until_nul(url),
                    until_nul(tmp),
                    until_nul(asset),
                    until_nul(cache),
                );
                b(out, "p_comp", paths::is_safe_component(asset));
                b(out, "p_http", paths::is_http_url(pic));
                out.text("p_sq_rel", &paths::squad_picture_relative_path(nick, pic));
                out.text("p_sq_tmp", &paths::squad_picture_tmp_path(nick, pic));
                out.text("p_sq_url", &paths::squad_picture_download_url(url, pic));
                b(out, "p_face", paths::is_face_asset_name(asset));
                let key = paths::storage_key(pid);
                out.text("p_key", &key);
                out.text("p_pa_tmp", &paths::player_asset_tmp_path(&key, asset));
                out.text("p_ps_tmp", &paths::player_sound_tmp_path(&key, asset));
                out.text("p_srv_dir", &paths::server_player_upload_dir(tmp, pid));
                out.text("p_srv_asset", &paths::server_player_asset_upload_path(tmp, pid, asset));
                out.text("p_srv_sound", &paths::server_player_sound_upload_path(tmp, pid, asset));
                b(out, "p_safe_xfer", paths::is_safe_transferred_asset_path(asset));
                b(out, "p_safe_srv", paths::is_safe_server_player_upload_path(asset, tmp, pid));
                out.text(
                    "p_norm_srv",
                    &paths::normalize_server_player_upload_path(asset, tmp, pid),
                );
                out.text("p_rel_up", paths::relative_upload_path(asset, tmp, pid));
                b(out, "p_safe_mis", paths::is_safe_mission_file_name(asset));
                out.text("p_m_base", &paths::mission_cache_base_path(cache, asset));
                out.text("p_m_pbo", &paths::mission_cache_pbo_path(cache, asset));
                out.text("p_m_xfer", &paths::mission_cache_pbo_path_from_transfer(cache, asset));
                out.text("p_m_bank", &mission::mission_bank_path(asset));
            }
            // 2: receiver segment step
            2 => {
                let (
                    Some(path),
                    Some(tot_size),
                    Some(tot_seg),
                    Some(seg),
                    Some(off),
                    Some(payload),
                    Some(user_dir),
                ) = (c.bytes(), c.i32(), c.i32(), c.i32(), c.i32(), c.bytes(), c.bytes())
                else {
                    break;
                };
                let (path, user_dir) = (until_nul(path), until_nul(user_dir));
                let full_path = if paths::is_safe_transferred_asset_path(path) {
                    let mut p = user_dir.to_vec();
                    p.extend_from_slice(path);
                    p
                } else {
                    path.to_vec()
                };
                let piece = Piece {
                    total_size: tot_size,
                    total_segments: tot_seg,
                    segment: seg,
                    offset: off,
                    data: payload,
                };
                let res = match receiver.receive(&full_path, &piece) {
                    Received::Refused => -1,
                    Received::Partial => 0,
                    Received::Complete(buf) => {
                        out.int("rcv_len", buf.len() as i64);
                        out.text("rcv_bytes", &buf);
                        1
                    }
                };
                out.int("rcv_res", res);
                b(out, "rcv_has", receiver.has_segment(&full_path, seg));
                b(out, "rcv_is", receiver.is_receiving(&full_path));
                out.int("rcv_unfin", receiver.unfinished_bytes(b"", user_dir));
                let (pr, pt) = receiver.progress().unwrap_or((0, 0));
                out.int("rcv_prog_r", pr as i64);
                out.int("rcv_prog_t", pt as i64);
            }
            // 3: receiver drop unfinished & server upload limit check
            3 => {
                let (Some(prefix), Some(user_dir), Some(tot_size), Some(max_custom), Some(has_dir)) =
                    (c.bytes(), c.bytes(), c.i32(), c.i64(), c.bool())
                else {
                    break;
                };
                let (prefix, user_dir) = (until_nul(prefix), until_nul(user_dir));
                out.int("unfin_before", receiver.unfinished_bytes(prefix, user_dir));
                let is_rcv = receiver.is_receiving(prefix);
                let unfin = receiver.unfinished_bytes(prefix, user_dir);
                let max_custom = max_custom.clamp(0, 1_000_000_000);
                b(
                    out,
                    "srv_up_ok",
                    segments::server_upload_unfinished_allowed(
                        is_rcv, has_dir, unfin, tot_size, max_custom,
                    ),
                );
                receiver.drop_unfinished(prefix, user_dir);
                out.int("unfin_after", receiver.unfinished_bytes(prefix, user_dir));
            }
            // 4: bulk raw mission segments
            4 => {
                let (Some(tot_size), Some(tot_seg), Some(seg), Some(off), Some(first), Some(cnt)) =
                    (c.i32(), c.i32(), c.i32(), c.i32(), c.i32(), c.i32())
                else {
                    break;
                };
                let (Some(now), Some(t0), Some(t_last), Some(t_req), Some(path), Some(payload)) =
                    (c.u32(), c.u32(), c.u32(), c.u32(), c.bytes(), c.bytes())
                else {
                    break;
                };
                let path = until_nul(path);
                let max_seg = if off <= 0 { 1024 } else { off.min(4096) };
                let sc = segments::segment_count(tot_size, max_seg);
                out.int("seg_cnt", sc as i64);
                if sc > 0 && seg >= 0 && seg < sc {
                    let (so, ss) = segments::segment(tot_size, max_seg, seg);
                    out.int("seg_off", so as i64);
                    out.int("seg_sz", ss as i64);
                    let mut got = false;
                    let mut rcv_b = 0;
                    let mut rem = 2;
                    let done = segments::apply_received_segment(&mut got, ss, &mut rcv_b, &mut rem);
                    b(out, "seg_app_done", done);
                    out.int("seg_app_b", rcv_b as i64);
                    out.int("seg_app_rem", rem as i64);
                }
                let piece = Piece {
                    total_size: tot_size,
                    total_segments: tot_seg,
                    segment: seg,
                    offset: off,
                    data: payload,
                };
                if let Some(enc) = segments::encode_bulk_segment(path, &piece) {
                    out.text("bulk_enc", &enc);
                    if let Some(dec) = segments::decode_bulk(&enc) {
                        out.int("bulk_dec_kind", dec.kind as i64);
                        out.int("bulk_dec_tot", dec.total_size as i64);
                        out.int("bulk_dec_seg", dec.segment as i64);
                        out.text("bulk_dec_path", &dec.transfer_path);
                    }
                } else {
                    b(out, "bulk_enc_none", true);
                }
                if let Some(req) = segments::encode_bulk_request(first, cnt, tot_size) {
                    out.text("bulk_req", &req);
                }
                out.int("bulk_delay", segments::bulk_retransmit_delay(first, cnt, seg, 4) as i64);
                b(out, "bulk_wait", segments::bulk_should_wait(now, t0, t_req, t_last, 150));
                out.int(
                    "bulk_scan",
                    segments::bulk_missing_scan_limit(tot_seg, seg, now, t_last, 150, 1000) as i64,
                );
                out.int(
                    "bulk_lim",
                    segments::bulk_retransmit_segment_limit(now, t_last, 150) as i64,
                );
                let bounded_tot = tot_seg.clamp(0, 64);
                out.int(
                    "bulk_marked",
                    segments::bulk_mark_requested_range(&mut requested, bounded_tot, first, cnt)
                        as i64,
                );
                b(out, "bulk_was_req", segments::bulk_was_requested(&requested, first));
                b(out, "bulk_seen", segments::bulk_mark_seen(&mut seen, bounded_tot, seg));
                let times = BulkTimes {
                    now,
                    first_segment_time: t0,
                    last_segment_time: t_last,
                    last_request_time: t_req,
                    highest_received: seg,
                    last_request_first: first,
                    last_request_count: cnt,
                };
                if let Some((rf, rc, rd)) = segments::bulk_missing_request(&seen, &times) {
                    out.int("miss_first", rf as i64);
                    out.int("miss_cnt", rc as i64);
                    out.int("miss_delay", rd as i64);
                }
                let r = segments::bulk_resend_range(tot_size, first, cnt, true);
                out.int("resend_start", r.start as i64);
                out.int("resend_end", r.end as i64);
            }
            // 5: votes add
            5 => {
                let (Some(id), Some(thr), Some(player), Some(val), Some(sel), Some(id_count)) =
                    (c.bytes(), c.f32(), c.i32(), c.bytes(), c.bool(), c.u8())
                else {
                    break;
                };
                let mut ids = Vec::new();
                let count = (id_count as usize).min(16);
                for _ in 0..count {
                    let Some(p) = c.i32() else { return };
                    ids.push(p);
                }
                let applied = votings.add(id, thr, player, Some(val), sel, &ids);
                dump_applied(out, "vadd", applied);
            }
            // 6: votes check (with optional re-entrant clear matching 29c612d)
            6 => {
                let (Some(clear_on_apply), Some(id_count)) = (c.bool(), c.u8()) else { break };
                let mut ids = Vec::new();
                let count = (id_count as usize).min(16);
                for _ in 0..count {
                    let Some(p) = c.i32() else { return };
                    ids.push(p);
                }
                votings.check(&ids, |vs, applied| {
                    dump_applied(out, "vchk", Some(applied));
                    if clear_on_apply {
                        vs.clear();
                    }
                });
                out.int("v_rem", votings.items().len() as i64);
            }
            // 7: mission transfer & remote exec selector
            7 => {
                let (
                    Some(fs_l),
                    Some(fs_h),
                    Some(crc),
                    Some(off),
                    Some(scalar),
                    Some(dpnid),
                    Some(owner),
                ) = (c.i32(), c.i32(), c.i32(), c.i32(), c.i32(), c.i32(), c.i32())
                else {
                    break;
                };
                let (Some(e1), Some(e2)) = (c.bytes(), c.bytes()) else { break };
                let (e1, e2) = (until_nul(e1), until_nul(e2));
                let file_size = (u64::from(fs_h as u32) << 32) | u64::from(fs_l as u32);
                b(out, "m_match", mission::does_file_match_header(file_size, crc, fs_l, fs_h, crc));
                b(
                    out,
                    "m_mismatch_sz",
                    mission::does_file_match_header(
                        file_size.wrapping_add(1),
                        crc,
                        fs_l,
                        fs_h,
                        crc,
                    ),
                );
                b(
                    out,
                    "m_mismatch_crc",
                    mission::does_file_match_header(
                        file_size,
                        crc.wrapping_add(1),
                        fs_l,
                        fs_h,
                        crc,
                    ),
                );
                out.int("m_size", mission::header_transfer_size(fs_l, fs_h) as i64);
                b(out, "m_reset", mission::should_reset_bank(off));
                b(
                    out,
                    "m_re_scalar",
                    mission::remote_exec_target_replays_to(
                        &RemoteExecTarget::Scalar(scalar),
                        dpnid,
                        AI_PLAYER,
                        &|_| owner,
                    ),
                );
                b(
                    out,
                    "m_re_obj",
                    mission::remote_exec_target_replays_to(
                        &RemoteExecTarget::Object(scalar),
                        dpnid,
                        AI_PLAYER,
                        &|_| owner,
                    ),
                );
                b(
                    out,
                    "m_re_grp",
                    mission::remote_exec_target_replays_to(
                        &RemoteExecTarget::Group(scalar),
                        dpnid,
                        AI_PLAYER,
                        &|_| owner,
                    ),
                );
                let arr = RemoteExecTarget::Array(vec![
                    RemoteExecTarget::Scalar(2),
                    RemoteExecTarget::Group(scalar),
                ]);
                b(
                    out,
                    "m_re_arr",
                    mission::remote_exec_target_replays_to(&arr, dpnid, AI_PLAYER, &|_| owner),
                );
                out.text("m_brief", mission::mission_briefing_error_message(e1, e2));
                out.text("m_miss", &mission::mission_missing_addon_message(e1, &[e2]));
                let players = [
                    MissionPlayer { dpid: 1, state: 2, mission_file_valid: false, has_role: true },
                    MissionPlayer { dpid: 2, state: 3, mission_file_valid: true, has_role: true },
                    MissionPlayer { dpid: 3, state: 1, mission_file_valid: false, has_role: false },
                ];
                let rec = mission::collect_file_recipients(&players, 1, 2);
                out.int("m_rec_n", rec.len() as i64);
                let (all_ok, tracked) = mission::are_tracked_files_valid(&players, 1, 2);
                b(out, "m_trk_ok", all_ok);
                out.int("m_trk_n", tracked as i64);
            }
            // 8: bandwidth estimation
            8 => {
                let (
                    Some(is_bot),
                    Some(ded),
                    Some(n_players),
                    Some(mq),
                    Some(bq),
                    Some(mg),
                    Some(bg),
                ) = (c.bool(), c.bool(), c.i32(), c.i32(), c.i32(), c.i32(), c.i32())
                else {
                    break;
                };
                let (Some(has_info), Some(lat), Some(thr), Some(dur)) =
                    (c.bool(), c.i32(), c.i32(), c.f32())
                else {
                    break;
                };
                let (sm, sb) = estimate_server_bandwidth(&ServerBandwidthInput {
                    is_bot,
                    dedicated: ded,
                    n_players: n_players.clamp(0, 128),
                    msg_queued: mq,
                    bytes_queued: bq,
                    msg_guaranteed: mg,
                    bytes_guaranteed: bg,
                    has_connection_info: has_info,
                    throughput_bps: thr,
                    max_msg_send: 128,
                    ds_max_msg_send: 256,
                    min_bandwidth: 131_072,
                    ds_min_bandwidth: 262_144,
                    max_bandwidth: 10_485_760,
                    avg_frame_duration_ms: if dur.is_finite() {
                        dur.clamp(0.0, 1000.0)
                    } else {
                        16.0
                    },
                });
                out.int("bw_srv_m", sm as i64);
                out.int("bw_srv_b", sb as i64);
                let (cm, cb, poor) = estimate_client_bandwidth(&ClientBandwidthInput {
                    is_bot,
                    n_players: n_players.clamp(0, 128),
                    has_connection_info: has_info,
                    latency_ms: lat,
                    throughput_bps: thr,
                    max_msg_send: 128,
                    min_bandwidth: 131_072,
                    max_bandwidth: 10_485_760,
                });
                out.int("bw_cli_m", cm as i64);
                out.int("bw_cli_b", cb as i64);
                b(out, "bw_cli_poor", poor);
            }
            // 9: dispatch auth classification
            _ => {
                let Some(t) = c.i32() else { break };
                let types = ServerOriginTypes {
                    player: 1,
                    logout: 2,
                    squad: 3,
                    integrity_question: 4,
                    player_state: 5,
                    change_owner: 6,
                };
                match classify_auth(t, 20, &types) {
                    Some(a) => out.int("disp", a as i64),
                    None => out.int("disp", -1),
                }
            }
        }
    }
}

fn dump_applied(out: &mut Dump, label: &str, applied: Option<AppliedVote>) {
    match applied {
        Some(a) => {
            out.text(label, &a.id);
            out.text("vval", a.value.as_deref().unwrap_or(&[]));
        }
        None => b(out, "vnone", true),
    }
}

struct Writer(Vec<u8>);

impl Writer {
    fn new() -> Self {
        Self(Vec::new())
    }
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i64(&mut self, v: i64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    fn bytes(&mut self, b: &[u8]) {
        let len = b.len().min(255);
        self.0.push(len as u8);
        self.0.extend_from_slice(&b[..len]);
    }
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut s = Vec::new();

    // Seed 1: auth + paths + dispatch
    let mut w = Writer::new();
    w.u8(0);
    w.u8(1);
    w.u8(0);
    w.i32(2);
    w.i32(2);
    w.i32(99);
    w.i32(1);
    w.i32(3);
    w.i32(5);
    w.f32(0.5);
    w.i32(3);
    w.i32(1);
    w.i32(1);
    w.i32(1);
    w.i32(2);
    w.i32(3);
    w.i32(1);
    w.u8(1);
    w.bytes(b"BIS_fnc_test");
    w.bytes(b"bis_fnc_test");
    w.bytes(b"other");
    w.u8(1);
    w.bytes(b"Alpha");
    w.bytes(b"https://example.com/sq/logo.paa");
    w.bytes(b"https://example.com/sq/squad.xml");
    w.bytes(b"srvtmp");
    w.i32(42);
    w.bytes(b"face.paa");
    w.bytes(b"cache/");
    w.u8(9);
    w.i32(1);
    w.u8(9);
    w.i32(10);
    w.u8(9);
    w.i32(-1);
    s.push(w.0);

    // Seed 2: segments receive partial -> complete -> drop
    let mut w = Writer::new();
    w.u8(2);
    w.bytes(b"tmp/players/7/face.paa");
    w.i32(8);
    w.i32(2);
    w.i32(0);
    w.i32(0);
    w.bytes(b"ABCD");
    w.bytes(b"user/");
    w.u8(2);
    w.bytes(b"tmp/players/7/face.paa");
    w.i32(8);
    w.i32(2);
    w.i32(1);
    w.i32(4);
    w.bytes(b"EFGH");
    w.bytes(b"user/");
    w.u8(3);
    w.bytes(b"tmp/players/7/");
    w.bytes(b"user/");
    w.i32(1024);
    w.i64(1024 * 1024);
    w.u8(1);
    s.push(w.0);

    // Seed 3: votes including re-entrant clear
    let mut w = Writer::new();
    w.u8(5);
    w.bytes(b"kick");
    w.f32(0.5);
    w.i32(1);
    w.bytes(b"bob");
    w.u8(1);
    w.u8(2);
    w.i32(1);
    w.i32(2);
    w.u8(5);
    w.bytes(b"kick");
    w.f32(0.5);
    w.i32(2);
    w.bytes(b"bob");
    w.u8(1);
    w.u8(2);
    w.i32(1);
    w.i32(2);
    w.u8(5);
    w.bytes(b"map");
    w.f32(0.9);
    w.i32(1);
    w.bytes(b"m1");
    w.u8(0);
    w.u8(2);
    w.i32(1);
    w.i32(2);
    w.u8(6);
    w.u8(1);
    w.u8(1);
    w.i32(1);
    s.push(w.0);

    // Seed 4: bulk raw segments + mission + bandwidth
    let mut w = Writer::new();
    w.u8(4);
    w.i32(1000);
    w.i32(2);
    w.i32(0);
    w.i32(0);
    w.i32(0);
    w.i32(2);
    w.u32(2000);
    w.u32(1000);
    w.u32(1500);
    w.u32(1200);
    w.bytes(b"m.pbo");
    w.bytes(b"hello");
    w.u8(7);
    w.i32(4096);
    w.i32(0);
    w.i32(12345);
    w.i32(0);
    w.i32(2);
    w.i32(5);
    w.i32(5);
    w.bytes(b"");
    w.bytes(b"missing_addon");
    w.u8(8);
    w.u8(0);
    w.u8(1);
    w.i32(4);
    w.i32(2);
    w.i32(500);
    w.i32(1);
    w.i32(200);
    w.u8(1);
    w.i32(120);
    w.i32(65536);
    w.f32(16.67);
    s.push(w.0);

    Ok(s)
}
