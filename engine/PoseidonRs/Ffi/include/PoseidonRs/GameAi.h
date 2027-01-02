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

    typedef struct PrsExperienceDestroyInfo
    {
        float max_cost;
        float exp;
    } PrsExperienceDestroyInfo;

    uint16_t prs_ai_time_relative_encode(int32_t delta, int32_t owner);
    int32_t prs_ai_time_relative_decode(uint16_t packed);
    float prs_ai_exp_for_rank(int32_t rank, bool ingame, const float* table, int32_t count);
    int32_t prs_ai_rank_from_exp(float exp, bool ingame, const float* table, int32_t count);
    float prs_experience_for_destroyed_cost(float cost, const PrsExperienceDestroyInfo* table, int32_t count);
    float prs_ass_step_cost(int32_t dx, int32_t dz, float c_from, float c_to, float c_mid1, float c_mid2);

    float prs_path_planner_heuristic(float dx, float dz);
    float prs_path_planner_segment_dist2(const float beg[3], const float end[3], const float pos[3]);
    int32_t prs_path_planner_find_best_index(const float* positions, int32_t count, const float pos[3]);

    float prs_ai_rank_to_skill(int32_t rank);
    void prs_ai_rotate_arcade_xz(float pos_x, float pos_z, float angle_deg, float center_x, float center_z, float alpha,
                                 float* out_x, float* out_z, float* out_angle_deg);

    typedef void (*PrsAiCellCallback)(void* ctx, int32_t cx, int32_t cz);
    void prs_ai_locker_position_cells(float pos_x, float pos_z, float radius, float oper_item_grid,
                                      float inv_oper_item_grid, void* ctx, PrsAiCellCallback callback);

    typedef struct PrsLockerItemCell
    {
        int32_t x0;
        int32_t z0;
        int32_t x1;
        int32_t z1;
    } PrsLockerItemCell;

    bool prs_ai_locker_item_cell(int32_t x, int32_t z, int32_t oper_item_range, int32_t land_range,
                                 PrsLockerItemCell* out);

    float prs_ai_target_fading_position_accuracy(int32_t glob_time_ms, int32_t time_ms);
    float prs_ai_target_fading_accuracy(int32_t glob_time_ms, int32_t time_ms, float accuracy);

    void prs_ai_exposure_dirty_cells(int32_t x, int32_t z, float max_range, float inv_land_grid, int32_t land_range,
                                     int32_t land_range_mask, void* ctx, PrsAiCellCallback callback);

    typedef struct PrsAiTargetChangeKey
    {
        uint64_t id_exact;
        uint64_t type_id;
        bool erase;
        bool enemy;
    } PrsAiTargetChangeKey;

    int32_t prs_ai_map_find_cancel_change(const PrsAiTargetChangeKey* queue, size_t count, bool erase, bool enemy,
                                          uint64_t id_exact, uint64_t type_id);
    int32_t prs_ai_center_get_language(int32_t side);
    bool prs_ai_center_is_friendly(const float* friends, size_t count, int32_t side);
    bool prs_ai_center_is_enemy(const float* friends, size_t count, int32_t side);

#ifdef __cplusplus
} // extern "C"
#endif
