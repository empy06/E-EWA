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

    typedef float (*PoseidonWrapMeasureFn)(const char* text, size_t len, void* user_data);
    typedef void (*PoseidonWrapPushBreakFn)(int32_t offset, void* user_data);

    int32_t prs_ui_utf8_codepoint_bytes(const char* text, size_t len);
    bool prs_ui_is_wrap_whitespace(const char* text, int32_t byte_count);
    void prs_ui_compute_wrap_breaks(const char* text, size_t len, float line_width, PoseidonWrapMeasureFn measure,
                                    PoseidonWrapPushBreakFn push_break, void* user_data);

    int32_t prs_ui_slot_for_control_idc(int32_t idc);
    bool prs_ui_can_row_receive_focus(int32_t kind);
    bool prs_ui_can_row_adjust_value(int32_t kind, bool disabled);
    bool prs_ui_can_row_invoke_action(int32_t kind, bool disabled);
    bool prs_ui_can_row_open_binding(int32_t kind, bool disabled);
    int32_t prs_ui_utf8_length(const char* s);
    int32_t prs_ui_marquee_offset(uint32_t elapsed_ms, int32_t val_len, int32_t inner_chars);
    size_t prs_ui_format_truncated(const char* val, int32_t inner_chars, char* out, size_t outsz);
    size_t prs_ui_format_marquee(const char* val, int32_t offset, int32_t inner_chars, char* out, size_t outsz);
    size_t prs_ui_format_cell(const char* val, int32_t inner_chars, bool marquee, uint32_t elapsed_ms, char* out,
                              size_t outsz);

    bool prs_ui_is_gamepad_code(int32_t packed_code);
    bool prs_ui_normalize_gamepad_config(float* deadzone_stick, float* deadzone_trigger, float* look_sensitivity);
    bool prs_ui_normalize_audio_volumes(int32_t* music, int32_t* effects, int32_t* speech);

#ifdef __cplusplus
} // extern "C"
#endif
