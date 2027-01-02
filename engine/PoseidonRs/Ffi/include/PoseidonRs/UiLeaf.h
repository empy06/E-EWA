#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct PoseidonMainMenuControlRect
    {
        float x;
        float y;
        float w;
        float h;
        bool visible;
    } PoseidonMainMenuControlRect;

    typedef struct PoseidonMainMenuModsPlacement
    {
        float x;
        float y;
        float w;
        float h;
        bool right_align;
    } PoseidonMainMenuModsPlacement;

    typedef struct PoseidonPresentationRect
    {
        float x;
        float y;
        float w;
        float h;
    } PoseidonPresentationRect;

    PoseidonMainMenuModsPlacement
    prs_ui_calculate_main_menu_mods_placement(const PoseidonMainMenuControlRect* quit,
                                              const PoseidonMainMenuControlRect* foreground, size_t foreground_count);

    PoseidonPresentationRect prs_ui_logical_2d_rect(float top_left_x, float top_left_y, float bottom_right_x,
                                                    float bottom_right_y);
    PoseidonPresentationRect prs_ui_center_ratio_rect(float target_ratio, int32_t viewport_width,
                                                      int32_t viewport_height);
    PoseidonPresentationRect prs_ui_resolve_rect(int32_t kind, int32_t viewport_width, int32_t viewport_height,
                                                 float top_left_x, float top_left_y, float bottom_right_x,
                                                 float bottom_right_y);
    const char* prs_ui_rect_kind_name(int32_t kind);
    bool prs_ui_parse_rect_kind(const char* name, int32_t* out_kind);

    PoseidonPresentationRect prs_ui_progress_fill_rect(float track_x, float track_y, float track_w, float track_h,
                                                       float fraction01);
    int32_t prs_ui_progress_percent(float fraction01);
    void prs_ui_advance_meter_bar(float target01, float* level, float* peak);
    void prs_ui_meter_bar_geom(float track_x, float track_w, float peak_w, float level01, float peak01,
                               float* out_fill_w, float* out_peak_x);

#ifdef __cplusplus
} // extern "C"
#endif
