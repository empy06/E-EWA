#pragma once

#include <PoseidonRs/WorldSim.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct PrsRecoilItem
    {
        float time;
        PrsMat4 mat;
    } PrsRecoilItem;

    typedef struct PrsRecoilFFRamp
    {
        float start_time;
        float duration;
        float beg_amplitude;
        float end_amplitude;
    } PrsRecoilFFRamp;

    void prs_recoil_make_item(bool has_prev, float prev_time, float time, float offset, float angle,
                              PrsRecoilItem* out);

    void prs_recoil_apply(const PrsRecoilItem* items, size_t count, float time, PrsMat4* mat, float factor);

    float prs_recoil_get_rot_x(const PrsRecoilItem* items, size_t count, float time);

    void prs_recoil_get_ff_edge(const PrsRecoilItem* items, size_t count, int32_t index, float* out_time,
                                float* out_amplitude);

    bool prs_recoil_get_ff_ramp(const PrsRecoilItem* items, size_t count, int32_t index, PrsRecoilFFRamp* out_ramp);

    bool prs_recoil_get_terminated(const PrsRecoilItem* items, size_t count, float time);

    float prs_calc_damage(float distance2, float val_range2);

    float prs_calc_direct_damage_range(float val);

    float prs_calc_direct_avg_damage(float val, float val_range, float obj_radius);

    float prs_calc_indirect_avg_damage(float val, float val_range, float obj_radius, float dist2_to_center);

    float prs_damage_regions_repair(float total_damage, float amount);

    int32_t prs_select_random_sound_index(const float* probs, size_t count, float probab);

    bool prs_damage_has_geometry(bool is_destroyed, int32_t destr_type);

    /* Returns 0 = ignore, 1 = set, 2 = clear. */
    int32_t prs_damage_set_total_action(float current, float val);

#ifdef __cplusplus
} // extern "C"
#endif
