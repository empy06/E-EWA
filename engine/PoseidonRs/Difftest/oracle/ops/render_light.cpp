#include "render_light.hpp"

#include <Poseidon/Graphics/Dummy/EngineDummy.hpp>
#include <Poseidon/Graphics/Rendering/Lighting/Material.hpp>
#include <Poseidon/World/Scene/Object.hpp>

namespace Oracle
{
ORACLE_EXPOSE(LampPosition, &LightPositioned::_modelPos)
ORACLE_EXPOSE(LampDirection, &LightPositioned::_modelDir)
ORACLE_EXPOSE(Eye, &Engine::_accomodateEye)

static void Sun(Script& script, Dump& out)
{
    LightSun& sun = ScriptSun(script);
    Computed(out, "direction", sun.Direction());
    Computed(out, "shadow", sun.ShadowDirection());
    Computed(out, "moon", sun.MoonDirection());
    Computed(out, "moon up", sun.MoonDirectionUp());
    Computed(out, "stars", sun.StarsOrientation());
    Computed(out, "full", sun.GetColorFull());
    Computed(out, "ambient", sun.Ambient());
    Computed(out, "color", sun.SunColor());
    Computed(out, "object", sun.SunObjectColor());
    Computed(out, "halo", sun.SunHaloObjectColor());
    Computed(out, "moon", sun.MoonObjectColor());
    Computed(out, "moon halo", sun.MoonHaloObjectColor());
    Computed(out, "sky", sun.SkyColor());
    Computed(out, "sky around", sun.SunSkyColor());
    const float numbers[] = {sun.MoonPhase(), sun.NightEffect(), sun.StarsVisibility()};
    Computed(out, "phase", numbers, 3);
    const TLMaterial material = ScriptMaterial(script);
    sun.SetDiffuse(ScriptColor(script));
    sun.SetMaterial(material);
    Computed(out, "reflected", sun.DiffusePrecalc());
    Computed(out, "reflected", sun.AmbientPrecalc());
}

static void DumpMaterial(Dump& out, const TLMaterial& material)
{
    Computed(out, "emissive", material.emmisive);
    Computed(out, "ambient", material.ambient);
    Computed(out, "diffuse", material.diffuse);
    Computed(out, "specular", material.specular);
    Computed(out, "forced", material.forcedDiffuse);
    out.Int("flags", static_cast<uint32_t>(material.specFlags));
    out.Int("power", material.specularPower);
}

static void Materials(Script& script, Dump& out)
{
    TLMaterial material = ScriptMaterial(script);
    material.specFlags = script.Bits();
    DumpMaterial(out, material);
    TLMaterial other = material;
    const float change = script.Float();
    Color* const colors[] = {&other.emmisive, &other.ambient, &other.diffuse, &other.specular, &other.forcedDiffuse};
    Color& color = *colors[script.Choice(5)];
    const int channel = script.Choice(4);
    color = Color(channel == 0 ? color.R() + change : color.R(), channel == 1 ? color.G() + change : color.G(),
                  channel == 2 ? color.B() + change : color.B(), channel == 3 ? color.A() + change : color.A());
    if (script.Choice(8) == 0)
    {
        other.specFlags ^= 1;
    }
    out.Int("alike", material == other);

    TexMaterial texture;
    texture._emmisive = ScriptColor(script);
    texture._ambient = ScriptColor(script);
    texture._diffuse = ScriptColor(script);
    texture._forcedDiffuse = ScriptColor(script);
    texture._specular = ScriptColor(script);
    texture._specularPower = script.Choice(100) / 8.0f;
    static EngineDummy* engine = new EngineDummy;
    GEngine = engine;
    engine->*Get(Eye{}) = ScriptColor(script);
    TLMaterial combined;
    texture.Combine(combined, material);
    DumpMaterial(out, combined);
    texture.Combine(combined, combined);
    DumpMaterial(out, combined);
}

static Vector3 InLight(Script& script, const Vector3& position, const Vector3& direction)
{
    const Vector3 aside = Vector(script);
    return position + (direction + aside) * script.Float();
}

static void Lamps(Script& script, Dump& out)
{
    Ref<LightPositionedColored> lamp = ScriptLamp(script), other = ScriptLamp(script);
    LightDescription description;
    lamp->GetDescription(description);
    const float numbers[] = {description.startAtten, lamp->Brightness(), lamp->SortBrightness()};
    Computed(out, "start", numbers, 3);
    out.Int("compare", lamp->Compare(*other, {Vector(script)}));
    static Object* object = new Object(nullptr, -1);
    for (int i = 0; i < 3; i++)
    {
        object->Frame::SetPosition(InLight(script, lamp->Position(), lamp->Direction()));
        out.Int("reaches", lamp->Visible(object));
        const Vector3 point = InLight(script, lamp->Position(), lamp->Direction());
        Computed(out, "flare", lamp->FlareIntensity(point, Vector(script)));
    }
    lamp->SetMaterial(ScriptMaterial(script));
    lamp->Prepare(Transform(script));
    LightPositioned& prepared = *lamp;
    for (int i = 0; i < 3; i++)
    {
        const Vector3 point = InLight(script, prepared.*Get(LampPosition{}), prepared.*Get(LampDirection{}));
        Computed(out, "light", lamp->Apply(point, Vector(script)));
    }
}

} // namespace Oracle

ORACLE_OP(render_light)
{
    static void (*const steps[])(Oracle::Script&, Oracle::Dump&) = {Oracle::Sun, Oracle::Materials, Oracle::Lamps,
                                                                    Oracle::Lamps};
    Oracle::Play(in, [&](Oracle::Script& script) { steps[script.Choice(4)](script, out); });
}
