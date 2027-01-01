//! Per-player bandwidth estimation: `NetworkServer::EstimateBandwidth` (`NetworkServerMission.cpp`) and
//! `NetworkClient::EstimateBandwidth` (`NetworkClientActions.cpp`).

/// Inputs for `estimate_server_bandwidth`.
#[derive(Clone, Copy, Debug)]
pub struct ServerBandwidthInput {
    pub is_bot: bool,
    pub dedicated: bool,
    pub n_players: i32,
    pub msg_queued: i32,
    pub bytes_queued: i32,
    pub msg_guaranteed: i32,
    pub bytes_guaranteed: i32,
    pub has_connection_info: bool,
    pub throughput_bps: i32,
    pub max_msg_send: i32,
    pub ds_max_msg_send: i32,
    pub min_bandwidth: i32,
    pub ds_min_bandwidth: i32,
    pub max_bandwidth: i32,
    pub avg_frame_duration_ms: f32,
}

fn saturate_i32(value: i32, min: i32, max: i32) -> i32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// Returns `(n_msg_max, n_bytes_max)` matching `NetworkServer::EstimateBandwidth`.
pub fn estimate_server_bandwidth(input: &ServerBandwidthInput) -> (i32, i32) {
    if input.is_bot {
        return (i32::MAX, i32::MAX);
    }
    let mut n_msg = input.msg_queued;
    let mut n_bytes = input.bytes_queued;
    if input.msg_guaranteed > 0 {
        n_msg = n_msg.wrapping_add(input.msg_guaranteed);
        n_bytes = n_bytes.wrapping_add(input.bytes_guaranteed);
    }
    let (mut n_msg_max, min_bandwidth) = if input.dedicated {
        (input.ds_max_msg_send, input.ds_min_bandwidth)
    } else {
        (input.max_msg_send, input.min_bandwidth)
    };
    let mut bandwidth: i32 = 1024;
    if input.has_connection_info {
        bandwidth = bandwidth.wrapping_add(input.throughput_bps);
        bandwidth = bandwidth.wrapping_add(input.throughput_bps >> 2);
    }
    if input.n_players > 0 {
        let denom = 8_i32.wrapping_mul(input.n_players);
        if denom != 0 {
            bandwidth = saturate_i32(bandwidth, min_bandwidth / denom, input.max_bandwidth / 8);
        }
    }
    let n_bytes_f = 0.001_f64 * f64::from(input.avg_frame_duration_ms) * f64::from(bandwidth);
    // Match C++ toInt(double): round to nearest even / lrint on x86-64.
    let mut n_bytes_max = to_int_round(n_bytes_f);
    n_bytes_max = n_bytes_max.wrapping_sub(n_bytes);
    n_msg_max = n_msg_max.wrapping_sub(n_msg);
    (n_msg_max, n_bytes_max)
}

/// Inputs for `estimate_client_bandwidth`.
#[derive(Clone, Copy, Debug)]
pub struct ClientBandwidthInput {
    pub is_bot: bool,
    pub n_players: i32,
    pub has_connection_info: bool,
    pub latency_ms: i32,
    pub throughput_bps: i32,
    pub max_msg_send: i32,
    pub min_bandwidth: i32,
    pub max_bandwidth: i32,
}

/// Returns `(n_msg_max, n_bytes_max, mark_poor_quality)` matching `NetworkClient::EstimateBandwidth`.
pub fn estimate_client_bandwidth(input: &ClientBandwidthInput) -> (i32, i32, bool) {
    if input.is_bot {
        return (i32::MAX, i32::MAX, false);
    }
    let n_msg_max = input.max_msg_send;
    let mut n_bytes_max: i32 = 1024;
    let mut mark_poor = false;
    if input.has_connection_info {
        n_bytes_max = n_bytes_max.wrapping_add(input.throughput_bps);
        n_bytes_max = n_bytes_max.wrapping_add(input.throughput_bps >> 2);
        if input.latency_ms >= 500 {
            mark_poor = true;
        }
    }
    if input.n_players > 0 {
        n_bytes_max = saturate_i32(n_bytes_max, input.min_bandwidth / 8, input.max_bandwidth / 8);
    }
    (n_msg_max, n_bytes_max, mark_poor)
}

fn to_int_round(x: f64) -> i32 {
    // Matches Engine toInt(double) (round-half-to-even via rint/cvtsd2si on x86-64).
    let r = x.round_ties_even();
    if !r.is_finite() {
        return 0;
    }
    r.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}
