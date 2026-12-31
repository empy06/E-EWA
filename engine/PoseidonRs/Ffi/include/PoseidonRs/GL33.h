#pragma once

/* C interface of poseidon-render's gl module. Keep in step with engine/PoseidonRs/Ffi/src/gl33. */

#include <PoseidonRs/PoseidonRs.h>
#include <PoseidonRs/Render.h>

#ifdef __cplusplus
extern "C"
{
#endif

    /* Where glad keeps its pointers to the functions of OpenGL, in the order of the alphabet. What is in
     * them may change at any time. */
    typedef struct prs_gl
    {
        void (**active_texture)(uint32_t unit);
        void (**attach_shader)(uint32_t program, uint32_t shader);
        void (**bind_buffer)(uint32_t target, uint32_t buffer);
        void (**bind_buffer_base)(uint32_t target, uint32_t index, uint32_t buffer);
        void (**bind_framebuffer)(uint32_t target, uint32_t framebuffer);
        void (**bind_renderbuffer)(uint32_t target, uint32_t renderbuffer);
        void (**bind_sampler)(uint32_t unit, uint32_t sampler);
        void (**bind_texture)(uint32_t target, uint32_t texture);
        void (**bind_vertex_array)(uint32_t array);
        void (**blend_func_separate)(uint32_t source, uint32_t destination, uint32_t source_alpha,
                                     uint32_t destination_alpha);
        void (**blit_framebuffer)(int32_t x0, int32_t y0, int32_t x1, int32_t y1, int32_t to_x0, int32_t to_y0,
                                  int32_t to_x1, int32_t to_y1, uint32_t mask, uint32_t filter);
        void (**buffer_data)(uint32_t target, intptr_t size, const void* data, uint32_t usage);
        void (**buffer_sub_data)(uint32_t target, intptr_t offset, intptr_t size, const void* data);
        uint32_t (**check_framebuffer_status)(uint32_t target);
        void (**clear)(uint32_t mask);
        void (**clear_color)(float red, float green, float blue, float alpha);
        void (**clear_depth)(double depth);
        void (**clip_control)(uint32_t origin, uint32_t depth);
        void (**color_mask)(uint8_t red, uint8_t green, uint8_t blue, uint8_t alpha);
        void (**compile_shader)(uint32_t shader);
        void (**compressed_tex_sub_image_2d)(uint32_t target, int32_t level, int32_t x, int32_t y, int32_t width,
                                             int32_t height, uint32_t format, int32_t size, const void* data);
        void (**copy_tex_sub_image_2d)(uint32_t target, int32_t level, int32_t to_x, int32_t to_y, int32_t x, int32_t y,
                                       int32_t width, int32_t height);
        uint32_t (**create_program)(void);
        uint32_t (**create_shader)(uint32_t kind);
        void (**cull_face)(uint32_t mode);
        void (**delete_buffers)(int32_t count, const uint32_t* ids);
        void (**delete_framebuffers)(int32_t count, const uint32_t* ids);
        void (**delete_program)(uint32_t program);
        void (**delete_renderbuffers)(int32_t count, const uint32_t* ids);
        void (**delete_samplers)(int32_t count, const uint32_t* ids);
        void (**delete_shader)(uint32_t shader);
        void (**delete_textures)(int32_t count, const uint32_t* ids);
        void (**delete_vertex_arrays)(int32_t count, const uint32_t* ids);
        void (**depth_func)(uint32_t function);
        void (**depth_mask)(uint8_t write);
        void (**disable)(uint32_t what);
        void (**draw_arrays)(uint32_t mode, int32_t first, int32_t count);
        void (**draw_buffer)(uint32_t buffer);
        void (**draw_elements)(uint32_t mode, int32_t count, uint32_t kind, const void* offset);
        void (**draw_elements_instanced)(uint32_t mode, int32_t count, uint32_t kind, const void* offset,
                                         int32_t instances);
        void (**enable)(uint32_t what);
        void (**enable_vertex_attrib_array)(uint32_t index);
        void (**flush)(void);
        void (**framebuffer_renderbuffer)(uint32_t target, uint32_t attachment, uint32_t kind, uint32_t renderbuffer);
        void (**framebuffer_texture_2d)(uint32_t target, uint32_t attachment, uint32_t kind, uint32_t texture,
                                        int32_t level);
        void (**framebuffer_texture_layer)(uint32_t target, uint32_t attachment, uint32_t texture, int32_t level,
                                           int32_t layer);
        void (**front_face)(uint32_t mode);
        void (**gen_buffers)(int32_t count, uint32_t* ids);
        void (**gen_framebuffers)(int32_t count, uint32_t* ids);
        void (**gen_renderbuffers)(int32_t count, uint32_t* ids);
        void (**gen_samplers)(int32_t count, uint32_t* ids);
        void (**gen_textures)(int32_t count, uint32_t* ids);
        void (**gen_vertex_arrays)(int32_t count, uint32_t* ids);
        void (**generate_mipmap)(uint32_t target);
        uint32_t (**get_error)(void);
        void (**get_float_v)(uint32_t what, float* value);
        void (**get_integer_v)(uint32_t what, int32_t* values);
        void (**get_program_binary)(uint32_t program, int32_t size, int32_t* written, uint32_t* format, void* data);
        void (**get_program_info_log)(uint32_t program, int32_t size, int32_t* written, char* text);
        void (**get_program_iv)(uint32_t program, uint32_t what, int32_t* value);
        void (**get_shader_info_log)(uint32_t shader, int32_t size, int32_t* written, char* text);
        void (**get_shader_iv)(uint32_t shader, uint32_t what, int32_t* value);
        const uint8_t* (**get_string_i)(uint32_t what, uint32_t index);
        void (**get_tex_image)(uint32_t target, int32_t level, uint32_t format, uint32_t kind, void* pixels);
        uint32_t (**get_uniform_block_index)(uint32_t program, const char* name);
        int32_t (**get_uniform_location)(uint32_t program, const char* name);
        void (**link_program)(uint32_t program);
        void* (**map_buffer)(uint32_t target, uint32_t access);
        void* (**map_buffer_range)(uint32_t target, intptr_t offset, intptr_t size, uint32_t access);
        void (**pixel_store_i)(uint32_t what, int32_t value);
        void (**polygon_offset)(float factor, float units);
        void (**pop_debug_group)(void);
        void (**program_binary)(uint32_t program, uint32_t format, const void* data, int32_t size);
        void (**program_parameter_i)(uint32_t program, uint32_t what, int32_t value);
        void (**push_debug_group)(uint32_t source, uint32_t id, int32_t size, const char* text);
        void (**read_buffer)(uint32_t buffer);
        void (**read_pixels)(int32_t x, int32_t y, int32_t width, int32_t height, uint32_t format, uint32_t kind,
                             void* pixels);
        void (**renderbuffer_storage)(uint32_t target, uint32_t format, int32_t width, int32_t height);
        void (**renderbuffer_storage_multisample)(uint32_t target, int32_t samples, uint32_t format, int32_t width,
                                                  int32_t height);
        void (**sampler_parameter_f)(uint32_t sampler, uint32_t what, float value);
        void (**sampler_parameter_i)(uint32_t sampler, uint32_t what, int32_t value);
        void (**scissor)(int32_t x, int32_t y, int32_t width, int32_t height);
        void (**shader_source)(uint32_t shader, int32_t count, const char* const* texts, const int32_t* sizes);
        void (**stencil_func)(uint32_t function, int32_t value, uint32_t mask);
        void (**stencil_op)(uint32_t fail, uint32_t depth_fail, uint32_t pass);
        void (**tex_image_2d)(uint32_t target, int32_t level, int32_t internal, int32_t width, int32_t height,
                              int32_t border, uint32_t format, uint32_t kind, const void* pixels);
        void (**tex_image_3d)(uint32_t target, int32_t level, int32_t internal, int32_t width, int32_t height,
                              int32_t depth, int32_t border, uint32_t format, uint32_t kind, const void* pixels);
        void (**tex_parameter_f)(uint32_t target, uint32_t what, float value);
        void (**tex_parameter_i)(uint32_t target, uint32_t what, int32_t value);
        void (**tex_storage_2d)(uint32_t target, int32_t levels, uint32_t format, int32_t width, int32_t height);
        void (**tex_sub_image_2d)(uint32_t target, int32_t level, int32_t x, int32_t y, int32_t width, int32_t height,
                                  uint32_t format, uint32_t kind, const void* pixels);
        void (**uniform_1f)(int32_t location, float value);
        void (**uniform_1i)(int32_t location, int32_t value);
        void (**uniform_block_binding)(uint32_t program, uint32_t block, uint32_t binding);
        void (**uniform_matrix_4fv)(int32_t location, int32_t count, uint8_t transpose, const float* values);
        uint8_t (**unmap_buffer)(uint32_t target);
        void (**use_program)(uint32_t program);
        void (**vertex_attrib_pointer)(uint32_t index, int32_t size, uint32_t kind, uint8_t normalized, int32_t stride,
                                       const void* offset);
        void (**viewport)(int32_t x, int32_t y, int32_t width, int32_t height);
        const int* has_clip_control; /* not 0 if the driver says that it has GL_ARB_clip_control */
    } prs_gl;

    /* The backend, for the one thread that draws. There is one, see PoseidonGL33/RustGL33.hpp. It keeps
     * the pointer. Log levels: 0 debug, 1 info, 2 warning, 3 error; the text does not end with a 0. */
    typedef struct prs_gl33 prs_gl33;
    prs_gl33* prs_gl33_new(const prs_gl* functions, void (*log)(int32_t level, const char* text, size_t size));

    /* --- What is bound: GL33BindCache.cpp --- */

    typedef struct prs_gl33_bind_counts_t
    {
        uint64_t array_requests;
        uint64_t array_binds;
        uint64_t texture_requests;
        uint64_t texture_binds;
    } prs_gl33_bind_counts_t;

    void prs_gl33_bind_array(prs_gl33* gl, uint32_t array);
    void prs_gl33_bind_texture(prs_gl33* gl, int32_t unit, uint32_t texture);
    void prs_gl33_activate_unit(prs_gl33* gl, int32_t unit);
    void prs_gl33_array_deleted(prs_gl33* gl, uint32_t array);
    void prs_gl33_texture_deleted(prs_gl33* gl, uint32_t texture);
    void prs_gl33_invalidate_bindings(prs_gl33* gl);
    bool prs_gl33_is_texture_bound(const prs_gl33* gl, int32_t unit, uint32_t texture);
    prs_gl33_bind_counts_t prs_gl33_bind_counts(const prs_gl33* gl);

    /* --- Buffers, render targets and shadow maps: EngineGL33_{VertexBuffer,ShadowDepth,2DRendering}.cpp --- */

    /* The vertices and triangles of a shape on the graphics card. */
    typedef struct prs_gl33_shape_buffer prs_gl33_shape_buffer;

    /* Where the faces of a section are, in bytes. */
    typedef struct prs_gl33_section
    {
        int32_t begin, end;
    } prs_gl33_section;

    /* What it is made of. The faces are those of prs_faces. */
    typedef struct prs_gl33_shape
    {
        const prs_vec3 *positions, *normals;
        const prs_uv* uvs;
        int32_t vertex_count;
        const void* faces;
        int32_t faces_size, corners, face_size;
        const prs_gl33_section* sections;
        int32_t section_count;
    } prs_gl33_shape;

    /* Null without vertices, or if OpenGL fails. Either goes to prs_gl33_delete_shape_buffer. */
    prs_gl33_shape_buffer* prs_gl33_new_shape_buffer(prs_gl33* gl, const prs_gl33_shape* shape, bool dynamic);
    void prs_gl33_delete_shape_buffer(prs_gl33* gl, prs_gl33_shape_buffer* buffer);
    /* Needs only the vertices, and copies them if they have changed or the buffer is dynamic. Returns whether it has.
     */
    bool prs_gl33_update_shape_buffer(const prs_gl33* gl, const prs_gl33_shape_buffer* buffer,
                                      const prs_gl33_shape* shape, bool changed);

    /* With the depth, also clears the stencil. */
    void prs_gl33_clear(const prs_gl33* gl, bool clear_color, uint32_t color, bool depth);

    /* Where a frame is drawn. Scale and samples count from the next frame on, and are asked for as they are now. The
     * window is that of the engine, in pixels. */
    typedef struct prs_gl33_size
    {
        int32_t width, height;
    } prs_gl33_size;

    /* For a new engine. What OpenGL has stays there. */
    void prs_gl33_reset_target(prs_gl33* gl);
    void prs_gl33_set_render_scale(prs_gl33* gl, float scale);
    float prs_gl33_render_scale(const prs_gl33* gl);
    void prs_gl33_set_samples(prs_gl33* gl, int32_t samples);
    int32_t prs_gl33_samples(const prs_gl33* gl);
    prs_gl33_size prs_gl33_target_size(const prs_gl33* gl, prs_gl33_size window);
    void prs_gl33_delete_target(prs_gl33* gl);
    /* Makes it for the next frame. */
    void prs_gl33_apply_target(prs_gl33* gl, prs_gl33_size window);
    /* Shows it in the window, which is bound afterwards. */
    void prs_gl33_resolve_target(const prs_gl33* gl, prs_gl33_size window);
    void prs_gl33_bind_target(const prs_gl33* gl, prs_gl33_size window);
    /* The picture in the window from the top to the bottom, 3 bytes for each pixel. False if it has no pixels. */
    bool prs_gl33_capture(const prs_gl33* gl, prs_gl33_size window, uint8_t* rgb, size_t size);
    /* Of 256 pixels, or -1 if the viewport is empty. */
    int32_t prs_gl33_count_not_black(const prs_gl33* gl, prs_gl33_size window);
    /* From the top left corner. False outside of the viewport. */
    bool prs_gl33_sample_pixel(const prs_gl33* gl, prs_gl33_size window, int32_t x, int32_t y, uint8_t rgb[3]);

    typedef struct prs_gl33_alpha_batch
    {
        uint32_t texture;
        int32_t first_vertex, vertex_count;
    } prs_gl33_alpha_batch;

    /* Triangles that throw shadows: 3 numbers for a solid vertex, 5 for one with alpha. */
    typedef struct prs_gl33_casters
    {
        const float* solid;
        int32_t solid_count;
        const float* alpha;
        int32_t alpha_count;
        const prs_gl33_alpha_batch* batches;
        int32_t batch_count;
    } prs_gl33_casters;

    typedef struct prs_gl33_shadow_map
    {
        uint32_t texture;
        int32_t resolution, cascades, spheres;
        float matrices[4][16];
        float distances[4];
        float camera_direction[3];
        float sun, darkness, fade_range, bias;
    } prs_gl33_shadow_map;

    /* Draws a map for each cascade, which the next frames use, or none if there is nothing to draw or OpenGL fails.
     * The texture is made here, and the last four numbers are those of the frame. */
    void prs_gl33_draw_shadow_maps(prs_gl33* gl, const prs_gl33_shadow_map* map, const prs_gl33_casters* casters);
    void prs_gl33_forget_shadow_maps(prs_gl33* gl);
    /* Draws a map and tells whether the state of OpenGL is set again afterwards. */
    bool prs_gl33_test_shadow_map_cache(prs_gl33* gl);
    /* The width of a map in pixels, or 0 if there is none. */
    int32_t prs_gl33_shadow_map_size(const prs_gl33* gl);
    /* Draws solid triangles into a map of its own and reads it back, from the bottom to the top. */
    bool prs_gl33_probe_shadow_depth(prs_gl33* gl, const float (*light)[16], const float* vertices, int32_t count,
                                     int32_t resolution, float* depth);
    /* A gray picture of the first map, from the top to the bottom. */
    bool prs_gl33_shadow_map_picture(const prs_gl33* gl, uint8_t* gray, size_t size);

    /* --- Textures: TextureGL33*.cpp, TextureBankGL33*.cpp ---
     *
     * Formats are numbers of PacFormat. No function here calls back while it uses the backend, so the
     * callbacks may use it as well. */

    /* The layout of PacLevelMem. */
    typedef struct prs_gl33_level
    {
        int16_t width;
        int16_t height;
        int16_t pitch;
        uint8_t source;
        uint8_t format;
        int32_t start;
    } prs_gl33_level;

    /* How OpenGL is told of a format. Two of them are 0 for a compressed one. */
    typedef struct prs_gl33_format_t
    {
        uint32_t internal;
        uint32_t format;
        uint32_t kind;
        bool is_compressed;
    } prs_gl33_format_t;

    /* False for a number that is no format. */
    bool prs_gl33_format(uint8_t format, prs_gl33_format_t* result);
    uint8_t prs_gl33_upload_format(uint8_t format, bool is_mixed);
    /* Bytes of a level, and of as many levels, each half as large as the one before. */
    int32_t prs_gl33_level_size(uint8_t format, int32_t width, int32_t height);
    int32_t prs_gl33_chain_size(uint8_t format, int32_t width, int32_t height, int32_t count);

    /* The bank. A new one can start without the stop of the one before, whose textures stay valid. */
    void prs_gl33_textures_start(prs_gl33* gl);
    void prs_gl33_textures_stop(prs_gl33* gl);
    void prs_gl33_textures_start_frame(prs_gl33* gl);
    /* Calls forget with the owner of each texture that was used in this frame or the last one. */
    void prs_gl33_textures_finish_frame(prs_gl33* gl, void (*forget)(void* owner));
    void prs_gl33_textures_boost(prs_gl33* gl, int32_t frames);
    void prs_gl33_textures_delete_released(prs_gl33* gl);
    void prs_gl33_textures_release_all(prs_gl33* gl);
    void prs_gl33_textures_log(const prs_gl33* gl);

    typedef struct prs_gl33_memory
    {
        int32_t allocated; /* can be less than 0 */
        int32_t budget;
    } prs_gl33_memory;

    prs_gl33_memory prs_gl33_textures_memory(const prs_gl33* gl);

    /* A texture is a number, which is valid until it is deleted. */
    size_t prs_gl33_texture_new(prs_gl33* gl, void* owner);
    void prs_gl33_texture_delete(prs_gl33* gl, size_t texture);
    uint32_t prs_gl33_texture_handle(const prs_gl33* gl, size_t texture);
    int32_t prs_gl33_texture_level_count(const prs_gl33* gl, size_t texture);
    int32_t prs_gl33_texture_max_size(const prs_gl33* gl, size_t texture);
    void prs_gl33_texture_set_unlimited(prs_gl33* gl, size_t texture);
    void prs_gl33_texture_choose_max_size(prs_gl33* gl, size_t texture, const char* name, size_t name_size,
                                          int32_t for_objects);
    void prs_gl33_texture_limit_max_size(prs_gl33* gl, size_t texture, int32_t size);
    /* Writes the format and the pitch of the levels. */
    void prs_gl33_texture_set_levels(prs_gl33* gl, size_t texture, prs_gl33_level* levels, size_t count, uint8_t source,
                                     bool is_transparent, const char* name, size_t name_size);
    void prs_gl33_texture_set_no_levels(prs_gl33* gl, size_t texture);
    void prs_gl33_texture_set_level_range(prs_gl33* gl, size_t texture, int32_t min, int32_t max);
    void prs_gl33_texture_set_level_count(prs_gl33* gl, size_t texture, int32_t count, const prs_gl33_level* levels,
                                          size_t size);
    /* Forgets what is from the file, or keeps the surfaces for other textures. */
    void prs_gl33_texture_unload(prs_gl33* gl, size_t texture);
    void prs_gl33_texture_release(prs_gl33* gl, size_t texture);
    /* rgba has four bytes for each pixel. Its size is that of the first time. */
    bool prs_gl33_texture_paint(prs_gl33* gl, size_t texture, int32_t width, int32_t height, const void* rgba,
                                bool has_levels);
    void prs_gl33_texture_repaint(prs_gl33* gl, size_t texture, const void* rgba);

    /* Reads a level from the file of a texture, for part 0, or of the one that is mixed in, for part 1.
     * memory is 0 and large enough for rows of the pitch in level. False if it cannot be read. */
    typedef bool (*prs_gl33_read)(void* context, int32_t part, int32_t index, const prs_gl33_level* level,
                                  void* memory);

    typedef struct prs_gl33_use
    {
        size_t texture;
        int32_t level;
        int32_t top;
        const prs_gl33_level* levels;
        size_t level_count;
        /* The texture that is mixed in, or no levels. */
        size_t mix;
        const prs_gl33_level* mix_levels;
        size_t mix_level_count;
        float mix_factor;
        bool has_file;
        prs_gl33_read read;
        void (*report)(void* context, const char* text, size_t size); /* a severe error */
        void* context;
    } prs_gl33_use;

    typedef struct prs_gl33_used
    {
        int32_t level;        /* that can be drawn, or -1 */
        bool dropped_current; /* textures of the current frame had to go */
    } prs_gl33_used;

    prs_gl33_used prs_gl33_texture_use(prs_gl33* gl, const prs_gl33_use* use);
    /* The colour at a place from 0 to 1, as ARGB8888. Reads part 0. */
    uint32_t prs_gl33_level_pixel(const prs_gl33* gl, const prs_gl33_level* level, float u, float v, prs_gl33_read read,
                                  void* context, int32_t index);

    /* --- Shaders and their constants: EngineGL33_Shaders.cpp, EngineGL33_Material.cpp ---
     *
     * "sun" is where the sun is, for water; null if there is no scene. */

    typedef struct
    {
        prs_color diffuse, ambient; /* of the sun */
        float night;
    } prs_gl33_material_light;

    /* What belonged to the last EngineGL33 is forgotten. */
    void prs_gl33_new_engine(prs_gl33* gl);

    void prs_gl33_set_shader_overrides(prs_gl33* gl, const char* folder, size_t size);
    void prs_gl33_init_vertex_shaders(prs_gl33* gl);
    /* The file with the linked programs is in cache_folder, which ends with a separator. */
    void prs_gl33_init_pixel_shaders(prs_gl33* gl, const char* cache_folder, size_t size, prs_color fog);
    void prs_gl33_deinit_vertex_shaders(prs_gl33* gl);
    void prs_gl33_deinit_pixel_shaders(prs_gl33* gl);

    void prs_gl33_set_grass(prs_gl33* gl, const float* parameters); /* four */

    /* What is queued has to be drawn between the two. */
    bool prs_gl33_night_eye_changes(const prs_gl33* gl, float night);
    void prs_gl33_set_night_eye(prs_gl33* gl, float night, const prs_vec3* sun);

    /* lamps_key is a number that is the same for the same lamps. */
    bool prs_gl33_is_material_set(const prs_gl33* gl, const prs_material* material, bool without_sun,
                                  uint64_t lamps_key);
    void prs_gl33_set_material(prs_gl33* gl, const prs_material* material, bool without_sun, uint64_t lamps_key,
                               const prs_lamp* lamps, int32_t count, const prs_gl33_material_light* light,
                               const prs_vec3* sun);
    void prs_gl33_forget_material(prs_gl33* gl); /* so that the next one is set in any case */
    void prs_gl33_start_material(prs_gl33* gl);  /* as if a black one was set */

    void prs_gl33_apply_gamma(prs_gl33* gl, float gamma, int32_t width, int32_t height);
    void prs_gl33_destroy_gamma(prs_gl33* gl);

    /* --- What is drawn, and the state of OpenGL: EngineGL33_{State,Queue,2D,DrawShared,Mesh,Draw}.cpp --- */

    /* What functions ask for while they draw. The size is that of the window as the engine knows it. */
    typedef struct
    {
        int32_t width, height;
        bool is_multitexturing, has_sun;
        uint8_t shadow_alpha_ref, pass_kind_hint;
        prs_vec3 sun; /* where it is, for water */
        float time;   /* in seconds */
    } prs_gl33_settings;

    typedef struct
    {
        prs_transform inverse, projection; /* of the camera */
        prs_vec3 camera;
        float fog_start, fog_end;
        prs_color fog_color;
        prs_vec3 sun_direction;
        bool has_shadows;
        float sun, darkness, fade_range, bias; /* of the shadows */
    } prs_gl33_scene;

    /* The part of the window that shows the world, from 0 to 1, and the size of the window in pixels. */
    typedef struct
    {
        int32_t width, height;
        float left, top, right, bottom;
    } prs_gl33_crop;

/* No texture, where a prs_gl33_texture_new is asked for. */
#define PRS_GL33_NO_TEXTURE SIZE_MAX

    /* An EngineGL33. The callbacks may use the backend, too. */
    typedef struct
    {
        prs_gl33* gl;
        void* engine;
        int32_t* draw_calls; /* counts them */
        void (*settings)(void* engine, prs_gl33_settings* result);
        bool (*scene)(void* engine, prs_gl33_scene* result); /* false if there is none */
        void (*crop)(void* engine, prs_gl33_crop* result);
        size_t (*second_texture)(void* engine, uint8_t kind); /* loads it: 0 detail, 1 specular, 2 grass */
    } prs_gl33_host;

    /* The white texture is for what has none. This has to come first of all that is drawn with. */
    void prs_gl33_make_white(prs_gl33* gl);
    void prs_gl33_bind_white(prs_gl33* gl);
    void prs_gl33_delete_white(prs_gl33* gl);
    uint32_t prs_gl33_white(const prs_gl33* gl);
    /* The two parts of Init3DState, before and after the shaders. The window is in pixels. */
    void prs_gl33_start_state(prs_gl33* gl, prs_gl33_size window);
    void prs_gl33_start_passes(const prs_gl33_host* host);
    void prs_gl33_delete_samplers(prs_gl33* gl);
    /* After someone else has changed the state of OpenGL. */
    void prs_gl33_forget_state(prs_gl33* gl);
    void prs_gl33_set_flat_color(prs_gl33* gl, bool is_flat);
    bool prs_gl33_is_flat_color(const prs_gl33* gl);
    void prs_gl33_set_coverage(prs_gl33* gl, bool enable);
    bool prs_gl33_can_cover(const prs_gl33* gl);
    bool prs_gl33_viewport(const prs_gl33* gl, int32_t result[4]);
    void prs_gl33_push_debug_group(const prs_gl33* gl, const char* name, size_t size);
    void prs_gl33_pop_debug_group(const prs_gl33* gl);

    bool prs_gl33_is_in_3d(const prs_gl33* gl);
    void prs_gl33_begin_screen_pass(const prs_gl33_host* host);
    void prs_gl33_end_crop(const prs_gl33_host* host);
    void prs_gl33_close_debug_group(prs_gl33* gl);
    /* Only in a 3D pass. */
    void prs_gl33_update_projection(const prs_gl33_host* host, const prs_transform* projection);
    /* Returns whether the projection has to be updated. */
    bool prs_gl33_set_bias(prs_gl33* gl, int32_t bias);
    int32_t prs_gl33_bias(const prs_gl33* gl);
    void prs_gl33_enable_sun(prs_gl33* gl, bool enable);
    void prs_gl33_set_fog_color(prs_gl33* gl, prs_color color);

    /* Meshes. flags is a Poseidon::render::LegacySpec, and color that of the object as a whole, or null. */
    void prs_gl33_prepare_mesh(const prs_gl33_host* host, const prs_transform* world, const uint32_t flags[3],
                               const prs_color* color);
    void prs_gl33_prepare_section(const prs_gl33_host* host, size_t texture, const uint32_t flags[3]);
    void prs_gl33_draw_section(const prs_gl33_host* host, const prs_gl33_shape_buffer* buffer, int32_t begin,
                               int32_t end, const void* owner);

    typedef struct prs_gl33_mesh_range
    {
        uint32_t array;
        int32_t first, count;
    } prs_gl33_mesh_range;

    /* world is 16 numbers. A texture of 0 leaves the one that is bound. */
    void prs_gl33_emit(const prs_gl33_host* host, const float* world, prs_gl33_mesh_range range, uint32_t texture0,
                       uint32_t texture1);

    /* A mesh that is drawn several times at once. False if there are too many, and if a part of it was drawn once. */
    void prs_gl33_clear_instances(prs_gl33* gl);
    bool prs_gl33_add_instance(prs_gl33* gl, const prs_transform* world);
    void prs_gl33_begin_instances(prs_gl33* gl);
    bool prs_gl33_end_instances(prs_gl33* gl);

    /* The layout of Poseidon::DrawItem. */
    typedef struct prs_gl33_draw_item
    {
        float world[4][4];
        int32_t pass, bias;
        uint32_t flags[3];
        void* texture;
        int32_t level, begin, end, first_index, index_count;
        void* mesh;
        bool is_mesh;
        uint32_t array, texture0, texture1;
    } prs_gl33_draw_item;

    typedef struct
    {
        int32_t mesh_draws, mesh_indices, vertex_calls, vertices, fans, fan_indices;
    } prs_gl33_counts;

    /* What was drawn in this frame, until the next draw. */
    const prs_gl33_draw_item* prs_gl33_draws(const prs_gl33* gl, size_t* count);
    void prs_gl33_clear_draws(prs_gl33* gl);
    prs_gl33_counts prs_gl33_take_counts(prs_gl33* gl); /* since the last time */

    /* Queues. */
    typedef struct prs_gl33_picture
    {
        size_t texture;
        uint32_t flags;
        bool is_alpha; /* one can see through parts of the texture */
    } prs_gl33_picture;

    void prs_gl33_make_queue_buffers(prs_gl33* gl);
    void prs_gl33_delete_queue_buffers(prs_gl33* gl);
    void prs_gl33_free_queues(prs_gl33* gl); /* without drawing */
    void prs_gl33_flush_queues(const prs_gl33_host* host, bool keep_empty);
    void prs_gl33_close_queues(const prs_gl33_host* host);
    void prs_gl33_set_reorder(const prs_gl33_host* host, bool enable);
    void prs_gl33_prepare_triangles(const prs_gl33_host* host, prs_gl33_picture picture);
    void prs_gl33_add_vertices(const prs_gl33_host* host, const prs_screen_vertex* vertices, int32_t count);
    /* Corners count from the first of the vertices that were added last. */
    void prs_gl33_queue_fan(const prs_gl33_host* host, const int16_t* corners, int32_t count);
    /* prs_faces, from one to before another, in bytes. */
    void prs_gl33_queue_faces(const prs_gl33_host* host, const int16_t* faces, int32_t size, int32_t corners,
                              int32_t face_size, int32_t begin, int32_t end);

    /* Pictures and lines on the screen. */
    typedef struct
    {
        float x, y, w, h;
    } prs_gl33_rect;

    typedef struct
    {
        prs_gl33_picture picture;
        uint32_t colors[4]; /* top left, top right, bottom right, bottom left */
        prs_uv top_left, top_right, bottom_left;
    } prs_gl33_flat;

    typedef struct prs_gl33_flat_vertex
    {
        float x, y, z, w, u, v;
        uint32_t color;
    } prs_gl33_flat_vertex;

    typedef struct
    {
        float x, y, z, rhw;
        uint32_t color;
    } prs_gl33_line_end;

    typedef struct
    {
        prs_vec3 center;
        float rhw;
        float width, height; /* of a half */
        uint32_t color;
        bool has_alpha_fog;
    } prs_gl33_decal;

    void prs_gl33_draw_2d(const prs_gl33_host* host, const prs_gl33_flat* flat, const prs_gl33_rect* rect,
                          const prs_gl33_rect* clip, prs_gl33_size window);
    /* offset, two numbers or null, is added after clipping. */
    void prs_gl33_draw_poly(const prs_gl33_host* host, prs_gl33_picture picture, const prs_gl33_flat_vertex* vertices,
                            int32_t count, const prs_gl33_rect* clip, const float* offset);
    void prs_gl33_draw_line(const prs_gl33_host* host, prs_gl33_picture picture, const prs_gl33_line_end ends[2],
                            bool is_dotted, const prs_gl33_rect* clip);
    void prs_gl33_draw_decal(const prs_gl33_host* host, prs_gl33_picture picture, const prs_gl33_decal* decal,
                             prs_gl33_size window);
    /* With the current picture. */
    void prs_gl33_draw_point(const prs_gl33_host* host, const prs_screen_vertex* point);
    void prs_gl33_draw_test_pattern(const prs_gl33_host* host, const char* name, size_t size);

#ifdef __cplusplus
}
#endif
