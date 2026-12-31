//! Shadow map arithmetic: `engine/Poseidon/Graphics/Shadow/ShadowMath.cpp`.
//!
//! The world is right-handed, vectors are columns, and matrices are stored column by column, as
//! GLSL wants them. x and y of the clip cube go from -1 to 1 and z from 0 to 1: 0 is nearest to
//! the light. Views look along -z.

mod cascade;
mod fit;
mod map;
mod math;

pub use cascade::{
    build_shadow_cascades, build_shadow_cascades_tiered, camera_frustum_corners_world,
    cascade_blend_weight, cascade_light_vp_stable, cascade_light_vp_world, cascade_splits,
    compute_cascade_light_vp, omni_sphere_light_vp, select_cascade, select_shadow_tier,
    shadow_far_fade, to_camera_relative, Camera, CascadeBuildParams, CascadeSet, LightFit,
    MAX_CASCADES,
};
pub use fit::{
    fit_ortho, fit_ortho_sphere, frustum_bounding_sphere, frustum_corners_ws, light_view,
    slice_frustum, snap_to_texel_grid, BoundingSphere, Corners, OrthoFit,
};
pub use map::{
    classify_shadow_caster, cpu_raster_depth, raster_depth_into, sample_shadow, shadow_bias,
    shadow_uv_to_world, world_to_shadow_uv, Bias, CasterMode, DepthMap, ShadowUv, Tri,
};
pub use math::{Mat4, Vec3, Vec4};

#[cfg(test)]
mod tests;
