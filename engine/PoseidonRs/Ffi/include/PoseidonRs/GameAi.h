#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct PrsPathNode
    {
        float pos[3];
        float cost;
        bool in_house;
    } PrsPathNode;

    int32_t prs_ai_path_find_nearest(const PrsPathNode* nodes, int32_t count, const float* pos);
    float prs_ai_path_distance(const PrsPathNode* nodes, int32_t count, int32_t index, const float* pos);
    int32_t prs_ai_path_find_next(const PrsPathNode* nodes, int32_t count, const float* pos);
    float prs_ai_path_cost_at_pos(const PrsPathNode* nodes, int32_t count, const float* pos);
    void prs_ai_path_nearest_pos(const PrsPathNode* nodes, int32_t count, const float* pos, float* out);
    void prs_ai_path_pos_at_cost(const PrsPathNode* nodes, int32_t count, float cost, float* out);
    bool prs_ai_path_in_house_at_cost(const PrsPathNode* nodes, int32_t count, float cost);
    void prs_ai_path_pos_at_cost_point(const PrsPathNode* nodes, int32_t count, float cost, const float* point,
                                       float* out);
    float prs_ai_path_speed_at_cost(const PrsPathNode* nodes, int32_t count, float cost, float unaccessible);

    int32_t prs_ai_campaign_score_points(float score, float min_score, float avg_score, float max_score);

#ifdef __cplusplus
} // extern "C"
#endif
