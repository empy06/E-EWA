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

    typedef struct PoseidonAspectSettings
    {
        float left_fov;
        float top_fov;
        float ui_top_left_x;
        float ui_top_left_y;
        float ui_bottom_right_x;
        float ui_bottom_right_y;
        float world_left;
        float world_top;
        float world_right;
        float world_bottom;
    } PoseidonAspectSettings;

    typedef struct PoseidonAspectPolicyInput
    {
        int32_t viewport_width;
        int32_t viewport_height;
        int32_t style;
        int32_t ultrawide_clamp;
    } PoseidonAspectPolicyInput;

    typedef struct PoseidonAspectPolicyResult
    {
        float viewport_ratio;
        float effective_ratio;
        PoseidonAspectSettings settings;
    } PoseidonAspectPolicyResult;

    typedef struct PoseidonAspectLiveControls
    {
        bool override_enabled;
        int32_t style;
        int32_t clamp;
        bool pillarbox;
        bool hud_clamp;
        bool manual_rect;
        float rect_l;
        float rect_t;
        float rect_r;
        float rect_b;
    } PoseidonAspectLiveControls;

    float prs_ui_aspect_sanitize_ratio(float ratio);
    float prs_ui_aspect_ratio_from_dimensions(int32_t width, int32_t height);
    float prs_ui_aspect_ratio_for_clamp(int32_t clamp);
    void prs_ui_aspect_apply_centered_ui_band(PoseidonAspectSettings* settings, float target_ratio,
                                              int32_t viewport_width, int32_t viewport_height);
    void prs_ui_aspect_suggest_dimensions(float ratio, int32_t* out_width, int32_t* out_height);
    PoseidonAspectSettings prs_ui_aspect_build_settings_for_ratio(float ratio);
    PoseidonAspectPolicyResult prs_ui_aspect_resolve_policy(const PoseidonAspectPolicyInput* input);
    PoseidonAspectSettings prs_ui_aspect_resolve_settings(int32_t preset, int32_t width, int32_t height,
                                                          float custom_ratio);
    int32_t prs_ui_aspect_infer_preset(const PoseidonAspectSettings* settings);
    bool prs_ui_aspect_matches_preset(float ratio, int32_t preset, float tolerance);
    float prs_ui_aspect_lateral_pillarbox_width(int32_t viewport_width, int32_t viewport_height);
    PoseidonAspectSettings prs_ui_aspect_resolve_live(const PoseidonAspectLiveControls* controls,
                                                      int32_t viewport_width, int32_t viewport_height);

    typedef struct PoseidonViewDistances
    {
        float view;
        float objects;
        float shadows;
    } PoseidonViewDistances;

    typedef struct PoseidonViewDistanceLimits
    {
        float min_view;
        float max_view;
        float min_object;
        float object_cap;
        float min_shadow;
        float shadow_cap;
        float object_ratio;
        float shadow_ratio;
    } PoseidonViewDistanceLimits;

    float prs_ui_view_distance_effective_view(float preferred_view, bool respect_mission, bool has_mission_view,
                                              float mission_view, const PoseidonViewDistanceLimits* limits);
    PoseidonViewDistances prs_ui_view_distance_derive(float view, const PoseidonViewDistanceLimits* limits);
    PoseidonViewDistances prs_ui_view_distance_resolve(float preferred_view, bool respect_mission,
                                                       bool has_mission_view, float mission_view,
                                                       const PoseidonViewDistanceLimits* limits);

    typedef struct PoseidonMouseConfigTuning
    {
        float sensitivity_x;
        float sensitivity_y;
        float base_scale;
        int32_t mouse_dpi;
        int32_t reference_dpi;
        float smoothing;
        float accel_exponent;
        float menu_cursor_scale;
        bool extended_range;
    } PoseidonMouseConfigTuning;

    float prs_ui_mouse_migrate_sensitivity(float legacy_sens, float legacy_base_scale, float new_base_scale);
    bool prs_ui_mouse_normalize(PoseidonMouseConfigTuning* cfg);

    typedef struct PoseidonGraphicsConfigFields
    {
        int32_t quality_preset;
        int32_t terrain_detail;
        int32_t object_lod;
        int32_t shadow_quality;
        int32_t particles_quality;
        int32_t vsync;
        int32_t fps_cap;
        float render_scale;
        int32_t msaa_samples;
        float brightness;
        float gamma;
    } PoseidonGraphicsConfigFields;

    int32_t prs_ui_graphics_fps_cap_for_refresh_rate(int32_t refresh_hz);
    bool prs_ui_graphics_migrate(int32_t* version, float* gamma, int32_t* fps_cap, int32_t refresh_hz);
    int32_t prs_ui_graphics_pick_preset_from_ram(int32_t ram_mb);
    void prs_ui_graphics_apply_preset_to_tiers(int32_t preset, int32_t* terrain_detail, int32_t* object_lod,
                                               int32_t* shadow_quality, int32_t* particles_quality);
    int32_t prs_ui_graphics_derive_preset_from_tiers(int32_t terrain_detail, int32_t object_lod, int32_t shadow_quality,
                                                     int32_t particles_quality);
    bool prs_ui_graphics_normalize(PoseidonGraphicsConfigFields* cfg);

    int32_t prs_ui_display_migrate_legacy_style(bool has_legacy_aspect_policy, int32_t legacy_preset);
    bool prs_ui_display_is_windowed_size(int32_t w, int32_t h);
    bool prs_ui_display_normalize_monitor_and_mode(int32_t* monitor, int32_t monitor_count, int32_t* window_mode);
    bool prs_ui_display_normalize_resolution(int32_t window_mode, int32_t* res_w, int32_t* res_h, const int32_t* widths,
                                             const int32_t* heights, size_t count);
    bool prs_ui_display_normalize_refresh_and_aspect(int32_t* refresh_rate, const int32_t* rates, size_t rate_count,
                                                     int32_t* display_style, int32_t* ultrawide_clamp);

    typedef struct PoseidonDisplayStartupOverrides
    {
        bool has_window_mode;
        int32_t window_mode;
        bool has_resolution_width;
        int32_t resolution_width;
        bool has_resolution_height;
        int32_t resolution_height;
    } PoseidonDisplayStartupOverrides;

    typedef struct PoseidonDisplayStartupOverrideRequest
    {
        bool window_flag_explicit;
        bool has_window_mode;
        int32_t window_mode;
        bool has_resolution_width;
        int32_t resolution_width;
        bool has_resolution_height;
        int32_t resolution_height;
        int32_t default_window_width;
        int32_t default_window_height;
    } PoseidonDisplayStartupOverrideRequest;

    PoseidonDisplayStartupOverrides
    prs_ui_display_build_startup_overrides(const PoseidonDisplayStartupOverrideRequest* request);
    bool prs_ui_display_apply_startup_overrides(int32_t* window_mode, int32_t* resolution_width,
                                                int32_t* resolution_height,
                                                const PoseidonDisplayStartupOverrides* overrides);

    float prs_ui_game_settings_clamp_preferred_view_distance(float distance);

    bool prs_ui_controls_is_kbm_code(int32_t packed_code, int32_t device_mask, int32_t device_keyboard,
                                     int32_t device_mouse);
    size_t prs_ui_controls_normalize_modifier_list(int32_t* mods, size_t current_len, size_t target_len, size_t cap);
    bool prs_ui_controls_has_any_modifier(const int32_t* mods, size_t len);
    const char* prs_ui_context_controls_prefix(int32_t ctx);
    bool prs_ui_context_controls_should_seed_defaults(int32_t version);

    float prs_ui_graphics_terrain_grid_for_tier(int32_t tier);
    float prs_ui_graphics_object_lod_tier_to_bias(int32_t tier);
    int32_t prs_ui_graphics_vsync_to_interval(int32_t mode);

    bool prs_ui_autocomplete_is_part_of_word(uint8_t byte);
    bool prs_ui_autocomplete_word_filter(uint8_t first_byte);
    size_t prs_ui_autocomplete_typed_word_start(const char* bytes, size_t len, int32_t caret);

    int32_t prs_count_printf_conversions(const char* format, size_t len);
    bool prs_format_starts_with_placeholder(const char* format, size_t len);
    size_t prs_get_directory_path_len(const char* filename, size_t len);
    uint8_t prs_trailing_slash_byte(const char* path, size_t len);
    bool prs_is_stringtable_token_char(uint8_t ch);
    size_t prs_format_group_unit_label(char* output, size_t output_size, int32_t id, int32_t leader,
                                       bool show_debug_leader_suffix);

    int32_t prs_ui_parse_codepage(const char* s, size_t len, int32_t fallback);
    size_t prs_ui_ensure_trailing_slash(const char* root, size_t root_len, char* out, size_t out_cap);
    bool prs_ui_is_mission_relative_asset_path(const char* rel_path, size_t len);
    size_t prs_ui_normalize_mission_relative_path(const char* path, size_t path_len, char* out, size_t out_cap);

    bool prs_ui_is_supported_language_alias_match(const char* language, size_t language_len, const char* alias,
                                                  size_t alias_len);
    bool prs_ui_is_posix_locale_alias_match(const char* loc, size_t loc_len, const char* alias, size_t alias_len);

#ifdef __cplusplus
} // extern "C"
#endif
