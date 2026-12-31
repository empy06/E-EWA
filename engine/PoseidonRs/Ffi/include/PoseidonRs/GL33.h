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

    /* What to draw for some sections. The count is 0 if there is nothing. */
    typedef struct prs_gl33_mesh_range
    {
        uint32_t array;
        int32_t first, count;
    } prs_gl33_mesh_range;

    /* Null without vertices, or if OpenGL fails. Either goes to prs_gl33_delete_shape_buffer. */
    prs_gl33_shape_buffer* prs_gl33_new_shape_buffer(prs_gl33* gl, const prs_gl33_shape* shape, bool dynamic);
    void prs_gl33_delete_shape_buffer(prs_gl33* gl, prs_gl33_shape_buffer* buffer);
    /* Needs only the vertices, and copies them if they have changed or the buffer is dynamic. Returns whether it has.
     */
    bool prs_gl33_update_shape_buffer(const prs_gl33* gl, const prs_gl33_shape_buffer* buffer,
                                      const prs_gl33_shape* shape, bool changed);
    prs_gl33_mesh_range prs_gl33_shape_buffer_range(const prs_gl33_shape_buffer* buffer, int32_t begin, int32_t end);

    /* A texture of 0 leaves the one that is bound. Unit 0 is active afterwards. */
    void prs_gl33_bind_mesh(prs_gl33* gl, uint32_t array, uint32_t texture0, uint32_t texture1);
    void prs_gl33_draw_mesh(const prs_gl33* gl, int32_t first, int32_t count, int32_t instances);
    /* With the depth, also clears the stencil. */
    void prs_gl33_clear(const prs_gl33* gl, bool clear_color, uint32_t color, bool depth);

    typedef struct prs_gl33_queue_buffers
    {
        uint32_t vertices, indices, screen_array, mesh_array;
    } prs_gl33_queue_buffers;

    prs_gl33_queue_buffers prs_gl33_new_queue_buffers(prs_gl33* gl, size_t vertex_count, size_t index_count);
    void prs_gl33_delete_queue_buffers(prs_gl33* gl, prs_gl33_queue_buffers buffers);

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
    bool prs_gl33_is_antialiased(const prs_gl33* gl);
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

    /* Draws a map for each light, a matrix of 16 numbers. Returns the texture with all of them, or 0 if there is
     * nothing to draw or OpenGL fails. Changes depth and culling. */
    uint32_t prs_gl33_draw_shadow_maps(prs_gl33* gl, const float (*lights)[16], int32_t count, int32_t resolution,
                                       const prs_gl33_casters* casters);
    /* Draws solid triangles into a map of its own and reads it back, from the bottom to the top. */
    bool prs_gl33_probe_shadow_depth(prs_gl33* gl, const float (*light)[16], const float* vertices, int32_t count,
                                     int32_t resolution, float* depth);
    /* A gray picture of the first map, from the top to the bottom. */
    bool prs_gl33_shadow_map_picture(const prs_gl33* gl, int32_t resolution, int32_t cascades, uint8_t* gray,
                                     size_t size);

#ifdef __cplusplus
}
#endif
