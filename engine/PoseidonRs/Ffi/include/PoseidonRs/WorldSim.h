#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct PrsVec3
    {
        float x;
        float y;
        float z;
    } PrsVec3;

    typedef struct PrsMat3
    {
        PrsVec3 aside;
        PrsVec3 up;
        PrsVec3 direction;
    } PrsMat3;

    typedef struct PrsMat4
    {
        PrsMat3 orientation;
        PrsVec3 position;
    } PrsMat4;

    typedef struct PrsRemoteInterpParams
    {
        float ease_speed_abs;
        float ease_speed_rel;
        float snap_dist_abs;
        float snap_dist_rel;
        float max_speed_change;
        float max_ang_vel;
        float converge_pos;
    } PrsRemoteInterpParams;

    typedef struct PrsRemoteInterpResult
    {
        PrsVec3 position;
        PrsVec3 speed;
        PrsMat3 orientation;
        bool active;
        bool snapped;
    } PrsRemoteInterpResult;

    typedef struct PrsClothKnot
    {
        PrsVec3 pos;
        PrsVec3 vel;
        PrsVec3 norm;
    } PrsClothKnot;

    typedef struct PrsClothParams
    {
        float x_min;
        float y_min;
        float x_size;
        float y_size;
        float max_step;
        float stretch_coef;
        float fric_coef;
        float wind_coef;
        float grav_coef;
    } PrsClothParams;

    void prs_remote_interp_step(bool* has_target, PrsVec3* target_pos, const PrsVec3* target_speed,
                                const PrsMat3* target_orient, float delta_t, const PrsVec3* cur_pos,
                                const PrsVec3* cur_speed, const PrsMat3* cur_orient,
                                const PrsRemoteInterpParams* params, PrsRemoteInterpResult* out);

    void prs_cloth_init_pos(PrsClothKnot* knots, int32_t w, int32_t h, float x_min, float y_min, float x_size,
                            float y_size, const PrsMat4* pos, const PrsVec3* vel);

    void prs_cloth_simulate(PrsClothKnot* knots, int32_t w, int32_t h, const PrsClothParams* params, const PrsMat4* pos,
                            const PrsVec3* velocity, float time, const PrsVec3* wind, const PrsVec3* inertia);

    void prs_cloth_set_knot(PrsClothKnot* knots, int32_t w, int32_t h, float x, float y, const PrsVec3* pos,
                            const PrsVec3* vel, const PrsVec3* norm);

    bool prs_cloth_is_constraint(int32_t x, int32_t y);

    void prs_cloth_get_position(const PrsClothKnot* knots, int32_t w, int32_t h, float x, float y, PrsVec3* out);

    void prs_cloth_get_normal(const PrsClothKnot* knots, int32_t w, int32_t h, float x, float y, PrsVec3* out);

    typedef struct PrsSurroundObstacle
    {
        float obj_radius;
        float dist2;
    } PrsSurroundObstacle;

    float prs_surround_tracker_accumulate_step(float total, float obj_radius, float dist2, float radius2,
                                               float min_obstacle);

    float prs_surround_tracker_density(float min_obstacle, float radius, const PrsSurroundObstacle* obstacles,
                                       size_t count);

    bool prs_surround_tracker_should_update(float dist2, float radius);

    void prs_add_friction(const PrsVec3* accel, const PrsVec3* friction, PrsVec3* out);

    float prs_advance_anim_texture_phase(float phase, float delta_t, float anim_speed);

    typedef struct PrsObjGridRect
    {
        int32_t x_min;
        int32_t x_max;
        int32_t z_min;
        int32_t z_max;
    } PrsObjGridRect;

    PrsObjGridRect prs_obj_radius_rectangle_moving(float o_pos_x, float o_pos_z, float n_pos_x, float n_pos_z,
                                                   float radius, float inv_obj_grid, int32_t obj_range);

    PrsObjGridRect prs_obj_radius_rectangle(float o_pos_x, float o_pos_z, float radius, float inv_obj_grid,
                                            int32_t obj_range);

#ifdef __cplusplus
} // extern "C"
#endif
