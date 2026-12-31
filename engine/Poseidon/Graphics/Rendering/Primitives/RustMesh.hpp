#pragma once

// Vectors, matrices and arrays of vertices as Rust sees them, which has the same layout for them.

#include <PoseidonRs/Render.h>

#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Graphics/Core/TLVertex.hpp>
#include <Poseidon/Graphics/Rendering/Primitives/Poly.hpp>
#include <Poseidon/World/Entities/Vehicles/Plane.hpp>
#include <Poseidon/World/Scene/Camera/Camera.hpp>

#include <cstddef>
#include <type_traits>

namespace Poseidon::Rust
{

static_assert(sizeof(Vector3) == sizeof(prs_vec3) && sizeof(Matrix4) == sizeof(prs_transform));
static_assert(sizeof(UVPair) == sizeof(prs_uv) && sizeof(TLVertex) == sizeof(prs_screen_vertex));
static_assert(offsetof(TLVertex, color) == offsetof(prs_screen_vertex, color));
static_assert(offsetof(TLVertex, t0) == offsetof(prs_screen_vertex, t0));
static_assert(std::is_same_v<ClipFlags, uint32_t> && std::is_same_v<VertexIndex, int16_t>);
static_assert(sizeof(prs_new_polygon::corners) == MaxPoly * sizeof(VertexIndex));

inline const prs_vec3* Same(const Vector3* points)
{
    return reinterpret_cast<const prs_vec3*>(points);
}
inline prs_vec3* Same(Vector3* points)
{
    return reinterpret_cast<prs_vec3*>(points);
}
inline prs_vec3 Same(Vector3Par v)
{
    return {v.X(), v.Y(), v.Z()};
}
inline Vector3 Same(const prs_vec3& v)
{
    return Vector3(v.x, v.y, v.z);
}
inline const prs_uv* Same(const UVPair* uv)
{
    return reinterpret_cast<const prs_uv*>(uv);
}
inline const prs_transform* Same(const Matrix4* matrix)
{
    return reinterpret_cast<const prs_transform*>(matrix);
}

// The points of a polygon.
inline prs_polygon Polygon(const PolyVertices& poly, const VertexTable& mesh)
{
    const int count = mesh.NPos();
    return {poly.GetVertexList(), poly.N(), count > 0 ? Same(&mesh.Pos(0)) : nullptr, count};
}

// Without the flags, whose array is private.
inline prs_vertices Vertices(const VertexTable& mesh)
{
    const int count = mesh.NPos();
    if (count <= 0)
    {
        return {};
    }
    return {Same(&mesh.Pos(0)), Same(&mesh.Norm(0)), nullptr, Same(&mesh.UV(0)), count};
}

inline prs_frustum Frustum(const Camera& camera)
{
    return {
        camera.ClipNear(), camera.ClipFar(), {Same(camera.UserClipDir()), camera.UserClipVal()}, camera.IsUserClip()};
}

} // namespace Poseidon::Rust
