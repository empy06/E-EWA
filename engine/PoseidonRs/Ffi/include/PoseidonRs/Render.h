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

    /* Shapes. Textures are passed on as they are; null is none. */

    /* A Poseidon::FaceArray. The sizes are in bytes: of all faces, from the start of a face to its first corner, and
       of a face without its corners. */
    typedef struct
    {
        void* data;
        int32_t size;
        int32_t corners, face_size;
    } prs_faces;

    typedef prs_color (*prs_texture_color)(const void* texture);
    /* Coordinates on the texture itself, for those on the picture that it is part of. */
    typedef prs_uv (*prs_texture_logical)(const void* texture, prs_uv uv);

    /* The packed average colours, by the area of the faces and by the area as seen from above. */
    void prs_faces_colors(const prs_faces* faces, const prs_vec3* points, int32_t point_count,
                          prs_texture_color color_of, uint32_t result[2]);
    /* Returns true if a face has a texture that is not among the textures. */
    bool prs_faces_clamp(const prs_faces* faces, const void* const* textures, int32_t texture_count, const prs_uv* uvs,
                         int32_t uv_count, prs_texture_logical logical);
    /* Area per area on the texture, for every texture. Returns true if there are faces with fewer than 3 corners. */
    bool prs_faces_areas(const prs_faces* faces, const prs_vertices* vertices, const void* const* textures,
                         float* areas, int32_t texture_count, prs_texture_logical logical);
    void prs_faces_change_flags(const prs_faces* faces, uint32_t keep, uint32_t add);
    /* Unless full, the normals of the planes are still right. */
    void prs_faces_planes(const prs_faces* faces, const prs_vec3* points, int32_t point_count, prs_plane* planes,
                          int32_t plane_count, bool full);
    void prs_faces_sort(const prs_faces* faces);
    /* Gives the corners new numbers and returns how many faces there are. */
    int32_t prs_faces_renumber(const prs_faces* faces, const int32_t* numbers, int32_t count);

    /* The arrays with an entry for every vertex; points has the point that it was made from. */
    typedef struct
    {
        prs_vec3 *positions, *normals;
        uint32_t* flags;
        prs_uv* uvs;
        int16_t* points;
        int32_t count;
    } prs_vertex_arrays;

    void prs_shape_sort_vertices(const prs_vertex_arrays* vertices, int16_t* point_to_vertex, int32_t point_count,
                                 const prs_faces* faces);

    /* The numbers of the faces of a named selection. */
    typedef struct
    {
        int16_t* faces;
        int32_t count;
        bool needs_sections;
    } prs_selection;

    /* start and end are offsets in bytes. */
    typedef struct
    {
        const void* texture;
        uint32_t special;
        int32_t material;
        int32_t start, end;
    } prs_section;

    /* Sorts the faces and renumbers those of the selections, unless it returns false. Without flags of the vertices,
       all materials are 0. add is called for every section when Rust has finished with the arrays. */
    bool prs_shape_find_sections(const prs_faces* faces, const uint32_t* flags, int32_t flag_count,
                                 const prs_selection* selections, int32_t selection_count,
                                 void (*add)(void* context, const prs_section* section), void* context);
    /* Splits a section where selections begin and end. The first part is what is left of it. */
    void prs_shape_split_section(const prs_faces* faces, int32_t start, int32_t end, const prs_selection* selections,
                                 int32_t selection_count, void (*add)(void* context, int32_t start, int32_t end),
                                 void* context);
    /* numbers gets the new number of every vertex of other. add is called for new vertices, in order, when Rust has
       finished with the arrays. */
    void prs_shape_merge_vertices(const prs_vertices* own, const prs_vertices* other, const prs_transform* to_own,
                                  int32_t* numbers, void (*add)(void* context, const prs_vertex* vertex),
                                  void* context);

    /* The phases of an animation, of which times has the times. The first one returns where to insert another. */
    int32_t prs_phases_place(const float* times, int32_t count, float time);
    /* Returns how much of the phase to, instead of from, is shown. */
    float prs_phases_mix(const float* times, int32_t count, float time, float base, int32_t* from, int32_t* to);
    void prs_phases_show(prs_vec3* points, const prs_vec3* from, const prs_vec3* to, int32_t count, float t);

    /* The levels of a Poseidon::LODShape. Shapes may be null; decals has a bit for every level to be avoided. */
    typedef struct
    {
        const float* resolutions;
        const void* const* shapes;
        int32_t count;
        uint32_t decals;
    } prs_levels;

    typedef bool (*prs_ask_level)(const void* context, int32_t level);

    int32_t prs_levels_find(const prs_levels* levels, float resolution);      /* or -1 */
    int32_t prs_levels_find_special(const prs_levels* levels, float special); /* or -1 */
    int32_t prs_levels_find_by_square(const prs_levels* levels, float resolution2);
    bool prs_levels_is_special(const prs_levels* levels, int32_t level, float special);
    int32_t prs_levels_nearest_without(const prs_levels* levels, int32_t level, prs_ask_level has_property,
                                       const void* context); /* or -1 */
    /* How many of the first levels are not needed. is_needed may be null. */
    int32_t prs_levels_too_fine(const float* resolutions, int32_t count, float sphere, float limit,
                                prs_ask_level is_needed, const void* context);
    /* The levels, or -1: geometry, memory, land contact, roadway, paths, hitpoints, geometry for views, for shots, for
       the views of pilot, gunner, commander and cargo. */
    void prs_levels_special(const float* resolutions, int32_t count, int32_t result[12]);
    /* What stands in for missing geometry. */
    void prs_levels_fill_in(int32_t levels[12], bool use_for_view, bool use_for_fire);
    /* Null for levels that are drawn. The name is never freed. */
    const char* prs_level_name(float resolution);

    /* The largest square of a distance from the origin, or max. */
    float prs_points_distance2(const prs_vec3* points, int32_t count, float max);
    /* The same after moving the points. */
    float prs_points_move_origin(prs_vec3* points, int32_t count, prs_vec3 origin, float max);
    /* center is added first. */
    void prs_points_transform(prs_vec3* points, int32_t count, prs_vec3 center, const prs_transform* transform);
    void prs_box_around(const prs_vec3 (*boxes)[2], int32_t count, prs_vec3 result[2]);
    prs_vec3 prs_box_move_to_center(const prs_vec3 corners[2], bool is_on_ground);

    typedef struct
    {
        float mass, inv_mass;
        prs_vec3 center;
        prs_vec3 inv_inertia[3];
    } prs_mass;

    /* The masses are at the vertices. Vertices without one count as 0. */
    void prs_shape_mass(const prs_vec3* points, int32_t point_count, const int16_t* vertices, int32_t vertex_count,
                        const float* masses, int32_t mass_count, prs_mass* result);
    prs_transform prs_proxy_frame(const prs_vec3 corners[3]);

    void prs_armor(float armor, float* inverse, float* logarithm);
    float prs_view_density(uint8_t alpha, float factor);
    int32_t prs_map_type(const char* name, int32_t size); /* a Poseidon::MapType, or -1 */
    bool prs_needs_animation(uint32_t any, uint32_t all);

    typedef struct
    {
        float sphere;
        int32_t faces, view_faces;
        bool has_can_occlude, own_can_occlude, has_can_be_occluded;
    } prs_occlusion_rules;

    /* The results keep their value where no rule applies. */
    void prs_occlusion(const prs_occlusion_rules* shape, bool* can_occlude, bool* can_be_occluded);

    /* A Poseidon::TLVertexTable whose points and flags may be changed. */
    typedef struct
    {
        prs_vec3* points;
        const prs_screen_vertex* vertices;
        uint32_t* flags;
        int32_t count;
    } prs_screen_table;

    /* Offsets of faces, in bytes. */
    typedef struct
    {
        int32_t start, end;
    } prs_range;

    /* Takes all faces, after add_vertex was called for every vertex that has to be appended. Rust has finished with all
       arrays then. */
    typedef void (*prs_set_faces)(void* context, const void* faces, int32_t size, int32_t count);

    typedef struct
    {
        void* context;
        prs_add_vertex add_vertex;
        prs_set_faces set_faces;
    } prs_clipped;

    typedef struct
    {
        void* context;
        void (*add_vertex)(void* context, const prs_vertex* vertex);
        prs_set_faces set_faces;
    } prs_laid;

    /* The size of a square of the landscape and its inverse, how high to be above it, and its height at a point. */
    typedef struct
    {
        float grid, inv_grid;
        float y;
        const prs_transform* to_world;
        float (*surface)(const void* context, float x, float z);
        const void* context;
    } prs_ground;

    /* Cuts faces at the planes, by the flags of their vertices, and leaves out those that show their back if cull is
       set. The sections get their new places. */
    void prs_faces_clip(const prs_faces* faces, const prs_screen_table* screen, const prs_frustum* frustum,
                        prs_range* sections, int32_t section_count, uint32_t planes, bool cull,
                        const prs_clipped* clipped);
    /* Cuts faces that lie on the surface into pieces for every triangle of the landscape and moves these there, and
       cuts all of them at the planes of the view. normals has the axes of the world in the view. */
    void prs_faces_clip_to_ground(const prs_faces* faces, const prs_screen_table* screen, const prs_frustum* frustum,
                                  prs_range* sections, int32_t section_count, const prs_ground* ground,
                                  const prs_transform* to_view, const prs_vec3 normals[3], const prs_clipped* clipped);
    /* The same for a whole shape in the world. All of its vertices are moved, by keep_height of their own height above
       the ground. */
    void prs_faces_lay_on_ground(const prs_faces* faces, const prs_vertex_arrays* vertices, const prs_ground* ground,
                                 float keep_height, const prs_laid* laid);

    /* Turns the faces of a shape into those of its shadow. */
    void prs_faces_darken(const prs_faces* faces);
    /* Disables the faces of a shadow that are not lit. light is a direction in the space of the shape. set_faces, which
       may be null, gets the others. */
    void prs_faces_choose_lit(const prs_faces* originals, const prs_vec3* points, int32_t point_count,
                              const prs_faces* faces, prs_vec3 light, prs_set_faces set_faces, void* context);
    /* cast finds the shadow of a point in the world. */
    void prs_points_cast(const prs_vec3* points, prs_vec3* shadow, int32_t count, const prs_transform* to_world,
                         const prs_transform* from_world, float height,
                         void (*cast)(void* context, const prs_vec3* point, prs_vec3* shadow), void* context);
    /* The bias of the first face of a shadow, and how much smaller that of each other face is. */
    float prs_faces_bias(const prs_faces* faces, float* step);

    /* Calls add for every row of faces with the same texture and flags. */
    void prs_faces_rows(const prs_faces* faces, void (*add)(void* context, int32_t start, int32_t end), void* context);
    void prs_points_turn_around(prs_vec3* points, int32_t count);
    /* Flags of a face in a file: those of the engine and the material of its vertices. False if they are not valid. */
    bool prs_file_face_flags(uint32_t flags, uint32_t* special, uint32_t* material);
    uint32_t prs_file_vertex_flags(uint32_t point, uint32_t material);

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

    /* Textures. Formats are those of Poseidon::PacFormat. */

    typedef struct
    {
        int16_t width, height;
        int32_t start; /* where in the file, or -1 */
    } prs_texture_level;

    typedef struct
    {
        bool is_paa, is_alpha, is_transparent;
        uint8_t format;
        uint32_t average;
        int32_t transparent; /* the number of a colour, or -1 */
        int32_t level_count;
        int32_t levels_seen; /* levels that got the format of the file, also if the file is damaged */
        int32_t color_count;
        uint32_t colors[256];
    } prs_texture_header_t;

    /* Levels that have a size already keep it. For a damaged file this returns false and sets only levels and
       levels_seen. */
    bool prs_texture_header(const char* name, size_t name_size, const uint8_t* data, size_t size,
                            prs_texture_level* levels, size_t level_count, prs_texture_header_t* header);

    typedef struct
    {
        int32_t width, height, pitch;
        uint8_t source; /* format of the file */
        uint8_t format; /* format that is wanted */
        bool is_paa;
        int32_t transparent;
        const uint32_t* colors;
        size_t color_count;
    } prs_texture_target;

    /* Loads the level at which stream is. memory must have room for pitch * height bytes, or for all blocks of a
       DXT format. Returns 0, or 1 at the end of the levels and -1 for damaged data; memory then has the pixels
       from before the damage. What nothing is written to stays as it was.
       stream is not left at the end of the level. */
    int32_t prs_texture_load(prs_stream* stream, const prs_texture_target* target, uint8_t* memory);
    /* Sets pitch, which must have the value from before. False if this is to be reported as a bad format. */
    bool prs_texture_pitch(uint8_t format, int16_t width, int32_t align, int16_t* pitch);
    /* Mixes with into data. False if the format is not supported. */
    bool prs_texture_interpolate(uint8_t format, uint8_t* data, const uint8_t* with, int32_t width, int32_t height,
                                 int32_t pitch, float factor);
    /* ARGB8888 at a place from 0 to 1, or by column and row. 0 if the format is not supported. */
    uint32_t prs_texture_pixel(uint8_t format, const uint8_t* data, int32_t width, int32_t height, float u, float v);
    uint32_t prs_texture_pixel_at(uint8_t format, const uint8_t* data, int32_t width, int32_t height, int32_t x,
                                  int32_t y);
    /* 0 if the path names no file, 1 for an unknown extension, 2 for PAC and PAA, 3 for other pictures. */
    uint8_t prs_texture_loader(const char* path, size_t size);

    /* The number in "folder/name.number.extension", or -1. */
    int32_t prs_texture_animated_number(const char* name, size_t size);
    /* How many bytes are before the number and behind it. If there is no number, this returns false, and all bytes
       are before it. */
    bool prs_texture_animated_name(const char* name, size_t size, size_t* prefix, size_t* postfix);

    typedef struct
    {
        const char* data;
        size_t size;
    } prs_render_text;

    /* The number of the pattern for the surface of a texture, or -1. */
    int32_t prs_texture_surface(const char* path, size_t size, const prs_render_text* patterns, size_t count);
    /* Reply: the files to look for in place of the texture. */
    void prs_texture_loose_paths(const char* path, size_t size, prs_write_fn write, void* context);

    /* Decoded pictures with four bytes per pixel, RGBA. */

    /* 0 for a size that a texture cannot have. */
    int32_t prs_picture_level_count(int32_t width, int32_t height);
    uint32_t prs_picture_average(const uint8_t* rgba, size_t size);
    /* memory must have room for as many pixels of the PacFormat. False if the format is not supported. */
    bool prs_picture_to_texture(const uint8_t* rgba, size_t size, uint8_t format, uint8_t* memory);

    /* Text. Picture fonts have one byte per character. */

    /* The number of the prefix for the name of a font, or -1. */
    int32_t prs_text_font(const char* name, size_t size, const prs_render_text* prefixes, size_t count);
    /* Reply: the files that can be the font, the best one first. */
    void prs_text_font_paths(const char* path, size_t size, prs_write_fn write, void* context);

    /* A Poseidon::CharInfo: the size of a character, and where it is in its texture. */
    typedef struct
    {
        int32_t height, width;
        const void* texture; /* not used */
        int32_t x, y, texture_width, texture_height;
    } prs_text_glyph;

    typedef struct
    {
        int32_t width, height;
        int32_t text_height; /* of the part of the screen for text */
        float top_fov, left_fov;
    } prs_text_screen;

    typedef struct
    {
        int32_t glyph; /* -1 if nothing is to be drawn */
        float advance; /* to the next character, but only if this one has a texture */
        float width, height;
        float left, top, right, bottom; /* in pixels of the texture */
    } prs_text_letter;

    /* Reply: an array of prs_text_letter. */
    void prs_text_layout(const prs_text_glyph* glyphs, size_t count, const char* text, size_t size,
                         const prs_text_screen* screen, float font_height, float text_size, prs_write_fn write,
                         void* context);
    /* In pixels. scale is for the width. */
    float prs_text_width(const prs_text_glyph* glyphs, size_t count, const char* text, size_t size, float scale);

    /* A text in the world, and the part of it that may be seen: left, top, right and bottom, in heights of the
       font. */
    typedef struct
    {
        float up[3], direction[3];
        float window[4];
    } prs_text_plane;

    typedef struct
    {
        int32_t index; /* of the glyph or quad */
        float position[3];
        float corners[4][3];            /* from position: at the top left and right, at the bottom left and right */
        float left, top, right, bottom; /* in the texture; in pixels for picture fonts */
    } prs_text_space_letter;

    /* Reply: an array of prs_text_space_letter. */
    void prs_text_space_layout(const prs_text_glyph* glyphs, size_t count, int32_t max_height, const char* text,
                               size_t size, const float start[3], const prs_text_plane* plane, prs_write_fn write,
                               void* context);
    /* In heights of the font. */
    float prs_text_space_width(const prs_text_glyph* glyphs, size_t count, int32_t max_height, const char* text,
                               size_t size);

    typedef struct
    {
        int32_t width, height; /* of the screen */
        float left, top;       /* of the camera */
        /* From the world to the camera and back: the axes x, y and z and the position. */
        float inverse[4][3], transform[4][3];
    } prs_text_view;

    /* Pixels of the screen for each pixel of the font. up is the height of a line. */
    float prs_text_space_scale(const prs_text_view* view, float distance, float up, int32_t max_height);
    /* Moves position to a whole pixel of the screen. */
    void prs_text_snap(const prs_text_view* view, float position[3]);

    /* The same members as Poseidon::ui::GlyphQuad. */
    typedef struct
    {
        float x, y, width, height;
        float left, top, right, bottom;
        int32_t page;
    } prs_text_quad;

    /* Cuts off what cannot be seen. scale makes heights of the font out of pixels. Reply: an array of
       prs_text_space_letter without position. */
    void prs_text_clip(const prs_text_quad* quads, size_t count, float scale, const prs_text_plane* plane,
                       prs_write_fn write, void* context);

#ifdef __cplusplus
}
#endif
