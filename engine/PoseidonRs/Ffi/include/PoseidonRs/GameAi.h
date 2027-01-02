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

    typedef struct PrsLicensePlateTextTuning
    {
        float width_scale;
        float horizontal_offset;
        float vertical_offset;
        float surface_offset;
        float softness;
    } PrsLicensePlateTextTuning;

    typedef struct PrsLicensePlateTextFrame
    {
        float origin[3];
        float up[3];
        float right[3];
    } PrsLicensePlateTextFrame;

    void prs_build_license_plate_text_frame(const float center[3], const float normal[3], const float model_up[3],
                                            float size, const PrsLicensePlateTextTuning* tuning,
                                            PrsLicensePlateTextFrame* out);

    size_t prs_join_unit_numbers(const uint8_t* bits, size_t count, uint8_t* out_buf, size_t out_cap);

#ifdef __cplusplus
} // extern "C"
#endif
