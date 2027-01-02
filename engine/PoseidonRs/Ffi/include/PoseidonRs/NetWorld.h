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

#ifdef __cplusplus
} // extern "C"
#endif
