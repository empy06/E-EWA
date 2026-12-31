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

    /* --- Shaders and their constants: EngineGL33_Shaders.cpp, EngineGL33_Material.cpp ---
     *
     * "sun" is where the sun is, for water; null if there is no scene. Setting constants uploads them. */

    /* A Poseidon::FrameState. */
    typedef struct
    {
        float view[4][4], projection[4][4], view_projection[4][4];
        float camera[3];
        float viewport[4];
        float fog[4];
        float fog_color[4];
        float sun_direction[4];
        bool sun_enabled;
    } prs_gl33_frame;

    typedef struct
    {
        prs_transform inverse, projection; /* of the camera */
        prs_vec3 camera;
        int32_t width, height;
        float fog_start, fog_end;
        prs_color fog_color;
        prs_vec3 sun_direction;
        bool sun_enabled;
    } prs_gl33_view;

    typedef struct
    {
        uint32_t texture;
        int32_t resolution, cascades, spheres;
        float matrices[4][16];
        float distances[4];
        float camera_direction[3];
        float sun, darkness, fade_range, bias;
    } prs_gl33_shadow_map;

    typedef struct
    {
        prs_color diffuse, ambient; /* of the sun */
        float night;
        float camera[3];
    } prs_gl33_material_light;

    /* What belonged to the last EngineGL33 is forgotten. */
    void prs_gl33_new_engine(prs_gl33* gl);

    void prs_gl33_set_shader_overrides(prs_gl33* gl, const char* folder, size_t size);
    void prs_gl33_init_vertex_shaders(prs_gl33* gl);
    /* The file with the linked programs is in cache_folder, which ends with a separator. */
    void prs_gl33_init_pixel_shaders(prs_gl33* gl, const char* cache_folder, size_t size, prs_color fog);
    void prs_gl33_deinit_vertex_shaders(prs_gl33* gl);
    void prs_gl33_deinit_pixel_shaders(prs_gl33* gl);

    /* A VertexShaderID, which reads this vertex array. */
    void prs_gl33_select_vertex_shader(prs_gl33* gl, uint8_t shader, uint32_t array, const prs_vec3* sun);
    /* A PixelShaderID. */
    void prs_gl33_select_pixel_shader(prs_gl33* gl, uint8_t shader, const prs_vec3* sun);
    uint8_t prs_gl33_vertex_shader(const prs_gl33* gl);

    void prs_gl33_frame_state(const prs_gl33_view* view, prs_gl33_frame* result);

    void prs_gl33_flush_vertex_constants(prs_gl33* gl);
    void prs_gl33_flush_pixel_constants(prs_gl33* gl);
    /* A PSConstants::Slot and four numbers. */
    void prs_gl33_set_pixel_constant(prs_gl33* gl, size_t slot, const float* values);
    void prs_gl33_set_fog_color(prs_gl33* gl, prs_color color);
    void prs_gl33_set_screen_size(prs_gl33* gl, int32_t width, int32_t height);
    void prs_gl33_set_frame(prs_gl33* gl, const prs_gl33_frame* frame);
    /* Matrices are 16 numbers. */
    void prs_gl33_set_projection(prs_gl33* gl, const float* projection);
    void prs_gl33_set_fog(prs_gl33* gl, const float* fog); /* that of a frame */
    void prs_gl33_set_world(prs_gl33* gl, const float* matrix);
    void prs_gl33_set_instances(prs_gl33* gl, const float* matrices, int32_t count);
    /* EngineGL33::TexGenMode, and the time in seconds. */
    void prs_gl33_set_tex_gen(prs_gl33* gl, uint8_t mode, float time);
    void prs_gl33_set_shadow_map(prs_gl33* gl, const prs_gl33_shadow_map* map); /* null: no shadows */
    void prs_gl33_set_grass(prs_gl33* gl, const float* parameters);             /* four */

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

    /* sampler is that of unit 0. False if nothing was drawn. */
    bool prs_gl33_apply_gamma(prs_gl33* gl, float gamma, int32_t width, int32_t height, uint32_t sampler);
    void prs_gl33_destroy_gamma(prs_gl33* gl);

#ifdef __cplusplus
}
#endif
