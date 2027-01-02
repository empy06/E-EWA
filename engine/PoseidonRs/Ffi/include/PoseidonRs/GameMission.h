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
    float prs_aso_heuristic(int32_t xs, int32_t zs, int32_t dir, int32_t xe, int32_t ze, float coef, float turn_cost_1);

    void prs_title_effect_timed_init(PrsTitleEffectTimed* out);
    void prs_title_effect_timed_set_times(PrsTitleEffectTimed* eff, float fade_in, float live, float fade_out);
    void prs_title_effect_timed_simulate(PrsTitleEffectTimed* eff, float delta_t);
    bool prs_title_effect_timed_is_terminated(const PrsTitleEffectTimed* eff);
    void prs_title_effect_timed_terminate(PrsTitleEffectTimed* eff);
    void prs_title_effect_timed_prolong(PrsTitleEffectTimed* eff, float time);

    void prs_subtitle_shadow_offset(int32_t width_2d, int32_t height_2d, float* out_x, float* out_y);

    size_t prs_split_title_lines(const uint8_t* data, size_t len, PrsByteSpan* out_spans, size_t out_cap);

    uint8_t prs_endings_from_sensor_flags(bool has_loose, const bool has_end[6]);

    typedef struct PrsOperDoor
    {
        int32_t x;
        int32_t z;
        size_t house_id;
        int32_t exit;
    } PrsOperDoor;

    typedef struct PrsOperPathStep
    {
        size_t house_id;
        int32_t from;
    } PrsOperPathStep;

    int32_t prs_oper_find_door(const PrsOperDoor* doors, size_t count, int32_t x, int32_t z);
    int32_t prs_oper_find_door_house(const PrsOperDoor* doors, size_t count, int32_t x, int32_t z, size_t house_id);
    bool prs_oper_find_door_pair(const PrsOperDoor* doors, size_t count, int32_t xs, int32_t zs, int32_t xe, int32_t ze,
                                 int32_t* out_d1, int32_t* out_d2);
    size_t prs_oper_collapse_path_steps(PrsOperPathStep* steps, size_t count);
    size_t prs_oper_collapse_path_steps_indexed(PrsOperPathStep* steps, size_t count, size_t* out_kept_indices);

    bool prs_ends_with_ignore_case(const uint8_t* value, size_t value_len, const uint8_t* suffix, size_t suffix_len);
    size_t prs_strip_suffix_len(size_t value_len, size_t suffix_len);
    const char* prs_mission_template_root(bool multiplayer);
    size_t prs_mission_template_base_path(bool multiplayer, const uint8_t* templ, size_t templ_len,
                                          const uint8_t* world, size_t world_len, uint8_t* out_buf, size_t out_cap);

    typedef struct PrsMissionSelectionSpans
    {
        PrsByteSpan parent_dir;
        PrsByteSpan mission_name;
        PrsByteSpan world_name;
    } PrsMissionSelectionSpans;

    bool prs_describe_mission_file(const uint8_t* path, size_t len, PrsMissionSelectionSpans* out);

    int32_t prs_von_chat_channel_to_chat_channel(int32_t channel);
    int32_t prs_chat_browse_up(int32_t offset, int32_t size);
    int32_t prs_chat_browse_down(int32_t offset);

    int32_t prs_aso_turn_dir_delta(int32_t dir_from, int32_t dir_to);
    float prs_aso_step_cost(int32_t dx, int32_t dz, float c_from, float c_to, float c_mid1, float c_mid2,
                            float turn_cost);
    float prs_aso_door_step_cost(int32_t dx, int32_t dz, float coef, float oper_item_grid, float min_cost);

    typedef struct PrsAsoDoor
    {
        uint64_t house_id;
        int32_t x;
        int32_t z;
    } PrsAsoDoor;

    typedef struct PrsAsoIterField
    {
        int32_t x;
        int32_t z;
        int32_t dir;
        bool is_door;
    } PrsAsoIterField;

    typedef struct PrsAsoIteratorState
    {
        int32_t x;
        int32_t z;
        int32_t index;
        int32_t door_from;
        int32_t door_to;
        bool has_map;
    } PrsAsoIteratorState;

    void prs_aso_iterator_init(int32_t x, int32_t z, const PrsAsoDoor* doors, size_t door_count, bool has_map,
                               PrsAsoIteratorState* out_state);
    bool prs_aso_iterator_valid(const PrsAsoIteratorState* state);
    void prs_aso_iterator_advance(PrsAsoIteratorState* state, const PrsAsoDoor* doors, size_t door_count);
    void prs_aso_iterator_current(const PrsAsoIteratorState* state, const PrsAsoDoor* doors, size_t door_count,
                                  PrsAsoIterField* out_field);

    typedef float (*PrsFieldCostCallback)(void* ctx, int32_t x, int32_t z);
    float prs_oper_map_get_cost(int32_t xf, int32_t zf, int32_t dir, void* ctx, PrsFieldCostCallback field_cost);
    bool prs_oper_map_is_intersection(int32_t xs, int32_t zs, int32_t xe, int32_t ze, float get_unaccessible, void* ctx,
                                      PrsFieldCostCallback field_cost, float* out_cost, float* out_cost_per_item);

    typedef struct PrsOperMapFieldCell
    {
        int32_t x0;
        int32_t z0;
        int32_t x1;
        int32_t z1;
    } PrsOperMapFieldCell;

    bool prs_oper_map_field_cell(int32_t x, int32_t z, int32_t oper_item_range, int32_t land_range,
                                 PrsOperMapFieldCell* out);
    bool prs_oper_map_find_nearest_empty_nmax(int32_t x, int32_t z, int32_t xbase, int32_t zbase, int32_t xsize,
                                              int32_t zsize, int32_t* out_nmax);
    int32_t prs_oper_map_clamp_nmax_for_house_dist(int32_t n_max, float nearest_dist2, float inv_oper_item_grid);

    typedef struct PrsOperFieldRasterizeBounds
    {
        float x_min;
        float x_max;
        float z_min;
        float z_max;
        int32_t jz_min;
    } PrsOperFieldRasterizeBounds;

    bool prs_oper_field_rasterize_bounds(const float corners_xz[4][2], int32_t field_x, int32_t field_z,
                                         int32_t oper_item_range, PrsOperFieldRasterizeBounds* out);

    size_t prs_oper_result_path_next_index(const int32_t* xs, const int32_t* zs, const uint8_t* in_house, size_t count,
                                           size_t last_index);

    typedef void (*PrsHighCostCallback)(void* ctx, size_t index);
    size_t prs_oper_result_path_clamp_costs(const float* positions, float* costs, size_t count, float min_cost_per_m,
                                            void* ctx, PrsHighCostCallback on_high_cost);

    typedef struct PrsOperMapCellRange
    {
        int32_t x_min;
        int32_t z_min;
        int32_t x_max;
        int32_t z_max;
    } PrsOperMapCellRange;

    bool prs_oper_map_clamp_create_range(int32_t x_min, int32_t z_min, int32_t x_max, int32_t z_max, int32_t land_range,
                                         PrsOperMapCellRange* out);
    bool prs_oper_item_less(float a_cost, float a_heur, float b_cost, float b_heur);
    bool prs_oper_item_less_or_equal(float a_cost, float a_heur, float b_cost, float b_heur);
    void prs_oper_field_sample_center(int32_t field_x, int32_t field_z, int32_t ix, int32_t iz, float land_grid,
                                      float oper_item_grid, float* out_xt, float* out_zt);
    int32_t prs_oper_field_classify_water(float yt);

#ifdef __cplusplus
} // extern "C"
#endif
