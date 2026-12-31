#include "render_shape.hpp"

#include <Poseidon/Core/Application.hpp>
#include <Poseidon/Core/Config/Configuration.hpp>
#include <Poseidon/Core/Config/EngineConfig.hpp>
#include <Poseidon/Graphics/Rendering/Shape/ShapeShared.hpp>

using namespace Poseidon;
using Oracle::Computed;
using Oracle::Dump;
using Oracle::Script;

namespace Poseidon
{
const char* LevelName(float resolution);
}

namespace Oracle
{
ORACLE_EXPOSE(BodyAddPhase, &Shape::AddPhase)
ORACLE_EXPOSE(BodyPhases, &Shape::_phase)
ORACLE_EXPOSE(ShapeColor, &Shape::_color)
ORACLE_EXPOSE(BodyMasses, &LODShape::_massArray)
ORACLE_EXPOSE(BodyAimingCenter, &LODShape::_aimingCenter)
ORACLE_EXPOSE(BodyCenter, &LODShape::_boundingCenter)
ORACLE_EXPOSE(BodySphere, &LODShape::_boundingSphere)
} // namespace Oracle

static const float specials[] = {GEOMETRY_SPEC,
                                 MEMORY_SPEC,
                                 LANDCONTACT_SPEC,
                                 ROADWAY_SPEC,
                                 PATHS_SPEC,
                                 HITPOINTS_SPEC,
                                 VIEW_GEOM_SPEC,
                                 FIRE_GEOM_SPEC,
                                 VIEW_CARGO_GEOM_SPEC,
                                 VIEW_COMMANDER_SPEC,
                                 VIEW_COMMANDER_GEOM_SPEC,
                                 VIEW_PILOT_GEOM_SPEC,
                                 VIEW_GUNNER_GEOM_SPEC,
                                 FIRE_GUNNER_GEOM_SPEC,
                                 900,
                                 VIEW_CARGO};

static float SpecialLevel(Script& script)
{
    const float special = specials[script.Choice(16)];
    // Some are just near enough and others are not.
    static const float off[] = {0, 0.00064f, -0.00064f, 0.00128f, -0.00128f, 0.0097f, -0.0097f, 0.0103f, -0.0103f};
    return special * (1 + off[script.Choice(9)]);
}

static float Resolution(Script& script)
{
    const float normal = script.Float();
    return script.Choice(3) == 0 ? SpecialLevel(script) : normal;
}

static void DumpBody(Dump& out, LODShape& body)
{
    Computed(out, "center", body.BoundingCenter());
    Computed(out, "aim", body.AimingCenter());
    Computed(out, "sphere", body.BoundingSphere());
    Computed(out, "min", body.Min());
    Computed(out, "max", body.Max());
    Computed(out, "mass", body.Mass());
    Computed(out, "mass", body.InvMass());
    Computed(out, "mass", body.CenterOfMass());
    Computed(out, "mass", body.InvInertia());
    for (int i = 0; i < body.NLevels(); i++)
    {
        Shape* shape = body.Level(i);
        if (!shape)
        {
            continue;
        }
        for (int point = 0; point < shape->NPos(); point++)
        {
            Computed(out, "position", shape->Pos(point));
        }
        const auto& phases = shape->*Get(Oracle::BodyPhases{});
        for (int phase = 0; phase < phases.Size(); phase++)
        {
            for (int point = 0; point < phases[phase].Size(); point++)
            {
                Computed(out, "phase", phases[phase][point]);
            }
        }
        for (int plane = 0; plane < shape->NFaces(); plane++)
        {
            Computed(out, "plane", shape->GetPlane(plane).Normal());
            Computed(out, "plane", shape->GetPlane(plane).D());
        }
        Computed(out, "level", shape->Min());
        Computed(out, "level", shape->Max());
        Computed(out, "level", shape->BSphereCenter());
        Computed(out, "level", shape->BSphereRadius());
        Computed(out, "level", shape->MinOrig());
        Computed(out, "level", shape->MaxOrig());
        Computed(out, "level", shape->BSphereCenterOrig());
    }
}

static void Body(Script& script, Dump& out)
{
    LODShape& body = *new LODShapeWithShadow;
    const int levels = 1 + script.Choice(4);
    const int geometry = script.Choice(5);
    for (int i = 0; i < levels; i++)
    {
        Shape* shape = new Shape;
        const int count = script.Choice(8) == 0 ? 0 : 1 + script.Choice(10);
        Oracle::Fill(*shape, script, count);
        shape->CalculateHints();
        if (script.Choice(4) == 0)
        {
            shape->SetHints(ClipLandOn, ClipLandOn);
            shape->SetSpecial(OnSurface);
        }
        const int phases = count > 0 ? script.Choice(3) : 0;
        for (int phase = 0; phase < phases; phase++)
        {
            AnimationPhase points;
            points.SetTime(phase);
            points.Resize(count);
            for (int point = 0; point < count; point++)
            {
                points[point] = Oracle::Vector(script);
            }
            (shape->*Get(Oracle::BodyAddPhase{}))(points);
        }
        if (count > 0)
        {
            Oracle::FillFaces(shape->Faces(), script, 3, count);
            shape->InitPlanes();
        }
        if (i == geometry && count > 0)
        {
            auto& vertices = shape->*Get(Oracle::ShapeVertices{});
            auto& masses = body.*Get(Oracle::BodyMasses{});
            vertices.Resize(1 + script.Choice(6));
            masses.Resize(vertices.Size());
            for (int point = 0; point < vertices.Size(); point++)
            {
                vertices[point] = script.Choice(count);
                masses[point] = script.Float();
            }
        }
        body.AddShape(shape, i == geometry ? GEOMETRY_SPEC : i);
    }
    for (int i = 1; i < levels; i++)
    {
        if (script.Choice(6) == 0 && i != geometry)
        {
            body.ChangeShape(i, nullptr);
        }
    }
    body.SetAutoCenter(script.Flag());
    body.LockAutoCenter(script.Choice(4) == 0);
    body.*Get(Oracle::BodyCenter{}) = Oracle::Vector(script);
    body.*Get(Oracle::BodyAimingCenter{}) = Oracle::Vector(script);
    body.*Get(Oracle::BodySphere{}) = script.Flag() ? 1 : 0;
    body.CalculateMinMax(true);
    DumpBody(out, body);
    // The second time there is nothing to move.
    body.CalculateMinMax(script.Flag());
    body.CalculateMass();
    DumpBody(out, body);
    body.InternalTransform(Oracle::Transform(script));
    DumpBody(out, body);
}

static void DumpLevels(Dump& out, const LODShape& shape)
{
    const int levels[] = {shape.FindGeometryLevel(),
                          shape.FindMemoryLevel(),
                          shape.FindLandContactLevel(),
                          shape.FindRoadwayLevel(),
                          shape.FindPaths(),
                          shape.FindHitpoints(),
                          shape.FindViewGeometryLevel(),
                          shape.FindFireGeometryLevel(),
                          shape.FindViewPilotGeometryLevel(),
                          shape.FindViewGunnerGeometryLevel(),
                          shape.FindViewCommanderGeometryLevel(),
                          shape.FindViewCargoGeometryLevel()};
    for (int level : levels)
    {
        out.Int("special level", level);
    }
}

static void Levels(Script& script, Dump& out)
{
    LODShape& shape = *new LODShapeWithShadow;
    const int count = script.Choice(6) == 0 ? 1 + script.Choice(MAX_LOD_LEVELS) : 1 + script.Choice(8);
    // They are sorted except for a few.
    float last = 0;
    for (int i = 0; i < count; i++)
    {
        Shape* level = new Shape;
        const float step = script.Float();
        float resolution = Resolution(script);
        if (script.Choice(8) > 0)
        {
            last += step;
            resolution = last;
        }
        static const char* const numbers[] = {"0", "1", "2", "3"};
        if (script.Choice(3) == 0)
        {
            level->SetProperty("lodnoshadow", numbers[script.Choice(4)]);
        }
        if (script.Choice(3) == 0)
        {
            level->SetProperty("lodneeded", numbers[script.Choice(4)]);
        }
        if (script.Choice(3) == 0)
        {
            level->SetProperty("firegeometry", numbers[script.Choice(4)]);
        }
        if (script.Choice(3) == 0)
        {
            level->SetProperty("viewgeometry", numbers[script.Choice(4)]);
        }
        const ClipFlags hints = script.Choice(3) == 0 ? ClipDecalNormal << script.Choice(2) : 0;
        level->SetHints(hints, hints);
        shape.AddShape(level, resolution);
    }
    DumpLevels(out, shape);
    for (int i = 0; i < count; i++)
    {
        const float resolution = shape.Resolution(i);
        const bool isGeometry = ResolGeometryOnly(resolution);
        out.Int("geometry", isGeometry);
        out.Text("name", isGeometry ? LevelName(resolution) : "");
        out.Int("special", static_cast<uint32_t>(shape.Level(i)->Special()));
    }
    const bool dropped = script.Flag();
    if (dropped)
    {
        for (int i = 0; i < count; i++)
        {
            if (script.Choice(3) == 0)
            {
                shape.ChangeShape(i, nullptr);
            }
        }
    }
    for (int i = 0; i < 6; i++)
    {
        const float resolution = Resolution(script), special = SpecialLevel(script);
        const bool noDecal = script.Flag();
        out.Int("level", shape.FindLevel(resolution, noDecal));
        out.Int("level", shape.FindSpecLevel(special));
        // C++ looks for the decals of a level that is not there.
        out.Int("level", shape.FindSqrtLevel(resolution * resolution, noDecal && !dropped));
        out.Int("level", shape.IsSpecLevel(script.Choice(count + 1) - 1, special));
        out.Int("level", shape.FindNearestWithoutProperty(script.Choice(count), "lodnoshadow"));
        out.Int("level", shape.FindNearestWithoutProperty(LOD_INVISIBLE, "lodnoshadow"));
    }
    if (!dropped)
    {
        Oracle::SetUpConfig();
        shape.*Get(Oracle::BodySphere{}) = script.Float();
        ENGINE_CONFIG.objectLODLimit = script.Float();
        ENGINE_CONFIG.shadowLODLimit = script.Float();
        shape.OptimizeShapes();
        out.Int("levels", shape.NLevels());
        for (int i = 0; i < shape.NLevels(); i++)
        {
            Computed(out, "resolution", shape.Resolution(i));
            out.Int("shadow", shape.Level(i)->FindProperty("lodnoshadow") >= 0);
        }
        DumpLevels(out, shape);
    }
}

// Armor and density.
static void Rules(Script& script, Dump& out)
{
    LODShape& body = *new LODShapeWithShadow;
    Shape* shape = new Shape;
    static const char* const armors[] = {"", "0", "1", "100.5", "-5", "1e-20", "1e30", "abc"};
    char armor[32];
    snprintf(armor, sizeof(armor), "%.9g", script.Float());
    shape->SetProperty("armor", script.Flag() ? armors[script.Choice(8)] : armor);
    const uint32_t rgb = script.Bits(), alpha = script.Choice(256);
    shape->*Get(Oracle::ShapeColor{}) = PackedColor(static_cast<DWORD>(rgb ^ alpha << 24));
    const ClipFlags any = script.Bits(), all = script.Bits();
    shape->SetHints(any, all);
    body.AddShape(shape, 1);
    body.ScanProperties();
    Computed(out, "armor", body.Armor());
    Computed(out, "armor", body.InvArmor());
    Computed(out, "armor", body.LogArmor());
    body.CalculateHints();
    out.Int("hints", body.GetOrHints());
    out.Int("hints", body.GetAndHints());
    out.Int("color", static_cast<uint32_t>(static_cast<DWORD>(body.Color())));
    Computed(out, "density", body.ViewDensity());
}

ORACLE_OP(render_shape_body)
{
    static void (*const steps[])(Script&, Dump&) = {Body, Levels, Levels, Rules};
    Oracle::Play(in, [&](Script& script) { steps[script.Choice(4)](script, out); });
}
