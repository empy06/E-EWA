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

    /* Vertices and polygons. The arrays are those of the C++ classes; what is not needed or empty may be null. */

    typedef struct
    {
        float u, v;
    } prs_uv;

    /* A Poseidon::Plane. */
    typedef struct
    {
        prs_vec3 normal;
        float d;
    } prs_plane;

    /* A Poseidon::Matrix4: the axes x, y and z and the position. */
    typedef struct
    {
        prs_vec3 axes[3];
        prs_vec3 position;
    } prs_transform;

    /* A Poseidon::VertexTable. */
    typedef struct
    {
        const prs_vec3* positions;
        const prs_vec3* normals;
        const uint32_t* flags;
        const prs_uv* uvs;
        int32_t count;
    } prs_vertices;

    typedef struct
    {
        prs_vec3 position, normal;
        uint32_t flags;
        prs_uv uv;
    } prs_vertex;

    /* The flags that any and that all vertices have, without those for clipping. */
    void prs_vertices_hints(const uint32_t* flags, int32_t count, uint32_t* any, uint32_t* all);
    /* The smallest and the largest coordinates. */
    void prs_vertices_min_max(const prs_vec3* points, int32_t count, prs_vec3 result[2]);
    float prs_vertices_radius(const prs_vec3* points, int32_t count, prs_vec3 center);
    /* The first vertex that is almost the same, or -1. With points, which has the point of every vertex, only one
       that belongs to point. */
    int32_t prs_vertices_find(const prs_vertices* vertices, const prs_vertex* vertex, const int16_t* points,
                              int32_t point_count, int32_t point, float position_precision, float normal_precision);
    /* The first candidate with the same flags and almost the same texture coordinates, or -1. */
    int32_t prs_vertices_find_candidate(const prs_vertices* vertices, const int32_t* candidates,
                                        int32_t candidate_count, prs_uv uv, uint32_t flags);

    typedef struct
    {
        const int16_t* corners;
        int32_t count;
        const prs_vec3* points;
        int32_t point_count;
    } prs_polygon;

    typedef struct
    {
        float y, dx, dz;
    } prs_height;

    prs_vec3 prs_polygon_normal(const prs_polygon* polygon); /* not normalized */
    prs_plane prs_polygon_plane(const prs_polygon* polygon);
    float prs_polygon_plane_distance(const prs_polygon* polygon, prs_vec3 normal);
    float prs_polygon_double_area(const prs_polygon* polygon);
    float prs_polygon_area(const prs_polygon* polygon);
    float prs_polygon_area_from_top(const prs_polygon* polygon);
    float prs_polygon_double_uv_area(const prs_uv* corners, int32_t count);
    bool prs_polygon_is_back(prs_vec3 a, prs_vec3 b, prs_vec3 c);
    bool prs_polygon_is_inside(const prs_polygon* polygon, prs_vec3 position);
    /* Leaves the result alone if it returns false. */
    bool prs_polygon_height(const prs_polygon* polygon, prs_vec3 normal, prs_vec3 position, prs_height* result);
    float prs_polygon_distance2(const prs_polygon* polygon, prs_vec3 position);
    /* Returns false if there is no animation. */
    bool prs_animation_frame(float phase, int32_t count, int32_t* frame);

    typedef struct
    {
        float near_distance, far_distance;
        prs_plane user;
        bool has_user;
    } prs_frustum;

    /* A Poseidon::TLVertex. */
    typedef struct
    {
        prs_vec3 position;
        float rhw;
        uint32_t color, specular;
        prs_uv t0, t1;
    } prs_screen_vertex;

    /* A Poseidon::TLVertexTable. */
    typedef struct
    {
        const prs_vec3* points;
        const prs_screen_vertex* vertices;
        int32_t count;
    } prs_table;

    /* Corners of a polygon and the flags of their vertices. */
    typedef struct
    {
        const int16_t* corners;
        const uint32_t* flags;
        int32_t count;
    } prs_corners;

    typedef struct
    {
        int32_t count;
        int16_t corners[192];
    } prs_new_polygon;

    typedef struct
    {
        prs_vec3 point;
        uint32_t flags;
        uint32_t color, specular;
        prs_uv t0, t1;
    } prs_new_vertex;

    /* Called for every vertex that has to be appended to the table. Rust has finished reading the table then. */
    typedef void (*prs_add_vertex)(void* context, const prs_new_vertex* vertex);

    /* Cuts at the planes that are set, by the flags of the vertices or by their positions. Returns false, without a
       result, if there is nothing to do. */
    bool prs_polygon_clip(const prs_table* table, const prs_corners* corners, const prs_frustum* frustum,
                          uint32_t planes, bool by_position, prs_add_vertex add, void* context,
                          prs_new_polygon* result);
    void prs_polygon_split(const prs_table* table, const prs_corners* corners, const prs_plane* plane,
                           prs_add_vertex add, void* context, prs_new_polygon* inside, prs_new_polygon* outside);
    /* Moves corners to the ground, whose height surface knows. */
    void prs_polygon_fit(const prs_corners* corners, prs_vec3* points, int32_t point_count,
                         const prs_transform* to_world, const prs_transform* to_view, float y,
                         float (*surface)(const void* context, float x, float z), const void* context);

    /* A new vertex between two others. */
    typedef struct
    {
        int32_t from, to;
        float t;
        prs_vec3 position, normal;
        uint32_t flags;
        prs_uv uv;
    } prs_cut;

    /* A corner of -1 is the first cut, one of -2 the second, and so on. */
    typedef struct
    {
        prs_new_polygon inside, outside;
        int32_t cut_count;
        prs_cut cuts[192];
    } prs_parts;

    void prs_shape_split(const int16_t* corners, int32_t count, const prs_vertices* vertices,
                         const prs_transform* to_world, const prs_plane* plane, prs_parts* result);
    /* Cuts where line[0] * u + line[1] * v + line[2] is 0. */
    void prs_shape_split_uv(const int16_t* corners, int32_t count, const prs_vertices* vertices, const float line[3],
                            prs_parts* result);

    /* The face on the other side of each edge or -1, for the corner where the edge ends. Points are those of all
       corners, face by face, and ends where each face ends. Returns how often a point had too many faces. */
    uint32_t prs_faces_neighbours(const int32_t* ends, int32_t face_count, const int16_t* points, int32_t corner_count,
                                  int32_t point_count, int16_t* result);
    /* Replaces numbers of faces by their positions in component, or -1. */
    void prs_faces_in_component(const int16_t* component, int32_t component_count, int16_t* faces, int32_t count);

    /* Light, and whole tables of vertices. */

    typedef struct
    {
        float r, g, b, a;
    } prs_color;

    typedef struct
    {
        prs_vec3 direction, shadow_direction, moon_direction, moon_up;
        prs_vec3 stars[3]; /* aside, up, direction */
        prs_color full, ambient, color, object, halo, moon_object, moon_halo, sky, sky_around;
        float moon_phase, night, stars_visible;
    } prs_sun;

    /* Times are parts of a year and of a day. */
    void prs_sun_new(float latitude, float time_in_year, float time_of_day, prs_sun* result);

    typedef struct
    {
        prs_color emissive, ambient, diffuse, specular, forced_diffuse;
        uint32_t flags;
        int32_t specular_power;
    } prs_material;

    typedef struct
    {
        prs_color emissive, ambient, diffuse, forced_diffuse, specular;
        float specular_power;
    } prs_texture_material;

    void prs_material_of_kind(prs_color color, int32_t kind, prs_material* result);
    bool prs_material_is_like(const prs_material* a, const prs_material* b);
    prs_material prs_material_combine(const prs_texture_material* texture, const prs_material* material, prs_color eye);

    typedef struct
    {
        prs_vec3 position, direction;
        prs_color diffuse, ambient;
        float start;
        bool is_reflector;
    } prs_lamp;

    float prs_lamp_flare(const prs_lamp* lamp, prs_vec3 camera, prs_vec3 direction);
    /* The light at a point. The lamp is in the space of the model, with the colours of the material. */
    prs_color prs_lamp_light(const prs_lamp* lamp, prs_vec3 position, prs_vec3 normal);

    /* The colours and t0 of all vertices are set. The points are as the camera sees them; the source has the mesh and
       the flags of the vertices. */
    typedef struct
    {
        prs_screen_vertex* vertices;
        const prs_vec3* points;
        int32_t count;
        prs_vertices source;
        float inv_scale[2];
    } prs_lit_table;

    /* The constant is negative if fog depends on the distance, whose square at gets. */
    typedef struct
    {
        float constant;
        int32_t (*at)(const void* context, float distance2);
        const void* context;
    } prs_fog;

    typedef struct
    {
        prs_vec3 direction;
        prs_color diffuse, ambient;
    } prs_sun_light;

    typedef struct
    {
        prs_sun_light sun;
        float night;
        const prs_lamp* lamps;
        int32_t lamp_count;
    } prs_lighting;

    typedef struct
    {
        int32_t width, height;
        float zoom;
    } prs_screen;

    /* alpha counts for coloured draws. */
    void prs_light_material(const prs_lit_table* table, const prs_lighting* lighting, const prs_fog* fog,
                            const prs_material* material, const prs_transform* world_to_model, float alpha);
    /* Sets t1, too. The palette has 256 colours. */
    void prs_light_ground(const prs_lit_table* table, const prs_lighting* lighting, const prs_fog* fog,
                          const uint32_t* palette, prs_color eye, uint32_t spec);
    void prs_light_sky(const prs_lit_table* table, prs_vec3 sun_direction, prs_color around, prs_color sky,
                       prs_color eye);
    /* clear is how much of the sky the clouds let through, visible how much daylight does. */
    void prs_light_stars(const prs_lit_table* table, prs_vec3 sun_direction, const prs_transform* world_to_model,
                         float clear, float visible, const prs_screen* screen, prs_color eye);
    /* The alpha of the colour is the width. */
    void prs_light_lines(const prs_lit_table* table, const prs_screen* screen, prs_color color, prs_color eye);
    void prs_light_clouds(const prs_lit_table* table, const prs_sun_light* sun, const prs_fog* fog, float brightness,
                          float alpha, prs_color eye, uint32_t spec);
    void prs_light_shadow(const prs_lit_table* table, const prs_fog* fog, int32_t darkness);
    void prs_light_beams(const prs_lit_table* table, const prs_fog* fog, float night, prs_color color);
    /* The sun, its halo, the moon and its halo. clear may be null. Returns how many vertices belong to none. */
    int32_t prs_light_sky_objects(const prs_lit_table* table, const prs_color objects[4], const float* clear,
                                  prs_color eye);

    void prs_transform_points(prs_vec3* points, const prs_vec3* source, int32_t count, const prs_transform* to_view);
    /* any and all are the hints that at least one vertex and all of them have. */
    void prs_transform_decals(prs_vec3* points, const prs_vec3* source, int32_t count, const uint32_t* flags,
                              int32_t flag_count, uint32_t any, uint32_t all, const prs_transform* to_view,
                              const prs_transform* camera_scale);
    /* Leaves only planes of the mask in the flags that a point is outside of. Returns those of any point. */
    uint32_t prs_check_clipping(const prs_vec3* points, int32_t point_count, uint32_t* flags, int32_t flag_count,
                                const prs_frustum* frustum, uint32_t mask, uint32_t* all);

    typedef struct
    {
        float min_x, max_x, min_y, max_y;
    } prs_screen_limits;

    prs_transform prs_bias_projection(const prs_transform* projection, float add, float factor);
    /* With flags, which may be null, vertices out of view are left as they are. */
    void prs_project_points(prs_screen_vertex* vertices, const prs_vec3* points, const uint32_t* flags, int32_t count,
                            const prs_transform* projection, const prs_screen_limits* limits);

    typedef struct
    {
        int32_t width, height, levels, limit;
        bool is_transparent;
    } prs_texture_size;

    /* Where a texture is seen; the scale is that of the projection and the zoom. */
    typedef struct
    {
        float distance2, area, scale[2];
    } prs_appearance;

    typedef struct
    {
        float drop, drop_always;
        int32_t drop_levels, cockpit_limit;
    } prs_detail_settings;

    /* Returns the level to use; top gets the most detailed one that may be loaded. */
    int32_t prs_texture_levels(const prs_texture_size* texture, const prs_appearance* seen,
                               const prs_detail_settings* settings, uint32_t spec, int32_t* top);

#ifdef __cplusplus
}
#endif
