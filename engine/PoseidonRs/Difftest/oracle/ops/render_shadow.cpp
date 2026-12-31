#include "render.hpp"

#include <Poseidon/Graphics/Shadow/ShadowMath.hpp>

#include <vector>

using namespace Poseidon::shadow;
using Oracle::Computed;
using Oracle::Dump;
using Oracle::Script;

// Braces read the numbers of a script from left to right; the arguments of a call might not.

static Vec3 Vector(Script& script)
{
    return Vec3{script.Float(), script.Float(), script.Float()};
}

static Vec3 Direction(Script& script)
{
    switch (script.Choice(14))
    {
        case 0:
            return {0.0f, -1.0f, 0.0f};
        case 1:
            return {0.0f, 1.0f, 0.0f};
        case 2:
            return {0.0f, 0.0f, 1.0f};
        case 3:
            return {1.0f, 0.0f, 0.0f};
        case 4:
        case 5:
        {
            const Vec3 v = Vector(script);
            return {v.x * 0.15f, -1.0f, v.z * 0.15f};
        }
        default:
            return Vector(script);
    }
}

static void DumpVector(Dump& out, const char* key, const Vec3& v)
{
    const float values[] = {v.x, v.y, v.z};
    Computed(out, key, values, 3);
}

static void DumpMatrix(Dump& out, const char* key, const Mat4& m)
{
    Computed(out, key, m.m.data(), m.m.size());
}

static void DumpCorners(Dump& out, const char* key, const std::array<Vec3, 8>& corners)
{
    for (const Vec3& corner : corners)
    {
        DumpVector(out, key, corner);
    }
}

static void DumpFit(Dump& out, const OrthoFit& fit)
{
    DumpMatrix(out, "fit", fit.proj);
    DumpVector(out, "min", fit.minB);
    DumpVector(out, "max", fit.maxB);
}

struct Light
{
    Vec3 sunDir;
    Vec3 up;
    int resolution;
    float zPad;

    explicit Light(Script& script)
    {
        sunDir = Direction(script);
        up = Direction(script);
        resolution = script.Int();
        zPad = script.Float();
    }
};

struct CameraBasis
{
    Vec3 position, forward, right, up;
    float tanHalfX, tanHalfY;

    explicit CameraBasis(Script& script)
    {
        position = Vector(script);
        forward = Direction(script);
        right = Direction(script);
        up = Direction(script);
        tanHalfX = script.Float();
        tanHalfY = script.Float();
    }
};

static void Vectors(Script& script, Dump& out)
{
    const Vec3 a = Vector(script);
    const Vec3 b = Vector(script);
    const float t = script.Float();
    const float numbers[] = {Dot(a, b), Length(a)};
    Computed(out, "numbers", numbers, 2);
    DumpVector(out, "cross", Cross(a, b));
    DumpVector(out, "normalize", Normalize(a));
    DumpVector(out, "lerp", Lerp(a, b, t));
    DumpVector(out, "min", Min(a, b));
    DumpVector(out, "max", Max(a, b));
}

static void Matrices(Mat4& last, Script& script, Dump& out)
{
    Mat4 m;
    m.m = script.Floats<16>();
    const Vec3 p = Vector(script);
    DumpMatrix(out, "product", Mul(last, m));
    DumpMatrix(out, "inverse", Inverse(m));
    DumpMatrix(out, "inverse of last", Inverse(last));
    const Vec4 v = Transform(m, {p.x, p.y, p.z, script.Float()});
    const float values[] = {v.x, v.y, v.z, v.w};
    Computed(out, "transform", values, 4);
    DumpVector(out, "point", TransformPoint(last, p));
    DumpMatrix(out, "translate", Translate(p));
    DumpMatrix(out, "relative", ToCameraRelative(last, p));
    if (script.Flag())
    {
        last = m;
    }
}

static void Views(Mat4& last, Script& script, Dump& out)
{
    const Vec3 eye = Vector(script);
    const Vec3 center = Vector(script);
    const Mat4 view = LookAt(eye, center, Direction(script));
    const auto box = script.Floats<6>();
    const Mat4 ortho = Ortho(box[0], box[1], box[2], box[3], box[4], box[5]);
    const auto lens = script.Floats<4>();
    const Mat4 perspective = Perspective(lens[0], lens[1], lens[2], lens[3]);
    DumpMatrix(out, "look at", view);
    DumpMatrix(out, "ortho", ortho);
    DumpMatrix(out, "perspective", perspective);
    last = script.Flag() ? Inverse(Mul(perspective, view)) : Mul(ortho, view);
    DumpMatrix(out, "last", last);
}

static void Splits(Script& script, Dump& out)
{
    const float nearD = script.Float();
    const float farD = script.Float();
    // 0 counts as 1.
    const int n = script.Choice(12);
    const std::vector<float> splits = CascadeSplits(nearD, farD, n, script.Float());
    Computed(out, "splits", splits.data(), splits.size());
    out.Int("cascade", SelectCascade(script.Float(), splits.data(), static_cast<int>(splits.size())));
}

static void Frustum(const Mat4& last, Script& script, Dump& out)
{
    const std::array<Vec3, 8> corners = FrustumCornersWS(last);
    DumpCorners(out, "corner", corners);
    const auto t = script.Floats<2>();
    const std::array<Vec3, 8> slice = SliceFrustum(corners, t[0], t[1]);
    DumpCorners(out, "slice", slice);
    const BoundingSphere sphere = FrustumBoundingSphere(slice);
    DumpVector(out, "center", sphere.center);
    Computed(out, "radius", sphere.radius);
    const Light light(script);
    DumpMatrix(out, "light",
               ComputeCascadeLightVP(light.sunDir, light.up, last, t[0], t[1], light.resolution, light.zPad));
}

static void Fits(Script& script, Dump& out)
{
    const Vec3 sun = Direction(script);
    const Mat4 view = LightView(sun, Direction(script));
    DumpMatrix(out, "view", view);
    const int count = script.Choice(10);
    script.Choice(4); // how large the script made the numbers
    std::vector<Vec3> points;
    for (int i = 0; i < count; i++)
    {
        points.push_back(Vector(script));
    }
    const OrthoFit fit = FitOrtho(view, points.data(), count);
    DumpFit(out, fit);
    DumpFit(out, SnapToTexelGrid(fit, script.Int()));
    const Vec3 center = Vector(script);
    const float radius = script.Float();
    const int resolution = script.Int();
    DumpFit(out, FitOrthoSphere(view, center, radius, resolution, script.Float()));
}

static void DumpUV(Dump& out, const Mat4& lightVP, const Vec3& p)
{
    const ShadowUV place = WorldToShadowUV(lightVP, p);
    const float values[] = {place.u, place.v, place.depth};
    Computed(out, "uv", values, 3);
    out.Int("in map", place.inMap);
}

static void Places(const Mat4& last, Script& script, Dump& out)
{
    const Vec3 normal = Direction(script);
    const Vec3 light = Direction(script);
    const Bias bias = ShadowBias(normal, light, script.Float());
    const float values[] = {bias.depthBias, bias.normalOffset};
    Computed(out, "bias", values, 2);
    DumpUV(out, last, Vector(script));
    DumpUV(out, last, Vector(script));
    const auto uv = script.Floats<3>();
    DumpVector(out, "world", ShadowUVToWorld(last, uv[0], uv[1], uv[2]));
}

static void Raster(Mat4& last, Script& script, Dump& out)
{
    script.Choice(4); // how large the script made the numbers
    std::vector<Tri> tris(script.Choice(7));
    std::vector<Vec3> points;
    for (Tri& tri : tris)
    {
        tri = Tri{Vector(script), Vector(script), Vector(script)};
        points.insert(points.end(), {tri.a, tri.b, tri.c});
    }
    if (script.Choice(4) > 0)
    {
        const Vec3 sun = Direction(script);
        const Mat4 view = LightView(sun, Direction(script));
        last = Mul(FitOrtho(view, points.data(), static_cast<int>(points.size())).proj, view);
    }
    const DepthMap map = CpuRasterDepth(tris.data(), static_cast<int>(tris.size()), last, script.Choice(66) - 1);
    out.Int("width", map.w);
    out.Int("height", map.h);
    for (size_t i = 0; i < map.depth.size(); i += 64)
    {
        Computed(out, "depth", map.depth.data() + i, std::min<size_t>(64, map.depth.size() - i));
    }
    for (int i = 0; i < 6; i++)
    {
        const Vec3 p = Vector(script);
        const float bias = script.Float();
        Computed(out, "light", SampleShadow(map, last, p, bias, script.Choice(8) - 2));
    }
}

static void Cascades(Script& script, Dump& out)
{
    const CameraBasis camera(script);
    CascadeBuildParams params;
    params.camPos = camera.position;
    params.forward = camera.forward;
    params.right = camera.right;
    params.up = camera.up;
    params.tanHalfX = camera.tanHalfX;
    params.tanHalfY = camera.tanHalfY;
    params.nearD = script.Float();
    params.farD = script.Float();
    params.sunDir = Direction(script);
    params.count = script.Int();
    params.distanceCoef = script.Float();
    params.splitCoef = script.Float();
    params.resolution = script.Int();
    params.zPad = script.Float();
    params.omniCount = script.Int();
    for (float& coef : params.omniCoef)
    {
        coef = script.Float();
    }
    for (const CascadeSet& set : {BuildShadowCascadesTiered(params), BuildShadowCascades(params)})
    {
        out.Int("count", set.count);
        out.Int("omni count", set.omniCount);
        for (const Mat4& m : set.camRelVP)
        {
            DumpMatrix(out, "light", m);
        }
        // C++ leaves some of these alone; the oracle is compiled so that they are 0.
        Computed(out, "splits", set.splitViewDist, 4);
        Computed(out, "radii", set.omniRadius, 4);
        for (int i = 0; i < 4; i++)
        {
            const auto at = script.Floats<2>();
            out.Int("tier",
                    SelectShadowTier(at[0], at[1], set.omniRadius, set.omniCount, set.splitViewDist, set.count));
        }
    }
}

static void World(Script& script, Dump& out)
{
    const CameraBasis camera(script);
    const auto range = script.Floats<2>();
    const std::array<Vec3, 8> corners = CameraFrustumCornersWorld(
        camera.position, camera.forward, camera.right, camera.up, camera.tanHalfX, camera.tanHalfY, range[0], range[1]);
    DumpCorners(out, "corner", corners);
    const auto t = script.Floats<2>();
    const Light light(script);
    DumpMatrix(out, "world",
               CascadeLightVPWorld(corners, t[0], t[1], light.sunDir, light.up, light.resolution, light.zPad));
    const Vec3 position = Vector(script);
    DumpMatrix(
        out, "stable",
        CascadeLightVPStable(corners, t[0], t[1], light.sunDir, light.up, light.resolution, light.zPad, position));
    DumpMatrix(out, "omni",
               OmniSphereLightVP(position, script.Float(), light.sunDir, light.up, light.resolution, light.zPad));
}

static void Weights(Script& script, Dump& out)
{
    const int special = script.Int();
    const int skip = script.Int();
    const int alpha = script.Int();
    out.Int("mode", static_cast<int>(ClassifyShadowCaster(special, skip, alpha)));
    const auto at = script.Floats<3>();
    Computed(out, "blend", CascadeBlendWeight(at[0], at[1], at[2]));
    Computed(out, "fade", ShadowFarFade(at[0], at[1], at[2]));
}

ORACLE_OP(render_shadow)
{
    // Left by one step for the next.
    Mat4 last = Identity();
    Oracle::Play(in,
                 [&](Script& script)
                 {
                     const int kind = script.Choice(11);
                     out.Int("step", kind);
                     switch (kind)
                     {
                         case 0:
                             return Vectors(script, out);
                         case 1:
                             return Matrices(last, script, out);
                         case 2:
                             return Views(last, script, out);
                         case 3:
                             return Splits(script, out);
                         case 4:
                             return Frustum(last, script, out);
                         case 5:
                             return Fits(script, out);
                         case 6:
                             return Places(last, script, out);
                         case 7:
                             return Raster(last, script, out);
                         case 8:
                             return Cascades(script, out);
                         case 9:
                             return World(script, out);
                         default:
                             return Weights(script, out);
                     }
                 });
}
