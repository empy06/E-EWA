#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

    /* OcclusionPoly pure math (engine/PoseidonRs/World/src/terrain.rs). */
    bool prs_occ_poly_clip_plane(const float* src_verts, size_t src_n, float nx, float ny, float nz, float d,
                                 float* dst_verts, size_t dst_cap, size_t* dst_n);
    void prs_occ_poly_clip(float* verts, size_t* n, size_t cap, float c_near, float c_far, uint32_t clip_flags);
    void prs_occ_poly_perspective(float* verts, size_t n);
    void prs_occ_poly_transform(float* verts, size_t n, const float* m);
    void prs_occ_poly_sum_xy_volume(const float* verts, size_t n, float* volume, float* cov);
    void prs_occ_poly_sum_cross_products(const float* verts, size_t n, float* sum);
    void prs_occ_poly_sum_positions(const float* verts, size_t n, float* sum, int32_t* count);

    /* Occlusion Z-buffer math (signed 8-bit, column-major x * h + y). */
    void prs_occ_clear(int8_t* data, size_t len);
    void prs_occ_render_span(int8_t* col, size_t buf_len, size_t y_beg, size_t height, int8_t z);
    void prs_occ_render_projected_poly(int8_t* data, size_t w, size_t h, float w2, float h2, const float* verts,
                                       size_t n);
    void prs_occ_render_tri(int8_t* data, size_t w, size_t h, float w2, float h2, const float* vip, const float* vlp,
                            const float* vrp);
    bool prs_occ_test_rect(const int8_t* col, size_t buf_h, size_t rect_w, size_t rect_h, int8_t max_z);
    bool prs_occ_test_projected_bbox(const int8_t* data, size_t w, size_t h, float w2, float h2, float min_x,
                                     float min_y, float min_z, float max_x, float max_y, float max_z);
    bool prs_occ_test_point(const int8_t* data, size_t w, size_t h, float w2, float h2, float px, float py, float pz);
    float prs_occ_sample_coverage(const int8_t* data, size_t w, size_t h, int32_t x, int32_t y, int32_t size_x,
                                  int32_t size_y, int8_t nearest_z);

    /* Geography & visibility leaf math (engine/PoseidonRs/World/src/terrain.rs). */
    int32_t prs_calculate_gradient(float gradient);
    float prs_max_gradient(float grad_x, float grad_z);
    uint8_t prs_sensor_set_visibility(float vis);
    int32_t prs_avoid_steep_change(int32_t val, int32_t x, bool* some_change);
    int32_t prs_cmp_mountains(float v0_y, float v1_y);
    float prs_sensor_unimportance(float visible_size, float from_x, float from_y, float from_z, float to_x, float to_y,
                                  float to_z);

    /* Landscape bump & cell height interpolation (engine/PoseidonRs/World/src/terrain.rs). */
    typedef struct PrsSurfaceYResult
    {
        float y;
        float dx;
        float dy;
    } PrsSurfaceYResult;

    float prs_calculate_bump(float bump00, float bump01, float bump10, float bump11, float x_frac, float z_frac,
                             float roughness, float bumpy);
    PrsSurfaceYResult prs_surface_y_cell(float y00, float y01, float y10, float y11, float x_in, float z_in,
                                         float inv_terrain_grid);

    /* Landscape LOD & geometry pure math (engine/PoseidonRs/World/src/terrain.rs). */
    typedef struct PrsLodThresholds
    {
        float near_dist;
        float mid_dist;
    } PrsLodThresholds;

    typedef struct PrsLodVec3
    {
        float x;
        float y;
        float z;
    } PrsLodVec3;

    typedef struct PrsHeightDerivatives
    {
        float dx;
        float dz;
    } PrsHeightDerivatives;

    int32_t prs_compute_segment_lod(int32_t seg_x_beg, int32_t seg_z_beg, float cam_x, float cam_z, float land_grid,
                                    int32_t max_n);
    PrsLodThresholds prs_compute_lod_thresholds(float land_grid, int32_t max_n);
    int32_t prs_compute_lod_stride(int32_t lod_level, int32_t subdivision_level);
    int32_t prs_compute_effective_subdiv_count(int32_t subdivision_level, int32_t lod_level);
    int32_t prs_compute_vertex_count(int32_t seg_size, int32_t subdivision_level, int32_t lod_level);
    int32_t prs_align_to_segment_beg(int32_t coord);
    int32_t prs_align_to_segment_end(int32_t coord);
    int32_t prs_estimate_cache_size(float horizont_z, float land_grid);
    PrsLodVec3 prs_compute_terrain_normal(float x_delta, float z_delta, float terrain_grid, int32_t lod_stride);
    float prs_short_to_height_lod(int16_t val);
    int16_t prs_height_to_short_lod(float val);
    float prs_interpolate_height(float x_in, float z_in, float y00, float y01, float y10, float y11);
    PrsHeightDerivatives prs_interpolate_height_derivatives(float x_in, float z_in, float y00, float y01, float y10,
                                                            float y11, float inv_terrain_grid);

    /* Road link & pathfinding leaf math (engine/PoseidonRs/World/src/terrain.rs). */
    PrsLodVec3 prs_road_link_center(const float* positions, size_t count);
    float prs_road_link_nearest_connection_dist2(const float* positions, size_t count, float pos_x, float pos_y,
                                                 float pos_z);
    float prs_road_cost(float fx, float fy, float fz, float tx, float ty, float tz);
    float prs_road_heur(float fx, float fy, float fz, float tx, float ty, float tz);

    typedef struct PrsRoadListCell
    {
        int32_t x;
        int32_t z;
    } PrsRoadListCell;

    PrsRoadListCell prs_select_road_list_cell(float x, float z, float inv_land_grid, int32_t land_range_mask);

#ifdef __cplusplus
}
#endif
