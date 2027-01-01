#pragma once

/* C interface of poseidon_net::rules. Keep in step with engine/PoseidonRs/Ffi/src/net/rules.rs. */

#include <PoseidonRs/PoseidonRs.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct prs_rules_text
    {
        const uint8_t* data;
        size_t size;
    } prs_rules_text;

    /* --- Opaque receiver of file segments (NetworkComponent::_files) --- */

    typedef struct prs_rules_receiver prs_rules_receiver;

    prs_rules_receiver* prs_rules_receiver_new(void);
    void prs_rules_receiver_free(prs_rules_receiver* receiver);

    /* Returns: -1 refused, 0 partial, +1 complete (completed file bytes written via `write`). */
    int32_t prs_rules_receiver_receive(prs_rules_receiver* receiver, prs_rules_text path, int32_t total_size,
                                       int32_t total_segments, int32_t segment, int32_t offset, prs_rules_text data,
                                       prs_write_fn write, void* ctx);

    bool prs_rules_receiver_has_segment(const prs_rules_receiver* receiver, prs_rules_text path, int32_t segment);
    int64_t prs_rules_receiver_unfinished_bytes(const prs_rules_receiver* receiver, prs_rules_text prefix,
                                                prs_rules_text user_dir);
    bool prs_rules_receiver_is_receiving(const prs_rules_receiver* receiver, prs_rules_text path);
    int32_t prs_rules_receiver_pending_bytes(const prs_rules_receiver* receiver, prs_rules_text path);
    void prs_rules_receiver_drop_unfinished(prs_rules_receiver* receiver, prs_rules_text prefix,
                                            prs_rules_text user_dir);

    /* Writes received bytes and total bytes of the last in-flight file; returns false if none. */
    bool prs_rules_receiver_progress(const prs_rules_receiver* receiver, int32_t* out_received, int32_t* out_total);

    /* Computes a bulk mission resend request from the in-flight file at `path`. Returns true if a request should
     * be sent now, filling `out_total_segments`, `out_first_missing`, `out_missing_count`, and `out_delay`. */
    bool prs_rules_receiver_missing_request(const prs_rules_receiver* receiver, prs_rules_text path, uint32_t now,
                                            uint32_t first_segment_time, uint32_t last_segment_time,
                                            uint32_t last_request_time, int32_t highest_received,
                                            int32_t last_request_first, int32_t last_request_count,
                                            int32_t* out_total_segments, int32_t* out_first_missing,
                                            int32_t* out_missing_count, uint32_t* out_delay);

    bool prs_rules_server_upload_unfinished_allowed(bool is_receiving, bool has_upload_dir, int64_t unfinished_bytes,
                                                    int32_t total_size, int64_t max_custom_file_size);

    /* --- Votes (stateless helpers over C++ Voting/Vote arrays) --- */

    typedef struct prs_rules_vote
    {
        int32_t player;
        prs_rules_text value;
    } prs_rules_vote;

    /* Returns true if the voting passes its threshold or selection rule. */
    bool prs_rules_voting_check(const prs_rules_vote* votes, size_t vote_count, const int32_t* identities,
                                size_t identity_count, float threshold, bool selection);

    /* Finds the most popular vote index (or -1 if empty) and writes max / second-max counts. */
    int32_t prs_rules_voting_best(const prs_rules_vote* votes, size_t vote_count, int32_t* out_max, int32_t* out_max2);

    /* --- Mission transfer & paths --- */

    bool prs_rules_is_safe_transferred_asset_path(prs_rules_text path);
    bool prs_rules_is_safe_mission_file_name(prs_rules_text name);
    void prs_rules_mission_cache_base_path(prs_rules_text cache_folder, prs_rules_text name, prs_write_fn write,
                                           void* ctx);
    void prs_rules_mission_cache_pbo_path(prs_rules_text cache_folder, prs_rules_text name, prs_write_fn write,
                                          void* ctx);
    void prs_rules_mission_cache_pbo_from_transfer(prs_rules_text cache_folder, prs_rules_text transfer_path,
                                                   prs_write_fn write, void* ctx);
    void prs_rules_mission_bank_path(prs_rules_text transfer_path, prs_write_fn write, void* ctx);

    /* --- Bandwidth --- */

    typedef struct prs_rules_server_bandwidth_in
    {
        bool is_bot;
        bool dedicated;
        int32_t n_players;
        int32_t msg_queued;
        int32_t bytes_queued;
        int32_t msg_guaranteed;
        int32_t bytes_guaranteed;
        bool has_connection_info;
        int32_t throughput_bps;
        int32_t max_msg_send;
        int32_t ds_max_msg_send;
        int32_t min_bandwidth;
        int32_t ds_min_bandwidth;
        int32_t max_bandwidth;
        float avg_frame_duration_ms;
    } prs_rules_server_bandwidth_in;

    void prs_rules_estimate_server_bandwidth(const prs_rules_server_bandwidth_in* input, int32_t* out_msg_max,
                                             int32_t* out_bytes_max);

    typedef struct prs_rules_client_bandwidth_in
    {
        bool is_bot;
        int32_t n_players;
        bool has_connection_info;
        int32_t latency_ms;
        int32_t throughput_bps;
        int32_t max_msg_send;
        int32_t min_bandwidth;
        int32_t max_bandwidth;
    } prs_rules_client_bandwidth_in;

    void prs_rules_estimate_client_bandwidth(const prs_rules_client_bandwidth_in* input, int32_t* out_msg_max,
                                             int32_t* out_bytes_max, bool* out_mark_poor);

#ifdef __cplusplus
}
#endif
