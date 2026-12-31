#include "render_shape.hpp"

#include <Poseidon/Graphics/Dummy/EngineDummy.hpp>
#include <Poseidon/Graphics/Rendering/Lighting/Lights.hpp>
#include <Poseidon/World/Scene/Object.hpp>

using namespace Poseidon;
using Oracle::Computed;
using Oracle::Dump;
using Oracle::Script;

namespace Oracle
{
ORACLE_EXPOSE(SplitSections, &FaceArray::_sections)
ORACLE_EXPOSE(SplitCamNormal, &Camera::_camNormalTrans)
ORACLE_EXPOSE(ShadowDirection, &LightSun::_shadowDirection)
} // namespace Oracle

// Faces that still have room for corners after they are cut.
static void FewFaces(FaceArray& faces, Script& script, int vertices)
{
    const int onSurface = script.Flag() ? OnSurface : 0;
    const int count = script.Choice(9);
    PolyProperties look;
    for (int i = 0; i < count; i++)
    {
        Poly face;
        face.Init();
        if (script.Flag() || i == 0)
        {
            look.SetTexture(Oracle::ScriptedTexture(script));
            look.SetSpecial(Oracle::Special(script) | onSurface);
        }
        face.CopyProperties(look);
        int n = 0;
        if (script.Choice(12) == 0)
        {
            for (int run = 0; run < 3; run++)
            {
                const int corner = script.Choice(vertices), length = 1 + script.Choice(62);
                for (int j = 0; j < length; j++)
                {
                    face.Set(n++, corner);
                }
            }
        }
        else
        {
            const int least = script.Choice(12) == 0 ? 1 : 3;
            const int corners = least + script.Choice(4);
            while (n < corners)
            {
                face.Set(n++, script.Choice(vertices));
            }
        }
        face.SetN(n);
        faces.Add(face);
    }
}

static void SomeSections(FaceArray& faces, Script& script)
{
    auto& sections = faces.*Get(Oracle::SplitSections{});
    for (Offset i = faces.Begin(); i < faces.End();)
    {
        if (script.Choice(4) == 0 || sections.Size() == 0)
        {
            ShapeSection section;
            section.properties.SetTexture(Oracle::ScriptedTexture(script));
            section.properties.SetSpecial(Oracle::Special(script));
            section.material = script.Choice(3);
            section.beg = i;
            sections.Add(section);
        }
        faces.Next(i);
        sections[sections.Size() - 1].end = i;
    }
}

// So close that not too many squares have to be cut.
static float Close(Script& script, float reach)
{
    const float value = script.Float();
    return fabs(value) <= reach ? value : 0;
}

static Vector3 CloseVector(Script& script, float reach)
{
    const float x = Close(script, reach), y = Close(script, reach), z = Close(script, reach);
    return Vector3(x, y, z);
}

// Where something is in the world.
static Matrix4 Place(Script& script)
{
    const auto angle = script.Floats<2>();
    const Vector3 scale = CloseVector(script, 0.5f) + Vector3(1, 1, 1);
    const float far = script.Choice(8) == 0 ? 12750.0f : 35.0f;
    Matrix4 place;
    place.SetOrientation(Matrix3(MScale, scale[0], scale[1], scale[2]) *
                         (Matrix3(MRotationX, angle[0]) * Matrix3(MRotationY, angle[1])));
    place.SetPosition(CloseVector(script, 40) + Vector3(far, 0, far));
    return place;
}

// Points that are moved to greater heights end up elsewhere, by rounding, and then thousands of
// kilometers may have to be cut.
static Landscape& LowLandscape(Script& script)
{
    Landscape& land = Oracle::ScriptLandscape(script);
    auto& heights = land.*Get(Oracle::LandData{});
    for (int z = 0; z < 5; z++)
    {
        for (int x = 0; x < 5; x++)
        {
            heights(x, z) = fabs(heights(x, z)) <= 20 ? heights(x, z) : 0;
        }
    }
    return land;
}

static void DumpFaceArray(Dump& out, FaceArray& faces)
{
    Oracle::DumpFaces(out, faces);
    const auto& sections = faces.*Get(Oracle::SplitSections{});
    out.Int("sections", sections.Size());
    for (int i = 0; i < sections.Size(); i++)
    {
        Oracle::DumpSection(out, sections[i]);
    }
}

static void Clip(Script& script, Dump& out)
{
    const Camera& camera = Oracle::ScriptCamera(script);
    TLVertexTable table;
    const int count = 3 + script.Choice(12);
    Oracle::FillScreen(table, script, camera, count);
    if (script.Flag())
    {
        for (int i = 0; i < count; i++)
        {
            table.SetClip(i, table.Clip(i) & ClipAll);
        }
    }
    FaceArray faces, clipped;
    FewFaces(faces, script, count);
    SomeSections(faces, script);
    const int kind = script.Choice(4);
    const ClipFlags planes = kind == 0 ? 0 : kind == 1 ? script.Choice(128) : ClipAll;
    clipped.ReserveFaces(0, false);
    clipped.Clip(faces, table, camera, planes, script.Flag());
    DumpFaceArray(out, clipped);
    Oracle::DumpScreen(out, table);
}

static void SplitView(Script& script, Dump& out)
{
    Camera& camera = Oracle::ScriptCamera(script);
    TLVertexTable table;
    const int count = 3 + script.Choice(8);
    Oracle::FillScreen(table, script, camera, count);
    const Matrix4 toWorld = Place(script);
    const Matrix4 toView = toWorld.InverseScaled();
    for (int i = 0; i < count; i++)
    {
        table.SetTransPosA(i, CloseVector(script, 15));
    }
    camera.*Get(Oracle::CameraInvTrans{}) = toWorld;
    camera.*Get(Oracle::CameraScaledInv{}) = toView;
    camera.*Get(Oracle::SplitCamNormal{}) = script.Choice(8) == 0 ? Oracle::Orientation(script) : toView.Orientation();
    Scene& scene = Oracle::Memory<Scene>();
    scene.*Get(Oracle::SceneCamera{}) = &camera;
    scene.*Get(Oracle::SceneLandscape{}) = GLandscape = &LowLandscape(script);
    FaceArray faces, clipped;
    FewFaces(faces, script, count);
    SomeSections(faces, script);
    clipped.ReserveFaces(0, false);
    clipped.SurfaceSplit(faces, table, scene, 0, Close(script, 5));
    DumpFaceArray(out, clipped);
    Oracle::DumpScreen(out, table);
}

static void SplitShape(Script& script, Dump& out)
{
    Shape shape;
    const int count = 3 + script.Choice(8);
    Oracle::Fill(shape, script, count);
    for (int i = 0; i < count; i++)
    {
        shape.SetPos(i) = CloseVector(script, 15);
    }
    Matrix4 toWorld = Place(script);
    // Its axes are no longer at right angles.
    toWorld.SetOrientation(toWorld.Orientation() * Matrix3(MScale, 1, 1, 1.5f));
    GLandscape = &LowLandscape(script);
    FewFaces(shape.Faces(), script, count);
    const float y = Close(script, 5);
    shape.SurfaceSplit(GLandscape, toWorld, y, script.Choice(3) * 0.5f);
    DumpFaceArray(out, shape.Faces());
    Oracle::DumpVertices(out, shape);
}

class ShadowCard : public EngineDummy
{
  public:
    float epsilon = 0;
    float ZShadowEpsilon() const override { return epsilon; }
};

static Matrix4 Underground(Script& script)
{
    const auto angle = script.Floats<2>();
    Matrix4 place;
    place.SetOrientation(Matrix3(MRotationX, fabs(angle[0]) <= 4 ? angle[0] : 0) *
                         Matrix3(MRotationY, fabs(angle[1]) <= 4 ? angle[1] : 0));
    place.SetPosition(CloseVector(script, 15) + Vector3(35, -60, 35));
    return place;
}

// The shadow is right above every point that is below the ground.
static void Shadow(Script& script, Dump& out)
{
    static ShadowCard* card = new ShadowCard;
    static LightSun* sun = &Oracle::Memory<LightSun>();
    Oracle::SetUpConfig();
    Engine* before = GEngine;
    GEngine = card;
    ENGINE_CONFIG.horizontZ = 1;
    LODShapeWithShadow& body = *new LODShapeWithShadow;
    body.SetAutoCenter(false);
    Shape* shape = new Shape;
    const int count = 3 + script.Choice(8);
    Oracle::Fill(*shape, script, count);
    for (int i = 0; i < count; i++)
    {
        shape->SetPos(i) = CloseVector(script, 8);
    }
    FewFaces(shape->Faces(), script, count);
    body.AddShape(shape, 0);
    Scene& scene = Oracle::Memory<Scene>();
    scene.SetMainLight(sun);
    scene.*Get(Oracle::SceneLandscape{}) = GLandscape = &LowLandscape(script);
    Scene* sceneBefore = GScene;
    GScene = &scene;
    const bool retain = script.Flag();
    for (int turn = 0; turn < 3; turn++)
    {
        if (script.Flag())
        {
            // As if they were animated.
            Texture* texture = Oracle::ScriptedTexture(script);
            for (Offset i = shape->BeginFaces(); i < shape->EndFaces(); shape->NextFace(i))
            {
                shape->Face(i).SetTexture(texture);
            }
        }
        FrameBase frame;
        frame.SetTransform(Underground(script));
        Vector3 light = CloseVector(script, 2);
        light[1] = (light[1] > 0 && script.Choice(8) > 0 ? -light[1] : light[1]) - 0.01f;
        sun->*Get(Oracle::ShadowDirection{}) = light;
        card->epsilon = Close(script, 5);
        const Ref<Shape> shadow = Oracle::Memory<Object>().RecalcShadow(0, frame, retain, &body);
        const bool isEmpty = shape->NFaces() == 0;
        out.Int("shadow", shadow != nullptr);
        if (shadow && !isEmpty)
        {
            Oracle::DumpFaces(out, shadow->Faces());
            Oracle::DumpVertices(out, *shadow);
        }
    }
    GScene = sceneBefore;
    GEngine = before;
}

ORACLE_OP(render_shape_split)
{
    static void (*const steps[])(Script&, Dump&) = {Clip, SplitView, SplitShape, Shadow};
    Oracle::Play(in, [&](Script& script) { steps[script.Choice(4)](script, out); });
}
