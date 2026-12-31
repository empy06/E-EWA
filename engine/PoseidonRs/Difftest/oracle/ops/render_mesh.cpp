#include "render_scene.hpp"

#include <Poseidon/Graphics/Dummy/TextureDummy.hpp>
#include <Poseidon/Graphics/Rendering/Primitives/Edges.hpp>
#include <Poseidon/Graphics/Rendering/Shape/Shape.hpp>

using namespace Poseidon;
using Oracle::Computed;
using Oracle::Dump;
using Oracle::Script;

namespace Oracle
{
ORACLE_EXPOSE(ShapeVertexToPoint, &Shape::_vertexToPoint)
ORACLE_EXPOSE(ShapePointToVertex, &Shape::_pointToVertex)
ORACLE_EXPOSE(TextureAnimation, &Texture::_inAnimation)
} // namespace Oracle

static void Fill(VertexTable& table, Script& script, int count)
{
    table.ReallocTable(count);
    for (int i = 0; i < count; i++)
    {
        const int like = script.Choice(4) == 0 && i > 0 ? script.Choice(i) : -1;
        const Vector3 position = Oracle::Vector(script), normal = Oracle::Vector(script);
        const auto uv = script.Floats<2>();
        const ClipFlags flags = script.Bits();
        table.SetPos(i) = like >= 0 ? table.Pos(like) + position * 1e-4f : position;
        table.SetNorm(i) = like >= 0 ? table.Norm(like) + normal * 1e-2f : normal;
        table.SetUV(i, like >= 0 ? table.U(like) + uv[0] * 1e-3f : uv[0], like >= 0 ? table.V(like) : uv[1]);
        table.SetClip(i, like >= 0 && script.Flag() ? table.Clip(like) : flags);
    }
}

template <class P>
static void Corners(P& poly, Script& script, int least, int count)
{
    const int n = least + script.Choice(8);
    for (int i = 0; i < n; i++)
    {
        poly.Set(i, script.Choice(count));
    }
    poly.SetN(n);
}

static void DumpPoly(Dump& out, const char* key, const PolyVertices& poly)
{
    out.Int(key, poly.N());
    for (int i = 0; i < poly.N(); i++)
    {
        out.Int(key, poly.GetVertex(i));
    }
}

static void Vertices(Script& script, Dump& out)
{
    VertexTable table;
    const int count = script.Choice(12);
    Fill(table, script, count);
    table.CalculateHints();
    out.Int("any", table.GetOrHints());
    out.Int("all", table.GetAndHints());
    table.CalculateMinMax();
    Computed(out, "min", table.Min());
    Computed(out, "max", table.Max());
    Computed(out, "center", table.BSphereCenter());
    Computed(out, "radius", table.BSphereRadius());
    // Around the center that was there before.
    table.SetMinMax(table.Min(), table.Max(), Oracle::Vector(script), 0);
    table.InvalidateMinMax();
    Vector3 center, minMax[2];
    float radius;
    table.BSphereDynamic(center, radius);
    table.MinMaxDynamic(minMax);
    Computed(out, "center", center);
    Computed(out, "radius", radius);
    Computed(out, "min", minMax[0]);

    AutoArray<VertexIndex> points;
    points.Resize(count);
    for (int i = 0; i < count; i++)
    {
        points[i] = script.Choice(3);
    }
    const int like = count > 0 ? script.Choice(count) : -1;
    Vector3 position = Oracle::Vector(script) * 1e-3f, normal = Oracle::Vector(script) * 1e-2f;
    float u = script.Float() * 1e-3f, v = script.Float() * 1e-3f;
    ClipFlags flags = 0;
    if (like >= 0)
    {
        position += table.Pos(like);
        normal += table.Norm(like);
        u += table.U(like);
        v += table.V(like);
        flags = table.Clip(like);
    }
    const bool withPoints = script.Flag();
    const int point = script.Choice(3);
    const int size = table.NVertex();
    int candidates[4];
    const int candidateCount = count > 0 ? script.Choice(5) : 0;
    for (int i = 0; i < candidateCount; i++)
    {
        candidates[i] = script.Choice(count);
    }
    bool reused;
    out.Int("candidate", table.AddVertex(position, normal, flags, u, v, candidates, candidateCount, reused));
    out.Int("reused", reused);
    table.Resize(size);
    out.Int("found", table.AddVertex(position, normal, flags, u, v, withPoints ? &points : nullptr, point));
    out.Int("size", table.NVertex());
}

static void Polygon(Script& script, Dump& out)
{
    VertexTable table;
    const int count = 3 + script.Choice(6);
    Fill(table, script, count);
    Poly poly;
    poly.Init();
    Corners(poly, script, 1, count);
    static TextureDummy* texture = new TextureDummy;
    if (poly.N() >= 3)
    {
        Computed(out, "normal", poly.GetNormal(table));
        Plane plane;
        poly.CalculateNormal(plane, table);
        Computed(out, "plane", plane.Normal());
        Computed(out, "plane", plane.D());
        plane.SetNormal(Oracle::Vector(script), 0);
        poly.CalculateD(plane, table);
        Computed(out, "plane", plane.D());
        TLVertexTable screen;
        for (int i = 0; i < count; i++)
        {
            screen.SetTransPosA(screen.AddPos(), table.Pos(i));
        }
        out.Int("back", poly.BackfaceCull(screen));
    }
    Computed(out, "area", poly.GetArea(table));
    Computed(out, "area", poly.GetAreaTop(table));
    Computed(out, "area", poly.CalculateArea(table));
    // Its coordinates are those of the table.
    class Plain : public TextureDummy
    {
      public:
        float UToLogical(float u) const override { return u; }
        float VToLogical(float v) const override { return v; }
    };
    static Texture* plain = new Plain;
    poly.SetTexture(plain);
    Computed(out, "uv area", poly.CalculateUVArea(table));
    out.Int("material", poly.GetMaterial(table));
    const Plane plane(Oracle::Vector(script), 0);
    for (int i = 0; i < 4; i++)
    {
        const Vector3 position = Oracle::Vector(script);
        out.Int("inside", poly.InsideFromTop(table, plane, position));
        float height[3] = {};
        out.Int("inside", poly.InsideFromTop(table, plane, position, height, height + 1, height + 2));
        Computed(out, "height", height, 3);
        Computed(out, "distance", poly.DistanceFromTop(table, position));
    }
    // An animated texture.
    const int frames = 1 + script.Choice(5);
    float phase = script.Float();
    if (!(phase > -0.9f && phase < 1.9f))
    {
        phase = 0;
    }
    AnimatedTexture* animation = new AnimatedTexture(nullptr);
    for (int i = 0; i < frames; i++)
    {
        animation->Add(new Plain);
    }
    texture->*Get(Oracle::TextureAnimation{}) = animation;
    poly.SetTexture(texture);
    poly.AnimateTexture(phase);
    int shown = -1;
    for (int i = 0; i < frames; i++)
    {
        if ((*animation)[i] == poly.GetTexture())
        {
            shown = i;
        }
    }
    out.Int("frame", shown);
}

static void FillScreen(TLVertexTable& table, Script& script, const Camera& camera, int count)
{
    for (int i = 0; i < count; i++)
    {
        const Vector3 point = Oracle::Vector(script);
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

static void DumpScreen(Dump& out, const TLVertexTable& table)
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

static void Clip(Script& script, Dump& out)
{
    const Camera& camera = Oracle::ScriptCamera(script);
    TLVertexTable table;
    const int count = 3 + script.Choice(5);
    FillScreen(table, script, camera, count);
    // Two polygons, because the second may share vertices with the first.
    for (int i = 0; i < 2; i++)
    {
        PolyVertices poly;
        Corners(poly, script, 1, count);
        const ClipFlags planes = script.Choice(4) == 0 ? script.Choice(128) : 0x7f;
        if (script.Flag())
        {
            if (planes)
            {
                poly.Clip(table, camera, planes);
            }
        }
        else
        {
            poly.CheckClip(table, camera, planes);
        }
        DumpPoly(out, "corner", poly);
    }
    DumpScreen(out, table);
}

static void Split(Script& script, Dump& out)
{
    Camera& camera = Oracle::ScriptCamera(script);
    TLVertexTable table;
    const int count = 3 + script.Choice(5);
    FillScreen(table, script, camera, count);
    PolyVertices poly, inside, outside;
    Corners(poly, script, 1, count);
    const Vector3 normal = Oracle::Vector(script);
    const float d = script.Float();
    poly.Split(table, inside, outside, normal, d);
    DumpPoly(out, "inside", inside);
    DumpPoly(out, "outside", outside);
    camera.*Get(Oracle::CameraInvTrans{}) = Oracle::Transform(script);
    camera.*Get(Oracle::CameraScaledInv{}) = Oracle::Transform(script);
    Scene& scene = Oracle::Memory<Scene>();
    scene.*Get(Oracle::SceneCamera{}) = &camera;
    scene.*Get(Oracle::SceneLandscape{}) = &Oracle::ScriptLandscape(script);
    // What was cut may lie anywhere.
    inside.FitToLandscape(table, scene, script.Float());
    DumpScreen(out, table);
}

static void SplitShape(Script& script, Dump& out)
{
    Shape shape;
    const int count = 3 + script.Choice(5);
    Fill(shape, script, count);
    PolyVertices poly, inside, outside;
    Corners(poly, script, 1, count);
    if (script.Flag())
    {
        const Matrix4 toWorld = Oracle::Transform(script);
        const Vector3 normal = Oracle::Vector(script);
        poly.Split(toWorld, shape, inside, outside, normal, script.Float());
    }
    else
    {
        const auto line = script.Floats<3>();
        poly.SplitUV(shape, inside, outside, line[0], line[1], line[2]);
    }
    DumpPoly(out, "inside", inside);
    DumpPoly(out, "outside", outside);
    for (int i = count; i < shape.NVertex(); i++)
    {
        Computed(out, "position", shape.Pos(i));
        Computed(out, "normal", shape.Norm(i));
        const float uv[] = {shape.U(i), shape.V(i)};
        Computed(out, "uv", uv, 2);
        out.Int("flags", shape.Clip(i));
    }
}

static void Edges(Script& script, Dump& out)
{
    Shape shape;
    const int points = 3 + script.Choice(8);
    auto& toPoint = shape.*Get(Oracle::ShapeVertexToPoint{});
    toPoint.Resize(points);
    (shape.*Get(Oracle::ShapePointToVertex{})).Resize(points);
    for (int i = 0; i < points; i++)
    {
        toPoint[i] = script.Choice(points);
    }
    const int faces = script.Choice(40);
    for (int i = 0; i < faces; i++)
    {
        Poly poly;
        poly.Init();
        const int n = 3 + script.Choice(2);
        for (int v = 0; v < n; v++)
        {
            poly.Set(v, script.Choice(points));
        }
        poly.SetN(n);
        shape.AddFace(poly);
    }
    FaceEdges edges;
    edges.Build(&shape);
    out.Int("error", edges.GetError());
    out.Int("faces", edges.NFaces());
    for (int i = 0; i < edges.NFaces(); i++)
    {
        DumpPoly(out, "edges", edges[i]);
    }
    std::vector<VertexIndex> own;
    for (int i = 0; i < faces; i++)
    {
        if (script.Flag())
        {
            own.push_back(i);
        }
    }
    ConvexComponent component;
    component.Faces() = Selection(own.data(), static_cast<int>(own.size()));
    ComponentEdges parts;
    parts.Build(edges, component);
    out.Int("error", parts.GetError());
    for (int i = 0; i < parts.NFaces(); i++)
    {
        DumpPoly(out, "part", parts[i]);
    }
}

ORACLE_OP(render_mesh)
{
    static void (*const steps[])(Script&, Dump&) = {Vertices, Polygon, Clip, Clip, Split, SplitShape, Edges};
    Oracle::Play(in, [&](Script& script) { steps[script.Choice(7)](script, out); });
}
