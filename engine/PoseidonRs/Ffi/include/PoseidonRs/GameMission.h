#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct PrsTitleEffectTimed
    {
        float speed;
        float time_to_live;
        float fade_in_time;
        float fade_in_total;
        float fade_out_time;
        float fade_out_total;
        float alpha;
    } PrsTitleEffectTimed;

    typedef struct PrsByteSpan
    {
        size_t start;
        size_t end;
    } PrsByteSpan;

    float prs_oper_heuristic(float dx, float dz);
    int32_t prs_calc_direction(const float dir[3]);
    float prs_aso_heuristic(int32_t xs, int32_t zs, int32_t dir, int32_t xe, int32_t ze, float coef,
                            float turn_cost_1);

    void prs_title_effect_timed_init(PrsTitleEffectTimed* out);
    void prs_title_effect_timed_set_times(PrsTitleEffectTimed* eff, float fade_in, float live, float fade_out);
    void prs_title_effect_timed_simulate(PrsTitleEffectTimed* eff, float delta_t);
    bool prs_title_effect_timed_is_terminated(const PrsTitleEffectTimed* eff);
    void prs_title_effect_timed_terminate(PrsTitleEffectTimed* eff);
    void prs_title_effect_timed_prolong(PrsTitleEffectTimed* eff, float time);

    void prs_subtitle_shadow_offset(int32_t width_2d, int32_t height_2d, float* out_x, float* out_y);

    size_t prs_split_title_lines(const uint8_t* data, size_t len, PrsByteSpan* out_spans, size_t out_cap);

    uint8_t prs_endings_from_sensor_flags(bool has_loose, const bool has_end[6]);

#ifdef __cplusplus
} // extern "C"
#endif
