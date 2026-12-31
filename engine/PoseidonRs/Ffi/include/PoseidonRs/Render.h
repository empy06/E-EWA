#pragma once

/* C interface of poseidon-render. Keep in step with engine/PoseidonRs/Ffi/src/render. */

#include <PoseidonRs/PoseidonRs.h>

#ifdef __cplusplus
extern "C"
{
#endif

    /* Shadow maps. These structures are those of the same meaning in Poseidon::shadow. */

    typedef struct prs_vec3
    {
        float x, y, z;
    } prs_vec3;

    /* Column by column. */
    typedef struct prs_mat4
    {
        float m[16];
    } prs_mat4;

    typedef struct prs_ortho_fit
    {
        prs_mat4 proj;
        prs_vec3 min, max;
    } prs_ortho_fit;

    typedef struct prs_shadow_bias_t
    {
        float depth, normal_offset;
    } prs_shadow_bias_t;

    typedef struct prs_tri
    {
        prs_vec3 a, b, c;
    } prs_tri;

    typedef struct prs_cascade_params
    {
        prs_vec3 camera_position, camera_forward, camera_right, camera_up;
        float tan_half_x, tan_half_y;
        float near_distance, far_distance;
        prs_vec3 sun_dir;
        int32_t count;
        float distance_coef, split_coef;
        int32_t resolution;
        float z_pad;
        int32_t omni_count;
        float omni_coef[4];
    } prs_cascade_params;

    typedef struct prs_cascade_set
    {
        int32_t count, omni_count;
        prs_mat4 cam_rel_vp[4];
        float split_view_dist[4];
        float omni_radius[4];
    } prs_cascade_set;

    prs_mat4 prs_shadow_light_view(prs_vec3 sun_dir, prs_vec3 up);
    prs_ortho_fit prs_shadow_fit_ortho(const prs_mat4* light_view, const prs_vec3* points, int32_t count);
    prs_ortho_fit prs_shadow_snap(const prs_ortho_fit* fit, int32_t resolution);
    prs_shadow_bias_t prs_shadow_bias(prs_vec3 normal, prs_vec3 light_dir, float texel_world_size);
    float prs_shadow_sample(const float* depth, size_t depth_size, int32_t width, int32_t height,
                            const prs_mat4* light_vp, prs_vec3 p, float depth_bias, int32_t pcf_radius);
    /* Draws triangles into a map of resolution squared numbers. */
    void prs_shadow_raster(const prs_tri* tris, int32_t count, const prs_mat4* light_vp, int32_t resolution,
                           float* depth);
    /* BuildShadowCascadesTiered or BuildShadowCascades. */
    prs_cascade_set prs_shadow_cascades(const prs_cascade_params* params, bool tiered);

    /* Render passes. A descriptor is a Poseidon::render::RenderPassDescriptor: 16 fields of one byte. spec holds
       all flags of a LegacySpec. */

    void prs_render_pass_build(uint32_t spec, bool is_in_3d_pass, bool is_multitexturing, uint8_t shadow_alpha_ref,
                               uint8_t pass_kind_hint, uint8_t descriptor[16]);
    /* The first contradiction, or null. The text is never freed. */
    const char* prs_render_pass_validate(const uint8_t descriptor[16]);

    /* Frames. Draws are of the type Poseidon::render::frame::Draw or SceneDraw, which have the same layout, and the
       camera is a Poseidon::render::frame::CameraView. */

    typedef struct
    {
        const void* data;
        size_t count;
    } prs_draws;

    typedef struct
    {
        uint8_t kind; /* a FramePassKind */
        bool clear;
        prs_draws draws;
    } prs_frame_pass;

    typedef struct
    {
        bool shadows_enabled, in_first_person_view, hud_enabled;
        uint32_t current_debug_error_count, last_observed_debug_error_count;
        prs_draws shadow, sky, world_opaque, world_cutout, surface_overlay, water, world_transparent, cockpit, hud;
    } prs_frame_scene;

    typedef struct
    {
        uint32_t new_debug_errors;
        uint32_t pass_count;
        prs_frame_pass passes[9]; /* with draws of the scene */
    } prs_frame_plan;

    typedef struct
    {
        float camera[42];
        uint32_t new_debug_errors;
        const char* last_debug_message;
        size_t last_debug_message_size;
        const prs_frame_pass* passes;
        size_t pass_count;
    } prs_frame;

    /* Called for every rule that is broken. The rule is never freed; the text is only valid during the call. */
    typedef void (*prs_frame_report)(void* context, const char* rule, const char* detail, size_t detail_size);

    prs_frame_plan prs_frame_build(const prs_frame_scene* scene);
    void prs_frame_validate(const prs_frame* frame, prs_frame_report report, void* context);
    void prs_frame_detect_black(bool had_3d_content, const uint8_t center_pixel[3], int32_t threshold,
                                prs_frame_report report, void* context);
    void prs_frame_detect_missing_meshes(uint32_t draws, uint32_t without_mesh, prs_frame_report report, void* context);
    /* The viewports are x, y, width and height. */
    void prs_frame_detect_viewport_mismatch(const int32_t expected[4], const int32_t live[4], int32_t tolerance,
                                            prs_frame_report report, void* context);
    void prs_frame_detect_bind_divergence(int32_t unit, uint32_t cached, uint32_t live, prs_frame_report report,
                                          void* context);

    /* Matrices and the window. */

    /* matrix holds the axes x, y and z and the position; the result is a Poseidon::GfxMatrix. */
    void prs_matrix_projection(const float matrix[12], float z_bias, bool w_buffer, float result[16]);

    typedef struct
    {
        int32_t mode, width, height, x, y, refresh; /* as in Poseidon::WindowPlacement */
    } prs_window_placement;

    /* The sizes are width, height and refresh rate. */
    prs_window_placement prs_window_place(const char* mode, size_t mode_size, const int32_t wanted[3],
                                          const int32_t desktop[3]);

    /* Pictures and text (G4). */

    /* Pictures. Formats are those of Poseidon::PixelFormat; what is not one of them counts as unknown. */

    /* A Poseidon::ImageContainer, by the extension of the path. */
    uint8_t prs_image_container(const char* path, size_t size);
    size_t prs_image_data_size(int32_t width, int32_t height, uint8_t format);
    /* target must have room for prs_image_data_size of its format. False if there is no such conversion or source is
       too short; target is then left as it is. */
    bool prs_image_convert(const uint8_t* source, size_t source_size, int32_t width, int32_t height, uint8_t from,
                           uint8_t to, uint8_t* target);
    /* A BMP file of a picture with three bytes per pixel. top_down is whether it starts with the highest row. */
    void prs_bmp_write(int32_t width, int32_t height, const uint8_t* rgb, bool top_down, prs_write_fn write,
                       void* context);
    /* 1 to write only a PNG file of this name, 2 for only a BMP file, 0 for both with their extensions added. */
    uint8_t prs_screenshot_files(const char* path, size_t size);

    typedef struct
    {
        int32_t width, height;
        const uint8_t* data;
        size_t size;
    } prs_dds_level;

    /* Reply: format, width and height, then for each level width, height and data. */
    void prs_dds_read(const uint8_t* data, size_t size, prs_write_fn write, void* context);
    void prs_dds_from_paa(const uint8_t* data, size_t size, bool is_paa, prs_write_fn write, void* context);
    /* Writes nothing for a picture that is not valid. */
    void prs_dds_write(uint8_t format, int32_t width, int32_t height, const prs_dds_level* levels, size_t level_count,
                       prs_write_fn write, void* context);

#ifdef __cplusplus
}
#endif
