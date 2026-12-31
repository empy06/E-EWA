#pragma once

// A scene, camera and landscape for the functions that ask them for a few numbers. Their
// constructors need the configuration and models of the game, so the objects are only memory, and
// what is used gets set, also where it is private.

#include "render_math.hpp"

#include <Poseidon/Graphics/Core/TLVertex.hpp>
#include <Poseidon/World/Scene/Camera/Camera.hpp>
#include <Poseidon/World/Scene/Scene.hpp>
#include <Poseidon/World/Terrain/Landscape.hpp>

#include <cstdlib>

namespace Oracle
{
// An explicit instantiation may name private members.
template <class Tag, auto Member>
struct Expose
{
    friend auto Get(Tag) { return Member; }
};

#define ORACLE_EXPOSE(Name, Member) \
    struct Name                     \
    {                               \
        friend auto Get(Name);      \
    };                              \
    template struct Expose<Name, Member>;

ORACLE_EXPOSE(CameraNear, &Camera::_cNear)
ORACLE_EXPOSE(CameraFar, &Camera::_cFar)
ORACLE_EXPOSE(CameraUserDir, &Camera::_userClipDir)
ORACLE_EXPOSE(CameraUserVal, &Camera::_userClipVal)
ORACLE_EXPOSE(CameraUser, &Camera::_userClip)
ORACLE_EXPOSE(CameraInvTrans, &Camera::_camInvTrans)
ORACLE_EXPOSE(CameraScaledInv, &Camera::_scaledInvTransform)
ORACLE_EXPOSE(SceneCamera, &Scene::_camera)
ORACLE_EXPOSE(SceneLandscape, &Scene::_landscape)
ORACLE_EXPOSE(CameraProjection, &Camera::_projection)
ORACLE_EXPOSE(CameraScale, &Camera::_scale)
ORACLE_EXPOSE(CameraInvScale, &Camera::_invScale)
ORACLE_EXPOSE(CameraInvLeft, &Camera::_invCLeft)
ORACLE_EXPOSE(LandMask, &Landscape::_terrainRangeMask)
ORACLE_EXPOSE(LandGridSize, &Landscape::_terrainGrid)
ORACLE_EXPOSE(LandInvGrid, &Landscape::_invTerrainGrid)
ORACLE_EXPOSE(LandData, &Landscape::_data)

template <class T>
T& Memory()
{
    static T* object = static_cast<T*>(calloc(1, sizeof(T)));
    return *object;
}

inline Camera& ScriptCamera(Script& script)
{
    Camera& camera = Memory<Camera>();
    camera.*Get(CameraNear{}) = script.Float();
    camera.*Get(CameraFar{}) = script.Float();
    camera.*Get(CameraUserDir{}) = Vector(script);
    camera.*Get(CameraUserVal{}) = script.Float();
    camera.*Get(CameraUser{}) = script.Flag();
    return camera;
}

// 5 by 5 heights, every 10 meters.
inline Landscape& ScriptLandscape(Script& script)
{
    Landscape& land = Memory<Landscape>();
    // Points with a number from 0 to 7 are inside, and those from 5 are 0 high.
    land.*Get(LandMask{}) = 7;
    land.*Get(LandGridSize{}) = 10;
    land.*Get(LandInvGrid{}) = 1.0f / 10;
    auto& heights = land.*Get(LandData{});
    heights.Dim(9, 9);
    for (int z = 0; z < 9; z++)
    {
        for (int x = 0; x < 9; x++)
        {
            heights(x, z) = x < 5 && z < 5 ? script.Float() : 0;
        }
    }
    return land;
}

// A table as the camera sees it. The counterpart of Screen in src/ops/render/mesh.rs.
inline void FillScreen(TLVertexTable& table, Script& script, const Camera& camera, int count)
{
    for (int i = 0; i < count; i++)
    {
        const Vector3 point = Vector(script);
        const int index = table.AddPos();
        table.SetTransPosA(index, point);
        table.SetClip(index, NeedsClipping(point, camera) | (script.Bits() & ClipHints));
        TLVertex& vertex = table.SetVertex(index);
        vertex.color = PackedColor(static_cast<DWORD>(script.Bits()));
        vertex.specular = PackedColor(static_cast<DWORD>(script.Bits()));
        const auto uv = script.Floats<4>();
        vertex.t0.u = uv[0];
        vertex.t0.v = uv[1];
        vertex.t1.u = uv[2];
        vertex.t1.v = uv[3];
    }
}

inline void DumpScreen(Dump& out, const TLVertexTable& table)
{
    out.Int("vertices", table.NVertex());
    for (int i = 0; i < table.NVertex(); i++)
    {
        const TLVertex& vertex = table.GetVertex(i);
        Computed(out, "point", table.TransPosA(i));
        out.Int("flags", table.Clip(i));
        out.Int("color", static_cast<uint32_t>(static_cast<DWORD>(vertex.color)));
        out.Int("color", static_cast<uint32_t>(static_cast<DWORD>(vertex.specular)));
        const float uv[] = {vertex.t0.u, vertex.t0.v, vertex.t1.u, vertex.t1.v};
        Computed(out, "uv", uv, 4);
    }
}
} // namespace Oracle
