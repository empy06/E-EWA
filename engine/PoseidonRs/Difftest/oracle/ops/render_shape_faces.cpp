#include "render_shape.hpp"

#include <Poseidon/IO/ParamFile/ParamFile.hpp>
#include <Poseidon/IO/Streams/QBStream.hpp>

extern Poseidon::ParamFile Pars;

using namespace Poseidon;
using Oracle::Computed;
using Oracle::Dump;
using Oracle::Script;

namespace Oracle
{
ORACLE_EXPOSE(AddShapePhase, &Shape::AddPhase)
} // namespace Oracle

// Planes, colours, clamping, areas and flags.
static void Surface(Script& script, Dump& out)
{
    Shape shape;
    const int smallest = Oracle::FillShape(shape, script, script.Flag() ? 3 : 0);
    if (script.Flag())
    {
        // Near the borders of the textures.
        static const float near[] = {0, 1, 0.5f, 0.25f, -1.0f / 256, -1.0f / 100, 257.0f / 256, 1.01f};
        for (int i = 0; i < shape.NVertex(); i++)
        {
            const float u = near[script.Choice(8)];
            shape.SetUV(i, u, near[script.Choice(8)] * 2);
        }
    }
    shape.CalculateColor();
    out.Int("color", static_cast<uint32_t>(static_cast<DWORD>(shape.GetColor())));
    out.Int("color", static_cast<uint32_t>(static_cast<DWORD>(shape.GetColorTop())));
    // Planes of fewer corners come from memory behind them.
    if (smallest >= 3)
    {
        shape.InitPlanes();
        const Vector3 offset = Oracle::Vector(script);
        for (int full = 0; full < 2; full++)
        {
            for (int i = 0; i < shape.NVertex(); i++)
            {
                shape.SetPos(i) += offset;
            }
            shape.RecalculateNormals(full != 0);
            for (int i = 0; i < shape.NFaces(); i++)
            {
                Computed(out, "plane", shape.GetPlane(i).Normal());
                Computed(out, "plane", shape.GetPlane(i).D());
            }
        }
    }
    shape.RecalculateAreas();
    for (int i = 0; i < shape.NTextures(); i++)
    {
        Computed(out, "area", shape.GetAreaOTex(i));
    }
    shape.AutoClamp();
    Oracle::DumpFaces(out, shape.Faces());
    ShapeSection section;
    section.material = 0;
    section.properties.Init();
    section.properties.SetSpecial(Oracle::Special(script));
    section.beg = shape.BeginFaces();
    section.end = shape.EndFaces();
    shape.AddSection(section);
    shape.OrSpecial(static_cast<int>(script.Bits()));
    out.Int("all", static_cast<uint32_t>(shape.Special()));
    shape.AndSpecial(static_cast<int>(script.Bits()));
    out.Int("all", static_cast<uint32_t>(shape.Special()));
    Oracle::DumpFaces(out, shape.Faces());
    Oracle::DumpSections(out, shape);
    shape.SetSpecial(static_cast<int>(script.Bits()));
    out.Int("all", static_cast<uint32_t>(shape.Special()));
    Oracle::DumpFaces(out, shape.Faces());
    Oracle::DumpSections(out, shape);
}

static void Sort(Script& script, Dump& out)
{
    Shape shape;
    Oracle::FillShape(shape, script, 0);
    shape.SortVertices();
    Oracle::DumpShape(out, shape);
    shape.Optimize();
    Oracle::DumpFaces(out, shape.Faces());
}

static void AddSelections(Shape& shape, Script& script)
{
    const int count = shape.NFaces() > 0 ? script.Choice(4) : 0;
    for (int i = 0; i < count; i++)
    {
        std::vector<VertexIndex> faces(script.Choice(4) == 0 ? script.Choice(40) : script.Choice(6));
        const bool inOrder = script.Flag();
        VertexIndex last = script.Choice(shape.NFaces());
        for (VertexIndex& face : faces)
        {
            // Often one after the other, so that they form runs.
            last = inOrder ? (last + 1) % shape.NFaces() : script.Choice(shape.NFaces());
            face = last;
        }
        static const char* const names[] = {"part 0", "part 1", "part 2"};
        NamedSelection selection(names[i], nullptr, 0, faces.data(), static_cast<int>(faces.size()));
        selection.SetNeedsSections(script.Choice(3) > 0);
        shape.AddNamedSel(selection);
    }
}

static void Sections(Script& script, Dump& out)
{
    Shape shape;
    Oracle::FillShape(shape, script, 0);
    AddSelections(shape, script);
    if (script.Choice(3) == 0)
    {
        // One look.
        for (Offset i = shape.BeginFaces(); i < shape.EndFaces(); shape.NextFace(i))
        {
            shape.Face(i).SetTexture(nullptr);
            shape.Face(i).SetSpecial(0);
        }
    }
    const int kind = script.Choice(3);
    if (kind == 0)
    {
        static ParamFile models;
        if (!models.FindEntry("Main"))
        {
            const auto parse = [](ParamFile& file, std::string_view text)
            {
                QIStream stream(text.data(), static_cast<int>(text.size()));
                file.Parse(stream);
            };
            parse(Pars, "class CfgModels { class Base { sections[] = {\"part 1\"}; sectionsInherit = \"\"; }; };");
            parse(models, "class None { sections[] = {}; sectionsInherit = \"\"; };"
                          "class Main { sections[] = {\"part 0\", \"part 9\"}; sectionsInherit = \"Base\"; };");
        }
        shape.DefineSections(models >> (script.Flag() ? "Main" : "None"));
    }
    else if (kind == 1)
    {
        const int count = script.Choice(4);
        for (int i = 0; i < count; i++)
        {
            ShapeSection section;
            section.properties.SetTexture(Oracle::ScriptedTexture(script));
            section.properties.SetSpecial(Oracle::Special(script));
            section.material = script.Choice(3);
            const int beg = script.Choice(shape.NFaces() + 1);
            const int end = script.Choice(shape.NFaces() + 1);
            shape.BuildFaceIndexToOffset();
            const auto offset = [&](int face)
            { return face < shape.NFaces() ? shape.FaceIndexToOffset(face) : shape.EndFaces(); };
            section.beg = offset(std::min(beg, end));
            section.end = offset(std::max(beg, end));
            shape.AddSection(section);
        }
    }
    else
    {
        shape.FindSections(script.Flag());
        Oracle::DumpFaces(out, shape.Faces());
    }
    Oracle::DumpSections(out, shape);
    for (int i = 0; i < shape.NNamedSel(); i++)
    {
        const NamedSelection& selection = shape.NamedSel(i);
        out.Int("selection", selection.Faces().Size());
        for (int face = 0; face < selection.Faces().Size(); face++)
        {
            out.Int("face", selection.Faces()[face]);
        }
        for (int section = 0; section < selection.NSections(); section++)
        {
            out.Int("section", selection.GetSection(section));
        }
    }
}

static void Merge(Script& script, Dump& out)
{
    Shape shape, other;
    Oracle::FillShape(shape, script, 0);
    Oracle::FillShape(other, script, 0);
    AddSelections(shape, script);
    shape.FindSections();
    other.FindSections();
    shape.RecalculateAreas();
    other.RecalculateAreas();
    const int special = Oracle::Special(script);
    other.SetSpecial(special);
    // As in shapes that are made and not loaded. Entries of vertices that are not merged stay undefined then.
    auto& points = shape.*Get(Oracle::ShapePoints{});
    const bool withoutPoints = script.Choice(3) == 0;
    if (withoutPoints)
    {
        points.Clear();
    }
    if (script.Flag())
    {
        // Some vertices of both are almost the same, or all are the same.
        const bool all = script.Choice(3) == 0;
        for (int i = 0; i < std::min(shape.NVertex(), other.NVertex()); i += all ? 1 : 2)
        {
            other.SetPos(i) = shape.Pos(i) + Vector3(all ? 0 : script.Choice(8) * 1e-3f, 0, 0);
            other.SetNorm(i) = shape.Norm(i) + Vector3(all ? 0 : script.Choice(8) * 1e-2f, 0, 0);
            other.SetUV(i, shape.U(i), shape.V(i));
            other.SetClip(i, shape.Clip(i));
        }
        shape.Merge(&other, M4Identity);
    }
    else
    {
        shape.Merge(&other, Oracle::Transform(script));
    }
    out.Int("all", static_cast<uint32_t>(shape.Special()));
    if (withoutPoints)
    {
        out.Int("points", points.Size());
        points.Clear();
    }
    Oracle::DumpShape(out, shape);
    Oracle::DumpSections(out, shape);
    for (int i = 0; i < shape.NTextures(); i++)
    {
        out.Int("texture", reinterpret_cast<intptr_t>(shape.GetTexture(i)));
        Computed(out, "area", shape.GetAreaOTex(i));
    }
}

static void Phases(Script& script, Dump& out)
{
    Shape shape;
    const int count = 1 + script.Choice(4);
    Oracle::Fill(shape, script, count);
    const int phases = script.Choice(8);
    for (int i = 0; i < phases; i++)
    {
        AnimationPhase phase;
        // Often the same time twice.
        const float exact = script.Float();
        phase.SetTime(script.Flag() ? exact : (script.Choice(9) - 2) * 0.25f);
        phase.Resize(count);
        for (int point = 0; point < count; point++)
        {
            phase[point] = Oracle::Vector(script);
        }
        (shape.*Get(Oracle::AddShapePhase{}))(phase);
    }
    for (int i = 0; i < phases; i++)
    {
        Computed(out, "time", shape.AnimationPhaseTime(i));
        Computed(out, "first", shape.GetAnimationPhase(i)[0]);
    }
    for (int i = 0; i < 6; i++)
    {
        const float exact = script.Float(), base = script.Float();
        const float time = script.Flag() ? exact : script.Choice(5) * 0.25f;
        const float bases[] = {-1, 0, base};
        shape.SetPhase(time, bases[script.Choice(3)]);
        for (int point = 0; point < count; point++)
        {
            Computed(out, "position", shape.Pos(point));
        }
    }
}

ORACLE_OP(render_shape_faces)
{
    static void (*const steps[])(Script&, Dump&) = {Surface, Sort, Sections, Merge, Phases};
    Oracle::Play(in, [&](Script& script) { steps[script.Choice(5)](script, out); });
}
