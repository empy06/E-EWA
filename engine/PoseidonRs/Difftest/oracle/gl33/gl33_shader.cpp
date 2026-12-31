#include "Stage.hpp"

#include <Poseidon/Core/Global.hpp>
#include <Poseidon/Graphics/Rendering/RenderFlags.hpp>

#include <fstream>
#include <iterator>

using namespace Oracle;

namespace
{
namespace fs = std::filesystem;

const char* const Names[] = {"vsScreen", "vsTransform", "vsShadow", "psNormal", "psDetail", "psGrass",
                             "psWater",  "psFlat",      "psShadow", "vsGamma",  "psGamma"};

std::string Read(const fs::path& path)
{
    std::ifstream file(path, std::ios::binary);
    return {std::istreambuf_iterator<char>(file), {}};
}

void Write(const fs::path& path, const std::string& data)
{
    std::ofstream(path, std::ios::binary | std::ios::trunc) << data;
}

template <class T>
void Put(std::string& data, size_t at, T value)
{
    if (at + sizeof(value) <= data.size())
        memcpy(data.data() + at, &value, sizeof(value));
}

uint32_t Number(const std::string& data, size_t at)
{
    uint32_t value = 0;
    if (at + sizeof(value) <= data.size())
        memcpy(&value, data.data() + at, sizeof(value));
    return value;
}

// The file that keeps the linked programs, see EngineGL33_Shaders.cpp.
class ProgramFile
{
  public:
    explicit ProgramFile(const Stage& stage) : _path(fs::path(stage.Folder()) / "gl33_shaders.bin") {}

    void Describe(Dump& out) const
    {
        if (fs::is_regular_file(_path))
        {
            const std::string data = Read(_path);
            out.Blob("program file", data.data(), data.size());
            out.Int("programs", Number(data, 16));
        }
        else
            out.Int("no program file", fs::exists(_path));
    }

    void Damage(Script& script) const
    {
        std::string data = Read(_path);
        const size_t header = 20;
        // Where a program starts: its key, format and size, then the bytes.
        size_t entry = header;
        for (int skip = script.Choice(72); skip > 0; skip--)
        {
            const size_t next = entry + 12 + Number(data, entry + 8);
            if (next + 12 > data.size())
                break;
            entry = next;
        }
        switch (script.Choice(14))
        {
            case 0:
                break;
            case 1:
                data.resize(data.empty() ? 0 : script.Bits() % data.size());
                break;
            case 2:
                if (!data.empty())
                    data[script.Choice(20) % data.size()] ^= static_cast<char>(1 << script.Choice(8));
                break;
            case 3:
                Put(data, entry + 8, 16u * 1024 * 1024 + script.Choice(2));
                break;
            case 4:
                Put(data, entry + 8, 0xffffffffu);
                break;
            case 5:
                // Without bytes; the next program follows.
                if (entry + 12 <= data.size())
                {
                    data.erase(entry + 12, Number(data, entry + 8));
                    Put(data, entry + 8, 0u);
                }
                break;
            case 6:
                fs::remove(_path);
                return;
            case 7:
                fs::remove(_path);
                fs::create_directory(_path);
                return;
            case 8:
                // The key of another program, or of none.
                Put(data, entry, script.Flag() ? Number(data, header) : script.Bits());
                break;
            case 9:
                Put(data, 16, Number(data, 16) + script.Choice(3) - 1);
                break;
            case 10:
                Put(data, entry + 4, script.Bits());
                break;
            case 11:
                data = "nothing useful";
                break;
            case 12:
                // The folder is made again when there is something to keep.
                fs::remove_all(_path.parent_path());
                return;
            case 13:
                if (!data.empty())
                    data.insert(script.Bits() % data.size(), 1 + script.Choice(16), static_cast<char>(script.Bits()));
                break;
        }
        std::error_code ignored;
        fs::remove_all(_path, ignored);
        Write(_path, data);
    }

  private:
    fs::path _path;
};

// Files that take the place of shaders.
void WriteOverrides(Script& script, const Stage& stage)
{
    const fs::path folder = fs::path(stage.Folder()) / "own shaders";
    fs::create_directories(folder);
    for (int count = script.Choice(5); count > 0; count--)
    {
        const fs::path file = folder / (std::string(Names[script.Choice(std::size(Names))]) + ".glsl");
        fs::remove_all(file);
        switch (script.Choice(5))
        {
            case 0:
                Write(file, "");
                break;
            case 1:
                Write(file, "#version 330 core\r\nvoid main() {}\r\n");
                break;
            case 2:
                Write(file, std::string("before\0after", 12));
                break;
            case 3:
                Write(file, "\xff\xfe not text \x80");
                break;
            case 4:
                fs::create_directory(file);
                break;
        }
    }
    setenv("CWR_SHADER_OVERRIDE_DIR", folder.c_str(), 1);
}

void SomeFailures(Script& script)
{
    static const char* const names[] = {"WorldInstances", "VSConstants", "PSConstants", "tex0",
                                        "tex1",           "shadowMap",   "frame",       "invGamma"};
    FakeGL& gl = FakeGL::Get();
    gl.failShaderIn = script.Choice(4) == 0 ? 1 + script.Choice(12) : 0;
    gl.failLinkIn = script.Choice(4) == 0 ? 1 + script.Choice(80) : 0;
    gl.failBinaryIn = script.Choice(4) == 0 ? 1 + script.Choice(80) : 0;
    gl.missingName = script.Choice(6) == 0 ? names[script.Choice(std::size(names))] : "";
    switch (script.Choice(8))
    {
        case 0:
            gl.binarySize = 0;
            break;
        case 1:
            gl.binarySize = script.Choice(256);
            break;
        default:
            gl.binarySize = 64;
    }
}

int SomeSurface(Script& script)
{
    using render::Backend;
    static const Backend looks[] = {Backend::None,          Backend::GrassTexture,    Backend::IsWater,
                                    Backend::DetailTexture, Backend::SpecularTexture, Backend::IsShadow,
                                    Backend::IsLight,       Backend::IsAlpha};
    int flags = static_cast<int>(looks[script.Choice(std::size(looks))]);
    if (script.Choice(3) == 0)
        flags |= static_cast<int>(render::Material::DisableSun);
    if (script.Choice(4) == 0)
        flags |= static_cast<int>(render::Routing::IsColored);
    if (script.Choice(6) == 0)
        flags |= SomeFlags(script);
    return flags;
}

// One triangle for each kind of surface. A texture for all, see SomeShape.
Shape* Triangle(Script& script)
{
    Shape* shape = new Shape;
    shape->ReallocTable(3);
    for (int i = 0; i < 3; i++)
    {
        shape->SetPos(i) = Vector3(static_cast<float>(i), static_cast<float>(i % 2), 1);
        shape->SetNorm(i) = VUp;
        shape->SetClip(i, 0);
        shape->SetUV(i, 0, static_cast<float>(i));
    }
    PolyProperties look;
    look.SetTexture(SomeTexture(script));
    look.SetSpecial(SomeSurface(script));
    Poly face;
    face.Init();
    face.CopyProperties(look);
    face.SetN(3);
    for (int i = 0; i < 3; i++)
        face.Set(i, i);
    shape->Faces().Add(face);
    shape->FindSections();
    shape->*Get(ShapeBuffer{}) = GEngine->CreateVertexBuffer(*shape, VBStatic);
    return shape;
}

// Lamps, with gaps in the list, which get skipped.
void SomeLights(Script& script, LightList& lights)
{
    for (int parts = script.Choice(4); parts > 0; parts--)
    {
        SomeLamps(script, lights);
        if (script.Choice(3) == 0)
            lights.Add(ActiveLightPointer());
    }
}

void DrawTriangle(Engine& engine, std::vector<Shape*>& shapes, Script& script)
{
    if (shapes.size() < 12)
        shapes.push_back(Triangle(script));
    Shape& shape = *shapes[script.Choice(static_cast<unsigned>(shapes.size()))];
    LightList lights;
    SomeLights(script, lights);
    const render::LegacySpec spec = render::SplitLegacy(SomeSurface(script));
    if (script.Flag())
        GScene->SetConstantColor(SomeColor(script));
    engine.PrepareMeshTL(lights, SomeTransform(script), spec);
    TLMaterial material = SomeMaterial(script);
    engine.BeginMeshTL(shape, 0, false);
    // As often as not with the same material, which is not set again.
    for (int times = 1 + script.Choice(3); times > 0; times--)
    {
        shape.GetSection(0).PrepareTL(material, lights, render::MergeLegacy(spec));
        engine.DrawSectionTL(shape, 0, 1);
        if (script.Choice(3) == 0)
            material.specularPower = script.Choice(3) * 20;
    }
    if (script.Choice(3) == 0)
    {
        engine.InstancedRunReset();
        for (int i = script.Choice(5) == 0 ? 257 : script.Choice(6); i > 0; i--)
            engine.InstancedRunAdd(SomeTransform(script));
        engine.BeginInstancedRunUpload();
        engine.DrawSectionTL(shape, 0, 1);
        FakeGL::Get().Note("only instances", engine.EndInstancedRun());
    }
    engine.EndMeshTL(shape);
}

void CastShadows(Engine& engine, Script& script)
{
    Engine::ShadowMapTuning tuning;
    tuning.enabled = script.Choice(4) != 0;
    tuning.darkness = Between(script, 0, 1);
    tuning.biasBase = Between(script, 0, 0.01f);
    tuning.fadeRange = Between(script, 0, 90);
    engine.SetShadowMapTuning(tuning);
    engine.SetShadowMapSunFactor(Between(script, -0.2f, 1.2f));
    float matrices[6 * 16], distances[6];
    for (float& value : matrices)
        value = Between(script, -2, 2);
    for (float& value : distances)
        value = Between(script, 1, 900);
    const Vector3 forward = VectorBetween(script, -1, 1);
    const float triangle[] = {0, 0, 0, 1, 0, 0, 0, 1, 0};
    Engine::ShadowCasterSet casters;
    casters.solidXYZ = triangle;
    casters.solidVertexCount = script.Choice(5) == 0 ? 0 : 3;
    const float to[] = {forward.X(), forward.Y(), forward.Z()};
    const int cascades = script.Choice(7), near = script.Choice(6) - 1;
    engine.RenderShadowDepthScene(matrices, distances, to, cascades, near, 64 << script.Choice(4), casters);
}

void Change(Engine& engine, Script& script)
{
    switch (script.Choice(13))
    {
        case 0:
            engine.SetFogColor(SomeColor(script));
            break;
        case 1:
            engine.SetGamma(script.Choice(4) == 0 ? 1 : Between(script, 0.2f, 3));
            break;
        case 2:
        case 3:
            engine.SetNightVision(script.Choice(4) == 0);
            // Small steps too, which are ignored.
            engine.EnableNightEye(script.Flag() ? Between(script, 0, 0.03f) : Between(script, 0, 1));
            break;
        case 4:
            engine.EnableSunLight(script.Flag());
            break;
        case 5:
        {
            const float first = Between(script, 0, script.Flag() ? 0.004f : 1), second = Between(script, 0, 1);
            engine.SetGrassParams(first, script.Flag() ? 0 : second, 0.25f, 0.5f);
            break;
        }
        case 6:
            Glob.time = Foundation::Time(static_cast<int>(script.Bits() & 0xffffff));
            break;
        case 7:
            Glob.clock.SetTimeInYear(Between(script, 0, 1));
            GScene->MainLight()->Recalculate();
            GScene->MainLight()->SetDiffuse(SomeColor(script));
            break;
        case 8:
        {
            const float visibility = Between(script, 50, 1500);
            GScene->SetTacticalVisibility(visibility, script.Flag() ? visibility : 0);
            break;
        }
        case 9:
            CastShadows(engine, script);
            break;
        case 10:
            engine.SetMultitexturing(script.Choice(3) != 0);
            break;
        case 11:
        {
            Draw2DPars pars;
            pars.mip = SomeMip(script);
            pars.SetColor(PackedColor(script.Bits()));
            pars.Init();
            engine.Draw2D(pars, Rect2DAbs(10, 10, 100, 50), Rect2DClipAbs);
            break;
        }
        case 12:
            // The next shaders to be made may be those for the gamma.
            FakeGL::Get().failShaderIn = script.Choice(3);
            FakeGL::Get().failLinkIn = script.Choice(2);
            engine.SetGamma(2);
            break;
    }
}

// Makes the shaders again, in the ways the game has.
void Restart(Stage& stage, Script& script)
{
    switch (script.Choice(5))
    {
        case 0:
            GEngine->OnWindowResized(200 + script.Choice(256), 200 + script.Choice(256));
            break;
        case 1:
            GEngine->SwitchRes(200 + script.Choice(256), 200 + script.Choice(256), 32);
            break;
        case 2:
        case 3:
            static int rate = 60;
            GEngine->OnFullscreenChanged(false);
            GEngine->SwitchRefreshRate(++rate);
            break;
        case 4:
            // A new engine after one that has drawn.
            stage.Stop();
            stage.Start();
            break;
    }
}
} // namespace

// The programs and the file that keeps them, then the constants while things get drawn.
ORACLE_OP(gl33_shader)
{
    Script script(in.data);
    Stage stage(out);
    const ProgramFile programs(stage);
    SomeFailures(script);
    if (script.Choice(3) == 0)
        WriteOverrides(script, stage);
    stage.Start();
    programs.Describe(out);
    if (script.Choice(4) == 0)
    {
        // The game starts a second time.
        stage.Stop();
        programs.Damage(script);
        SomeFailures(script);
        stage.Start();
        programs.Describe(out);
    }
    std::vector<Shape*> shapes;
    for (int frame = 0; frame < 16 && script.More(); frame++)
    {
        if (script.Choice(3) == 0)
        {
            programs.Damage(script);
            SomeFailures(script);
            Restart(stage, script);
            programs.Describe(out);
        }
        Engine& engine = *GEngine;
        engine.InitDraw(script.Flag(), PackedColor(script.Bits()));
        for (int steps = script.Choice(16); steps > 0 && script.More(); steps--)
        {
            if (script.Flag())
                DrawTriangle(engine, shapes, script);
            else
                Change(engine, script);
        }
        engine.FinishDraw();
        engine.NextFrame();
    }
    stage.Stop();
}
