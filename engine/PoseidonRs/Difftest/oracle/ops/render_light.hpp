#pragma once

// The sun, lamps and materials of the scripts. The counterpart of src/ops/render/light.rs.

#include "render_scene.hpp"

#include <Poseidon/Core/Global.hpp>
#include <Poseidon/Graphics/Rendering/Draw/SpecLods.hpp>
#include <Poseidon/Graphics/Rendering/Lighting/Lights.hpp>
#include <Poseidon/World/World.hpp>

namespace Oracle
{
using namespace Poseidon;

ORACLE_EXPOSE(ClockYear, &Clock::_timeInYear)
ORACLE_EXPOSE(ClockDay, &Clock::_timeOfDay)
ORACLE_EXPOSE(WorldLatitude, &World::_latitude)

inline Color ScriptColor(Script& script)
{
    const auto c = script.Floats<4>();
    return Color(c[0], c[1], c[2], c[3]);
}

inline void Computed(Dump& out, std::string_view key, ColorVal color)
{
    const float numbers[] = {color.R(), color.G(), color.B(), color.A()};
    Computed(out, key, numbers, 4);
}

inline TLMaterial ScriptMaterial(Script& script)
{
    const Color color = ScriptColor(script);
    TLMaterial material;
    CreateMaterial(material, color, script.Choice(11) + MSShining - 1);
    return material;
}

inline LightSun& ScriptSun(Script& script)
{
    static LightSun* sun = new LightSun;
    const float latitude = script.Float();
    Glob.clock.*Get(ClockYear{}) = script.Float();
    Glob.clock.*Get(ClockDay{}) = script.Float();
    World& world = Memory<World>();
    world.*Get(WorldLatitude{}) = latitude;
    sun->Recalculate(script.Flag() ? &world : nullptr);
    return *sun;
}

inline Ref<LightPositionedColored> ScriptLamp(Script& script)
{
    const Vector3 position = Vector(script), direction = Vector(script).Normalized();
    const Color diffuse = ScriptColor(script), ambient = ScriptColor(script);
    const float brightness = script.Float();
    Ref<LightPositionedColored> lamp;
    if (script.Flag())
    {
        LightReflector* reflector = new LightReflector(nullptr, diffuse, ambient, 0);
        reflector->SetBrightness(brightness);
        lamp = reflector;
    }
    else
    {
        LightPoint* point = new LightPoint(diffuse, ambient);
        point->SetBrightness(brightness);
        lamp = point;
    }
    lamp->Frame::SetPosition(position);
    lamp->Frame::SetDirection(direction);
    return lamp;
}
} // namespace Oracle
