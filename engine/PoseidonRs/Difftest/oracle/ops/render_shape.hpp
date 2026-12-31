#pragma once

// Shapes from a script. The counterpart of Model in src/ops/render/shape.rs.

#include "render_mesh.hpp"
#include "render_scene.hpp"

#include <Poseidon/Core/Application.hpp>
#include <Poseidon/Core/Config/Configuration.hpp>
#include <Poseidon/Core/Config/EngineConfig.hpp>
#include <Poseidon/Graphics/Dummy/TextureDummy.hpp>
#include <Poseidon/Graphics/Rendering/Shape/Shape.hpp>

#include <sys/mman.h>

#include <memory>
#include <new>

namespace Oracle
{
ORACLE_EXPOSE(ShapeTextures, &Shape::_textures)
ORACLE_EXPOSE(ShapeAreas, &Shape::_areaOTex)
ORACLE_EXPOSE(ShapePoints, &Shape::_vertexToPoint)
ORACLE_EXPOSE(ShapeVertices, &Shape::_pointToVertex)
ORACLE_EXPOSE(ShapeConfig, &Poseidon::Application::m_configSystem)

// For ENGINE_CONFIG.
inline void SetUpConfig()
{
    if (!Poseidon::GApp)
    {
        Poseidon::GApp = &Memory<Poseidon::Application>();
        Poseidon::GApp->*Get(ShapeConfig{}) = std::make_unique<Poseidon::ConfigurationSystem>();
    }
}

class ScriptTexture : public Poseidon::TextureDummy
{
    int _index;

  public:
    explicit ScriptTexture(int index) : _index(index) {}
    float UToLogical(float u) const override { return u + _index / 512.0f; }
    float VToLogical(float v) const override { return v * (0.5f + _index) - _index / 512.0f; }
    Color GetColor() override { return Color(_index * 0.25f, 1, 0.5f - _index * 0.125f, _index * 0.25f); }
};

// Textures are sorted by their addresses, so these are always the same, and far enough from each other
// for the difference not to fit into an int.
inline Texture* TextureAt(int index)
{
    static Texture* textures[6];
    if (!textures[index])
    {
        void* place = reinterpret_cast<void*>(0x200000000 + index * 0x50000000ull);
        void* memory = mmap(place, 0x10000, PROT_READ | PROT_WRITE,
                            MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
        if (memory != place)
        {
            abort();
        }
        textures[index] = new (memory) ScriptTexture(index);
        textures[index]->AddRef();
    }
    return textures[index];
}

inline Texture* ScriptedTexture(Script& script)
{
    const int index = script.Choice(7);
    return index > 0 ? TextureAt(index - 1) : nullptr;
}

inline int Special(Script& script)
{
    static const int some[] = {0, 0, IsAlpha, IsAlphaOrdered, IsHidden, OnSurface, NoClamp, IsHiddenProxy};
    return script.Choice(4) == 0 ? static_cast<int>(script.Bits()) : some[script.Choice(8)];
}

// Returns the number of corners that the smallest face has.
inline int FillFaces(FaceArray& faces, Script& script, int least, int vertices)
{
    const int count = script.Choice(12) == 0 ? script.Choice(256) : script.Choice(20);
    int smallest = Poseidon::MaxPoly;
    PolyProperties look;
    for (int i = 0; i < count; i++)
    {
        Poly face;
        face.Init();
        if (script.Choice(2) == 0 || i == 0)
        {
            look.SetTexture(ScriptedTexture(script));
            look.SetSpecial(Special(script));
        }
        face.CopyProperties(look);
        const int kind = script.Choice(24);
        const int n = std::max(least, kind == 0   ? script.Choice(193)
                                      : kind == 1 ? script.Choice(3)
                                                  : 3 + script.Choice(3));
        for (int corner = 0; corner < n; corner++)
        {
            face.Set(corner, script.Choice(vertices));
        }
        face.SetN(n);
        faces.Add(face);
        smallest = std::min(smallest, n);
    }
    return smallest;
}

inline int FillShape(Shape& shape, Script& script, int least)
{
    const int count = 1 + script.Choice(24);
    Fill(shape, script, count);
    auto& points = shape.*Get(ShapePoints{});
    points.Resize(count);
    for (int i = 0; i < count; i++)
    {
        points[i] = script.Choice(count);
    }
    auto& vertices = shape.*Get(ShapeVertices{});
    vertices.Resize(script.Choice(30));
    for (int i = 0; i < vertices.Size(); i++)
    {
        vertices[i] = script.Choice(count);
    }
    const int textures = script.Choice(8);
    for (int i = 0; i < textures; i++)
    {
        shape.AddTextureUnique(ScriptedTexture(script));
    }
    return FillFaces(shape.Faces(), script, least, count);
}

inline void DumpFaces(Dump& out, const FaceArray& faces)
{
    out.Int("faces", faces.Size());
    for (Offset i = faces.Begin(); i < faces.End(); faces.Next(i))
    {
        const Poly& face = faces[i];
        out.Int("texture", reinterpret_cast<intptr_t>(face.GetTexture()));
        out.Int("special", static_cast<uint32_t>(face.Special()));
        out.Int("corners", face.N());
        for (int corner = 0; corner < face.N(); corner++)
        {
            out.Int("corner", face.GetVertex(corner));
        }
    }
}

inline void DumpVertices(Dump& out, const Poseidon::VertexTable& table)
{
    out.Int("vertices", table.NVertex());
    for (int i = 0; i < table.NVertex(); i++)
    {
        Computed(out, "position", table.Pos(i));
        Computed(out, "normal", table.Norm(i));
        const float uv[] = {table.U(i), table.V(i)};
        Computed(out, "uv", uv, 2);
        out.Int("flags", table.Clip(i));
    }
}

inline void DumpSection(Dump& out, const ShapeSection& section)
{
    out.Int("texture", reinterpret_cast<intptr_t>(section.properties.GetTexture()));
    out.Int("special", static_cast<uint32_t>(section.properties.Special()));
    out.Int("material", section.material);
    out.Int("start", section.beg);
    out.Int("end", section.end);
    out.Int("surface", reinterpret_cast<intptr_t>(section.surfMat.GetRef()));
}

inline void DumpSections(Dump& out, const Shape& shape)
{
    out.Int("sections", shape.NSections());
    for (int i = 0; i < shape.NSections(); i++)
    {
        DumpSection(out, shape.GetSection(i));
    }
}

inline void DumpShape(Dump& out, Shape& shape)
{
    DumpVertices(out, shape);
    auto& points = shape.*Get(ShapePoints{});
    for (int i = 0; i < points.Size(); i++)
    {
        out.Int("point", points[i]);
    }
    auto& vertices = shape.*Get(ShapeVertices{});
    for (int i = 0; i < vertices.Size(); i++)
    {
        out.Int("vertex", vertices[i]);
    }
    DumpFaces(out, shape.Faces());
}
} // namespace Oracle
