#include "render_light.hpp"

#include <Poseidon/Core/Application.hpp>
#include <Poseidon/Core/Config/EngineConfig.hpp>
#include <Poseidon/Graphics/Dummy/EngineDummy.hpp>
#include <Poseidon/Graphics/Dummy/TextureDummy.hpp>
#include <Poseidon/Graphics/Rendering/Primitives/Poly.hpp>
#include <Poseidon/Graphics/Rendering/Shape/Shape.hpp>

#include <algorithm>
#include <memory>

namespace Poseidon
{
void PrepareTexture(Texture* texture, float z2, int special, float areaOTex);
}

namespace Oracle
{
ORACLE_EXPOSE(Eye, &Engine::_accomodateEye)
ORACLE_EXPOSE(AppConfig, &Application::m_configSystem)
ORACLE_EXPOSE(SceneFog, &Scene::_fog)
ORACLE_EXPOSE(SceneSkyFog, &Scene::_skyFog)
ORACLE_EXPOSE(SceneShadowFog, &Scene::_shadowFog)
ORACLE_EXPOSE(LandWeather, &Landscape::_weather)
ORACLE_EXPOSE(CloudsAlpha, &Weather::_cloudsAlpha)
ORACLE_EXPOSE(CloudsBrightness, &Weather::_cloudsBrightness)
ORACLE_EXPOSE(SkyThrough, &Weather::_skyThrough)

namespace
{
class Card : public EngineDummy
{
  public:
    int width = 0, height = 0, limits[4] = {};
    bool canBias = false, isBiased = false;
    float zAdd = 0, zMult = 0;

    int Width() const override { return width; }
    int Height() const override { return height; }
    int MinSatX() const override { return limits[0]; }
    int MaxSatX() const override { return limits[1]; }
    int MinSatY() const override { return limits[2]; }
    int MaxSatY() const override { return limits[3]; }
    bool CanZBias() const override { return canBias; }
    int GetBias() override { return isBiased; }
    void GetZCoefs(float& add, float& mult) override { add = zAdd, mult = zMult; }
};

class Image : public TextureDummy
{
  public:
    int width, height, levels, limit;
    bool isTransparent;

    int AWidth(int) const override { return width; }
    int AHeight(int) const override { return height; }
    int ANMipmaps() const override { return levels; }
    int AMaxSize() const override { return limit; }
    bool IsTransparent() const override { return isTransparent; }
    int Level() const { return _mipmapWanted; }
    int Top() const { return _mipmapNeeded; }
};

class Animator : public IAnimator
{
  public:
    void DoTransform(TLVertexTable& dst, const Shape& src, const Matrix4& posView, int from, int to) const override
    {
        dst.DoTransformPoints(src, posView, from, to);
    }
    void DoLight(TLVertexTable&, const Shape&, const Matrix4&, const LightList&, int, int, int, int) const override {}
    void GetMaterial(TLMaterial&, int) const override {}
    bool GetAnimated(const Shape&) const override { return false; }
};
} // namespace

// The globals that the functions use.
static Card& Prepare()
{
    static Card* card = new Card;
    Scene& scene = Memory<Scene>();
    scene.*Get(SceneCamera{}) = &Memory<Camera>();
    GScene = &scene;
    GEngine = card;
    if (!GApp)
    {
        GApp = &Memory<Application>();
        GApp->*Get(AppConfig{}) = std::make_unique<ConfigurationSystem>();
    }
    return *card;
}

static void Detail(Script& script, Dump& out)
{
    Prepare();
    static Image* image = new Image;
    image->width = 1 << script.Choice(12);
    image->height = 1 << script.Choice(12);
    image->levels = 1 + script.Choice(10);
    image->limit = 1 << script.Choice(12);
    image->isTransparent = script.Flag();
    image->ResetMipmap();
    const float distance2 = script.Float(), area = script.Float();
    Camera& camera = Memory<Camera>();
    (camera.*Get(CameraProjection{}))(0, 0) = script.Float();
    camera.*Get(CameraInvLeft{}) = script.Float();
    Glob.dropDown = script.Float();
    Glob.fullDropDown = script.Float();
    ENGINE_CONFIG.autoDropText = script.Choice(3);
    ENGINE_CONFIG.maxCockText = 1 << script.Choice(12);
    PrepareTexture(image, distance2, script.Bits(), area);
    out.Int("level", image->Level());
    out.Int("top", image->Top());
}

// Fills a mesh, and a table with other points.
static void Fill(Script& script, Shape& mesh, TLVertexTable& table)
{
    const int count = script.Choice(8);
    mesh.ReallocTable(count);
    for (int i = 0; i < count; i++)
    {
        mesh.SetPos(i) = Vector(script);
        mesh.SetNorm(i) = Vector(script);
        table.AddPos();
        table.SetTransPosA(i, Vector(script));
        const auto uv = script.Floats<2>();
        mesh.SetUV(i, uv[0], uv[1]);
        const ClipFlags flags = script.Bits();
        mesh.SetClip(i, flags);
        table.SetClip(i, flags);
        memset(static_cast<void*>(&table.SetVertex(i)), 0, sizeof(TLVertex));
    }
}

static void DumpTable(Dump& out, const TLVertexTable& table)
{
    out.Int("vertices", table.NVertex());
    for (int i = 0; i < table.NVertex(); i++)
    {
        const TLVertex& vertex = table.GetVertex(i);
        Computed(out, "point", table.TransPosA(i));
        Computed(out, "position", vertex.pos);
        Computed(out, "rhw", vertex.rhw);
        out.Int("color", static_cast<DWORD>(vertex.color));
        out.Int("specular", static_cast<DWORD>(vertex.specular));
        const float uv[] = {vertex.t0.u, vertex.t0.v, vertex.t1.u, vertex.t1.v};
        Computed(out, "uv", uv, 4);
    }
    for (int i = 0; i < table.NVertex(); i++)
    {
        out.Int("flags", table.Clip(i));
    }
}

static void Transformation(Script& script, Dump& out)
{
    Card& card = Prepare();
    Shape mesh;
    {
        TLVertexTable unused;
        Fill(script, mesh, unused);
    }
    const Matrix4 toView = Transform(script);
    Camera& camera = Memory<Camera>();
    camera.*Get(CameraScale{}) = Transform(script);
    static const ClipFlags hints[][2] = {
        {ClipDecalNormal, ClipDecalNormal}, {ClipDecalVertical, ClipDecalVertical}, {ClipDecalMask, 0}, {0, 0}};
    const auto& hint = hints[script.Choice(4)];
    mesh.VertexTable::SetHints(hint[0], hint[1]);
    const Animator animator;
    TLVertexTable table(&animator, mesh, toView);
    for (int i = 0; i < table.NVertex(); i++)
    {
        memset(static_cast<void*>(&table.SetVertex(i)), 0, sizeof(TLVertex));
    }
    ScriptCamera(script);
    ClipFlags all;
    out.Int("any", table.CheckClipping(camera, script.Bits() & 0x7f, all));
    out.Int("all", all);

    camera.*Get(CameraProjection{}) = Transform(script);
    for (int& limit : card.limits)
    {
        limit = script.Int();
    }
    card.canBias = script.Flag();
    card.isBiased = script.Flag();
    card.zAdd = script.Float();
    card.zMult = script.Float();
    table.DoPerspective(camera, script.Flag() ? ClipAll : ClipNone);
    DumpTable(out, table);
}

static void SetFog(Script& script, FogFunction& fog)
{
    const float start = script.Float();
    fog.Set(start, start + script.Float(), nullptr);
}

static void Lighting(Script& script, Dump& out)
{
    Card& card = Prepare();
    Shape mesh;
    TLVertexTable table;
    Fill(script, mesh, table);

    Scene& scene = *GScene;
    LightSun& sun = ScriptSun(script);
    scene.SetMainLight(&sun);
    sun.SetDiffuse(ScriptColor(script));
    LightList lamps;
    for (int i = script.Choice(3); i > 0; i--)
    {
        lamps.Add(ScriptLamp(script).GetRef());
    }
    Camera& camera = Memory<Camera>();
    Matrix4& invScale = camera.*Get(CameraInvScale{});
    invScale(0, 0) = script.Float();
    invScale(1, 1) = script.Float();
    scene.SetConstantFog(script.Float());
    SetFog(script, scene.*Get(SceneFog{}));
    SetFog(script, scene.*Get(SceneSkyFog{}));
    SetFog(script, scene.*Get(SceneShadowFog{}));
    scene.SetConstantColor(ScriptColor(script));
    card.*Get(Eye{}) = ScriptColor(script);
    card.width = script.Choice(256) * 10;
    card.height = script.Choice(256) * 8;
    camera.*Get(CameraInvLeft{}) = script.Float();
    const bool hasLand = script.Flag();
    Landscape& land = Memory<Landscape>();
    Weather& weather = land.*Get(LandWeather{});
    weather.*Get(CloudsBrightness{}) = script.Float();
    weather.*Get(CloudsAlpha{}) = script.Float();
    weather.*Get(SkyThrough{}) = script.Float();
    card.SetShadowFactor(script.Int());

    const Matrix4 toModel = Transform(script);
    TLMaterial material = ScriptMaterial(script);
    const int spec = script.Bits();
    static PackedColor palette[256];
    for (unsigned i = 0; i < 256; i++)
    {
        palette[i] = PackedColor(static_cast<DWORD>(i * 0x01030507u));
    }

    const int kind = script.Choice(11);
    // The stars need one. The scene would delete the one it had before.
    auto& landscape = scene.*Get(SceneLandscape{});
    new (&landscape) SRef<Landscape>(hasLand || kind == 1 ? &land : nullptr);
    GLandscape = hasLand ? &land : nullptr;
    switch (kind)
    {
        case 0:
            table.DoSkyLighting(mesh, spec);
            break;
        case 1:
            table.DoStarLighting(toModel, mesh, spec);
            break;
        case 2:
            table.DoLineLighting(mesh, spec);
            break;
        case 3:
            table.DoCloudLighting(mesh, spec);
            break;
        case 4:
            table.DoShadowLighting(mesh, spec);
            break;
        case 5:
            table.DoLightLighting(mesh, spec);
            break;
        case 6:
            table.DoLighting(nullptr, toModel, lamps, mesh, (spec & ~IsShadow) | SpecLighting);
            break;
        case 7:
            table.DoLightingColorized(lamps, palette, mesh, spec);
            break;
        default:
        {
            material.specFlags = spec;
            const int first = std::min(script.Choice(3), table.NVertex());
            const int last = table.NVertex() - std::min(script.Choice(2), table.NVertex() - first);
            table.DoMaterialLightingP(material, toModel, lamps, mesh, first, last);
            break;
        }
    }
    GLandscape = nullptr;
    DumpTable(out, table);
}

} // namespace Oracle

ORACLE_OP(render_table)
{
    static void (*const steps[])(Oracle::Script&, Oracle::Dump&) = {
        Oracle::Detail,   Oracle::Transformation, Oracle::Transformation, Oracle::Lighting,
        Oracle::Lighting, Oracle::Lighting,       Oracle::Lighting};
    Oracle::Play(in, [&](Oracle::Script& script) { steps[script.Choice(7)](script, out); });
}
