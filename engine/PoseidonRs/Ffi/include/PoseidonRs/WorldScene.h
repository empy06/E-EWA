#pragma once

#include <PoseidonRs/WorldSim.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct PrsSurfaceDrawKey
    {
        int32_t pass_order;
        uint64_t shape;
        float distance2;
    } PrsSurfaceDrawKey;

    typedef struct PrsObject2DQuadCorners
    {
        int32_t bottom_left;
        int32_t bottom_right;
        int32_t top_left;
        int32_t top_right;
    } PrsObject2DQuadCorners;

    typedef struct PrsWatchAngles
    {
        float hour;
        float minute;
    } PrsWatchAngles;

    typedef struct PrsDetectorArea
    {
        float a;
        float b;
        float e;
        float sin_angle;
        float cos_angle;
        bool rectangular;
    } PrsDetectorArea;

    float prs_alpha_object_depth(float centre_z, float radius);
    int32_t prs_compare_alpha_depth(float z_coord_a, float z_coord_b);
    int32_t prs_surface_pass_order(bool is_transient_decal);
    int32_t prs_compare_surface_draw(const PrsSurfaceDrawKey* a, const PrsSurfaceDrawKey* b);

    void prs_select_object_2d_quad_corners(const PrsVec3* positions, size_t positions_len, const int32_t* vertices,
                                           PrsObject2DQuadCorners* out);

    float prs_indicator_angle(float value, float min_value, float inv_values_range, float full_angle);
    void prs_indicator_watch_angles(float time_of_day, bool reversed, PrsWatchAngles* out);

    void prs_detector_set_area(float a, float b, float angle, bool rectangular, PrsDetectorArea* out);
    bool prs_detector_is_inside(const PrsVec3* origin, float a, bool rectangular, const PrsVec3* pos, const PrsVec3* f1,
                                const PrsVec3* f2);

    float prs_target_fading_spotability(int32_t now_ms, int32_t spotability_time_ms, float spotability);
    float prs_target_fading_accuracy(int32_t now_ms, int32_t accuracy_time_ms, float accuracy);
    void prs_target_limit_error(const PrsVec3* pos_error, float error, PrsVec3* out);
    void prs_target_extrapolated_aiming_pos(const float position[3], const float speed[3], float time_from_seen,
                                            float out[3]);

    void prs_make_destroyed_vertex(const float pos[3], float y_offset, int32_t seed, float coef,
                                   const float random_table[1024], float out[3]);
    void prs_make_tree_destroyed_vertex(const float pos[3], float y_offset, int32_t seed, float coef,
                                        const float random_table[1024], float out[3]);
    uint32_t prs_clip_land_keep_flags(uint32_t clip, uint32_t land_mask, uint32_t land_keep);

#ifdef __cplusplus
} // extern "C"
#endif
