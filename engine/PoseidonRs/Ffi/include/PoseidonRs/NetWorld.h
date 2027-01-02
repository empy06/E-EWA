#pragma once

/* C interface of poseidon_net::world. Keep in step with engine/PoseidonRs/Ffi/src/net/world.rs. */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct PoseidonNetRemoteExecTargetNode
    {
        int32_t kind;   /* 0 = Scalar, 1 = Object, 2 = Group, 3 = Array */
        int32_t value0; /* scalar value, NetworkId::creator, or array item count */
        int32_t value1; /* NetworkId::id for Object/Group, 0 otherwise */
    } PoseidonNetRemoteExecTargetNode;

    float poseidon_net_world_calculate_error_coef(const float* pos, const float* cam_pos);

    void poseidon_net_world_min_max_avg_reset(float* min, float* max, float* sum, float* weight);
    void poseidon_net_world_min_max_avg_sample(float* min, float* max, float* sum, float* weight, float value,
                                               float sample_weight);
    float poseidon_net_world_min_max_avg_get_min(float min, float max, float sum, float weight);
    float poseidon_net_world_min_max_avg_get_max(float min, float max, float sum, float weight);
    float poseidon_net_world_min_max_avg_get_avg(float min, float max, float sum, float weight);

    int32_t poseidon_net_world_file_transfer_segment_count(int32_t total_size, int32_t max_segment_size);
    bool poseidon_net_world_file_transfer_apply_received_segment(bool* segment_received, int32_t segment_size,
                                                                 int32_t* received_bytes, int32_t* remaining_segments);

    bool poseidon_net_world_remote_exec_selector_encode(const PoseidonNetRemoteExecTargetNode* nodes, size_t node_count,
                                                        uint8_t** out_bytes, size_t* out_len);
    bool poseidon_net_world_remote_exec_selector_decode(const uint8_t* bytes, size_t len,
                                                        PoseidonNetRemoteExecTargetNode** out_nodes,
                                                        size_t* out_node_count);

    void poseidon_net_world_free_bytes(uint8_t* ptr, size_t len);
    void poseidon_net_world_free_remote_exec_nodes(PoseidonNetRemoteExecTargetNode* ptr, size_t count);

    typedef struct PoseidonNetTransportMessageAge
    {
        float age_sec;
        bool is_negative;
        bool is_overflow;
    } PoseidonNetTransportMessageAge;

    PoseidonNetTransportMessageAge poseidon_net_world_compute_message_age(uint64_t now, uint64_t last);
    bool poseidon_net_world_is_version_or_mod_mismatch(int32_t session_required_version, int32_t session_actual_version,
                                                       int32_t session_equal_mod_required, const char* session_mod,
                                                       const char* session_version_tag, int32_t req_required_version,
                                                       int32_t req_actual_version, const char* req_mod,
                                                       const char* req_version_tag);
    int32_t poseidon_net_world_evaluate_create_player(int32_t session_required_version, int32_t session_actual_version,
                                                      int32_t session_equal_mod_required, const char* session_mod,
                                                      const char* session_version_tag, const char* server_password,
                                                      int32_t req_required_version, int32_t req_actual_version,
                                                      const char* req_mod, const char* req_version_tag,
                                                      const char* req_password, size_t req_password_cap);
    bool poseidon_net_world_is_session_full(int32_t max_players, uint32_t user_count);
    size_t poseidon_net_world_build_session_name_fallback(const char* session_name_init, const char* hostname,
                                                          char* out, size_t outsz);

    void poseidon_net_world_reset_session_packet(int32_t* actual_version, int32_t* required_version,
                                                 int32_t* game_state, int32_t* max_players, int32_t* num_players,
                                                 int16_t* password, int16_t* port, int16_t* equal_mod_required,
                                                 char* name, size_t name_len, char* mission, size_t mission_len,
                                                 char* mod_buf, size_t mod_len, char* version_tag,
                                                 size_t version_tag_len);
    void poseidon_net_world_init_session_packet(int32_t* actual_version, int32_t* required_version, int32_t* game_state,
                                                int32_t* max_players, int32_t* num_players, int16_t* password,
                                                int16_t* port, int16_t* equal_mod_required, char* name, size_t name_len,
                                                char* mission, size_t mission_len, char* mod_buf, size_t mod_len,
                                                char* version_tag, size_t version_tag_len, int32_t version_actual,
                                                int32_t version_required, bool eq_mod_req, int32_t max_players_val,
                                                bool password_protected, uint16_t session_port,
                                                const char* session_name, const char* src_mod,
                                                const char* src_version_tag);
    void poseidon_net_world_update_session_description(int32_t* game_state, char* mission, size_t mission_len,
                                                       int32_t state, const char* mission_src);
    void poseidon_net_world_apply_session_player_delta(int32_t* num_players, int32_t delta);
    void poseidon_net_world_build_terminate_packet(uint32_t reason, uint8_t* out_bytes);
    uint32_t poseidon_net_world_parse_terminate_reason(const uint8_t* data, size_t length);

    uint64_t poseidon_net_world_compute_handshake_timeout(uint64_t now);
    uint64_t poseidon_net_world_compute_handshake_next_retry(uint64_t now);
    double poseidon_net_world_compute_handshake_elapsed_seconds(uint64_t now, uint64_t timeout);
    bool poseidon_net_world_should_continue_handshake_wait(int32_t ack_player, uint64_t now, uint64_t timeout);
    bool poseidon_net_world_try_apply_ack_player(int32_t packet_result, int32_t packet_player_no, int32_t* ack_player,
                                                 int32_t* player_no);
    int32_t poseidon_net_world_resolve_handshake_result(int32_t ack_player);

    size_t poseidon_net_world_build_enum_port_list(uint16_t first_port, uint16_t* out_ports, size_t out_count);
    void poseidon_net_world_build_enum_request(int32_t magic_app, uint8_t* out_bytes);

    void poseidon_net_world_build_enum_response(const uint8_t* session_bytes, uint32_t magic, uint32_t request,
                                                int32_t num_players, uint8_t* out_bytes);
    bool poseidon_net_world_is_enum_response_size(size_t length);
    bool poseidon_net_world_try_parse_enum_response(const uint8_t* data, size_t length, uint8_t* out_packet,
                                                    char* out_mod, char* out_version_tag, bool* out_equal_mod_required);
    uint32_t poseidon_net_world_compute_enum_ping_ms(uint64_t receive_time, uint64_t request_time);

    void poseidon_net_world_build_ack_player_packet(int32_t result, int32_t player_no, uint8_t* out_bytes);
    void poseidon_net_world_build_reconnect_player_packet(int32_t player_no, uint8_t* out_bytes);
    void poseidon_net_world_build_create_player_packet(int32_t magic_application, const char* player_name,
                                                       const char* password, const char* src_mod,
                                                       const char* src_version_tag, int32_t version_actual,
                                                       int32_t version_required, bool bot_client, int32_t unique_id,
                                                       uint8_t* out_bytes);

    void poseidon_net_world_build_create_player_info(int32_t player, const uint8_t* request_bytes, int32_t* out_player,
                                                     bool* out_bot_client, char* out_name, char* out_mod,
                                                     char* out_version_tag);
    bool poseidon_net_world_was_create_player_name_truncated(const char* request_name, const char* info_name);
    int32_t poseidon_net_world_build_delete_player_info(int32_t player);

    typedef struct PoseidonNetTokenBucket
    {
        double tokens;
        double rate_per_sec;
        double burst;
        uint32_t last_ms;
        bool initialized;
    } PoseidonNetTokenBucket;

    void poseidon_net_world_token_bucket_configure(PoseidonNetTokenBucket* bucket, double rate, double burst_cap);
    bool poseidon_net_world_token_bucket_try_consume(PoseidonNetTokenBucket* bucket, uint32_t now_ms);

    bool poseidon_net_world_wire_valid_count(int32_t count, int32_t cap);
    bool poseidon_net_world_wire_valid_length(int32_t length, int32_t cap);
    bool poseidon_net_world_wire_mul_fits_int(int32_t count, int32_t elem_size);
    bool poseidon_net_world_wire_range_in_bounds(int32_t offset, int32_t span, int32_t size);
    int32_t poseidon_net_world_wire_trailing_element_count(int32_t payload_bytes, int32_t header_bytes,
                                                           int32_t elem_bytes);
    bool poseidon_net_world_wire_serial_within_span(uint32_t serial, uint32_t lo, uint32_t hi, int64_t span);
    bool poseidon_net_world_wire_decode_count_fits(int32_t count, int32_t remaining_bytes);
    bool poseidon_net_world_wire_segment_in_bounds(int32_t tot_size, int32_t tot_segments, int32_t cur_segment,
                                                   int32_t offset, int32_t data_size);
    bool poseidon_net_world_wire_valid_identifier(const char* s, int32_t max_len);

    int32_t poseidon_net_world_session_catalog_find_by_endpoint(const uint32_t* ips, const uint16_t* ports,
                                                                size_t count, uint32_t ip, uint16_t port);
    bool poseidon_net_world_session_catalog_has_recent_port_candidate(const uint32_t* ips, const uint16_t* ports,
                                                                      const uint32_t* last_times, size_t count,
                                                                      uint32_t ip, uint16_t port,
                                                                      uint16_t port_interval, int32_t ports_to_try,
                                                                      uint32_t now_seconds, uint32_t min_retry_seconds);
    bool poseidon_net_world_session_catalog_is_expired(uint32_t last_time, uint32_t now_seconds,
                                                       uint32_t max_age_seconds);
    uint32_t poseidon_net_world_session_catalog_update_ping_ema(uint32_t old_ping, uint32_t new_ping);

    size_t poseidon_net_world_decode_url_address(const char* address, int32_t default_port, char* out_ip,
                                                 size_t out_ip_cap, int32_t* out_port);
    size_t poseidon_net_world_format_default_loopback_address(int32_t port, char* out, size_t outsz);

    float poseidon_net_world_read_client_last_msg_age_reported(uint64_t now, uint64_t last_msg_reported);
    bool poseidon_net_world_update_client_dropped_state(bool am_i_bot, bool channel_dropped, bool* session_terminated,
                                                        int32_t* why_terminated, int32_t ntr_timeout);
    bool poseidon_net_world_read_client_session_terminated(bool has_channel, bool am_i_bot, bool channel_dropped,
                                                           bool* session_terminated, int32_t* why_terminated,
                                                           int32_t ntr_timeout);

    int32_t poseidon_net_world_find_pending_create_player(const int32_t* player_ids, size_t count,
                                                          int32_t target_player);

    bool prs_net_http_test_rewrite_valid(const char* source, size_t source_len, const char* target, size_t target_len);
    bool prs_net_try_handle_client_control_message(uint32_t magic, const uint8_t* data, size_t length,
                                                   int32_t* ack_player, int32_t* player_no, bool* session_terminated,
                                                   int32_t* why_session_terminated);

    typedef struct PoseidonNetPlayerAckResponseMeta
    {
        uint16_t flags;
        bool set_distant;
        bool check_connectivity;
    } PoseidonNetPlayerAckResponseMeta;

    PoseidonNetPlayerAckResponseMeta prs_net_build_player_ack_response_meta(bool success, uint16_t msg_magic_flag,
                                                                            uint16_t msg_vim_flag,
                                                                            uint16_t msg_from_bcast_flag);

    typedef struct PoseidonNetChannelMetricsConverted
    {
        int32_t latency_avg_ms;
        uint32_t latency_act_ms;
        uint32_t latency_min_ms;
        uint8_t throughput_grow_mode;
        uint8_t throughput_ping_mode;
        uint8_t throughput_loss_mode;
        float ack_wait_avg_sec;
        float ack_wait_max_sec;
    } PoseidonNetChannelMetricsConverted;

    PoseidonNetChannelMetricsConverted prs_net_convert_channel_metrics(uint32_t latency_avg_us, uint32_t latency_act_us,
                                                                       uint32_t latency_min_us, int32_t grow_mode,
                                                                       int32_t grow_mode_ping, int32_t grow_mode_lost,
                                                                       uint32_t revisited_ave_age,
                                                                       uint32_t revisited_max_age);

    typedef bool (*PoseidonNetSendChunkFn)(void* ctx, int32_t packet_size, uint16_t packet_flags);
    uint16_t prs_net_transport_guaranteed_message_flags(bool urgent);
    uint16_t prs_net_transport_broadcast_message_flags(bool guaranteed, bool urgent);
    int32_t prs_net_transport_max_guaranteed_payload(int32_t max_message);
    bool prs_net_transport_message_fragments(int32_t buffer_size, int32_t max_message, uint16_t base_flags,
                                             PoseidonNetSendChunkFn send_chunk, void* ctx);

    enum PoseidonNetTransportFragmentAction
    {
        POSEIDON_NET_FRAGMENT_PASS_THROUGH = 0,
        POSEIDON_NET_FRAGMENT_URGENT_CLOSE = 1,
        POSEIDON_NET_FRAGMENT_URGENT_APPEND = 2,
        POSEIDON_NET_FRAGMENT_NORMAL_CLOSE = 3,
        POSEIDON_NET_FRAGMENT_NORMAL_APPEND = 4,
    };

    uint8_t prs_net_transport_classify_fragment_action(uint32_t flags);
    int32_t prs_net_transport_create_player_slot_end(int32_t unique_id, int32_t unique_to_try);
    int32_t prs_net_transport_evaluate_create_player_slot(int32_t player, int32_t player_end, int32_t max_players,
                                                          uint32_t user_count);
    bool prs_net_transport_should_destroy_dropped_player(int32_t player, int32_t bot_id, bool dropped);

#ifdef __cplusplus
} // extern "C"
#endif
