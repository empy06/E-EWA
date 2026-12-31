//! `NetworkParams` of `Legacy/NetApi.hpp`.

/// Factor and summand.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grow {
    pub mul: f32,
    pub add: f32,
}

/// What the class `sockets` of a configuration can change. Times are in microseconds, bandwidths
/// in bytes per second. Laid out as in C++.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    pub winsock_version: f32,
    pub receive_buffer: u32,
    /// With the headers of IP and UDP.
    pub max_packet_size: u32,
    /// After so many seconds without a packet, a connection counts as lost.
    pub drop_gap: u32,
    pub ack_timeout_a: u32,
    pub ack_timeout_b: u32,
    /// How often a message is acknowledged.
    pub ack_redundancy: u32,
    pub init_bandwidth: u32,
    pub min_bandwidth: u32,
    pub max_bandwidth: u32,
    /// Whoever sends less than this does not get more bandwidth.
    pub min_activity: u32,
    pub init_latency: u32,
    pub min_latency_update: u32,
    pub min_latency_mul: f32,
    pub min_latency_add: f32,
    pub good_ack_band_fade: f32,
    pub out_window: u32,
    pub ack_window: u32,
    pub max_channel_bit_mask: u32,
    pub lost_latency_mul: f32,
    pub lost_latency_add: f32,
    pub max_output_ack_mask: u32,
    pub min_ack_history: u32,
    pub max_dropouts: f32,
    pub mid_dropouts: f32,
    pub ok_dropouts: f32,
    pub min_dropouts: f32,
    pub latency_over_mul: f32,
    pub latency_over_add: f32,
    pub latency_worse_mul: f32,
    pub latency_worse_add: f32,
    pub latency_ok_mul: f32,
    pub latency_ok_add: f32,
    pub latency_best_mul: f32,
    pub latency_best_add: f32,
    pub max_band_over_good: f32,
    pub safe_max_band_over_good: f32,
    /// By how the connection does, from -2 (bad) to 2, and 3 for the start.
    pub grow: [Grow; 6],
}

impl Default for Params {
    fn default() -> Self {
        let grow = |mul, add| Grow { mul, add };
        Self {
            winsock_version: 1.1,
            receive_buffer: 65535,
            max_packet_size: 1490,
            drop_gap: 90,
            ack_timeout_a: 3,
            ack_timeout_b: 400_000,
            ack_redundancy: 2,
            init_bandwidth: 4000,
            min_bandwidth: 600,
            max_bandwidth: 2_000_000,
            min_activity: 400,
            init_latency: 0,
            min_latency_update: 6_000_000,
            min_latency_mul: 1.04,
            min_latency_add: 1000.0,
            good_ack_band_fade: 0.98,
            out_window: 3_000_000,
            ack_window: 3_000_000,
            max_channel_bit_mask: 65536,
            lost_latency_mul: 2.5,
            lost_latency_add: 150_000.0,
            max_output_ack_mask: 400,
            min_ack_history: 15,
            max_dropouts: 0.150,
            mid_dropouts: 0.100,
            ok_dropouts: 0.050,
            min_dropouts: 0.020,
            latency_over_mul: 2.2,
            latency_over_add: 30_000.0,
            latency_worse_mul: 1.8,
            latency_worse_add: 20_000.0,
            latency_ok_mul: 1.4,
            latency_ok_add: 10_000.0,
            latency_best_mul: 1.1,
            latency_best_add: 3000.0,
            max_band_over_good: 1.4,
            safe_max_band_over_good: 1.2,
            grow: [
                grow(0.90, 20.0),
                grow(0.98, 10.0),
                grow(1.0, 0.0),
                grow(1.02, 20.0),
                grow(1.10, 40.0),
                grow(1.30, 50.0),
            ],
        }
    }
}
