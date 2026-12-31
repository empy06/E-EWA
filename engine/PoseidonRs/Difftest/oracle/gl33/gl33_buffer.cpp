#include "Stage.hpp"

#include <Poseidon/Graphics/Rendering/Frame/Frame.hpp>

#include <fstream>
#include <iterator>
#include <memory>
#include <tuple>

using namespace Oracle;

// Buffers of shapes and of the queue, render targets and shadow maps.
namespace
{
void NoteFile(Dump& out, const std::string& path)
{
    std::ifstream file(path, std::ios::binary);
    const std::string content(std::istreambuf_iterator<char>(file), {});
    out.Blob("file", content.data(), content.size());
    std::filesystem::remove(path);
}

// Makes one of the next calls fail, mostly not.
void SomeFailure(Script& script, int& in)
{
    const int when = script.Choice(12);
    in = when < 4 ? when + 1 : 0;
}

// Like SomeShape, but also with too few faces, corners or vertices for a buffer.
Shape* OddShape(Script& script)
{
    const int vertices = script.Choice(12);
    Shape* shape = new Shape;
    shape->ReallocTable(vertices);
    for (int i = 0; i < vertices; i++)
    {
        shape->SetPos(i) = VectorBetween(script, -8, 8);
        shape->SetNorm(i) = VectorBetween(script, -1, 1);
        shape->SetClip(i, 0);
        const float u = Between(script, 0, 2);
        shape->SetUV(i, u, Between(script, 0, 2));
    }
    for (int section = vertices > 0 ? script.Choice(4) : 0; section > 0; section--)
    {
        PolyProperties look;
        look.SetTexture(nullptr);
        look.SetSpecial(1 << section);
        const bool lines = script.Choice(4) == 0;
        for (int faces = 1 + script.Choice(3); faces > 0; faces--)
        {
            Poly face;
            face.Init();
            face.CopyProperties(look);
            face.SetN(lines ? 2 : 3 + script.Choice(5));
            for (int i = 0; i < face.N(); i++)
                face.Set(i, script.Choice(vertices));
            shape->Faces().Add(face);
        }
    }
    shape->FindSections();
    shape->*Get(ShapeBuffer{}) = GEngine->CreateVertexBuffer(*shape, static_cast<VBType>(script.Choice(4)));
    return shape;
}

void Draw(Engine& engine, Shape& shape, Script& script)
{
    LightList lamps;
    const render::LegacySpec spec = render::SplitLegacy(SomeFlags(script));
    engine.PrepareMeshTL(lamps, SomeTransform(script), spec);
    const TLMaterial material = SomeMaterial(script);
    const bool dynamic = script.Flag();
    if (shape.GetVertexBuffer())
        engine.BeginMeshTL(shape, 0, dynamic);
    const int copies = script.Choice(3) == 0 ? script.Choice(4) : 0;
    if (copies > 0)
    {
        engine.InstancedRunReset();
        for (int i = 0; i < copies; i++)
            engine.InstancedRunAdd(SomeTransform(script));
        engine.BeginInstancedRunUpload();
    }
    if (shape.NSections() > 0)
    {
        // Sections that look the same are drawn together.
        const int from = script.Choice(shape.NSections()), to = from + 1 + script.Choice(shape.NSections() - from);
        shape.GetSection(from).PrepareTL(material, lamps, render::MergeLegacy(spec));
        engine.DrawSectionTL(shape, from, to);
    }
    if (copies > 0)
        engine.EndInstancedRun();
    engine.EndMeshTL(shape);
}

void DrawSomeRect(Engine& engine, Script& script)
{
    Draw2DPars pars;
    pars.mip = SomeMip(script);
    pars.SetColor(PackedColor(script.Bits()));
    pars.Init();
    engine.Draw2D(pars, Rect2DAbs(Between(script, 0, 90), 5, 30, 40), Rect2DClipAbs);
}

void ClearSome(Engine& engine, Script& script)
{
    const bool depth = script.Flag(), color = script.Flag();
    engine.Clear(depth, color, PackedColor(script.Bits()));
}

bool SomeReset(Engine& engine, Script& script)
{
    auto& backend = static_cast<EngineGL33&>(engine);
    return script.Flag() ? backend.Reset() : backend.ResetHard();
}
} // namespace

ORACLE_OP(gl33_buffer_shape)
{
    Script script(in.data);
    Stage stage(out);
    Engine& engine = stage.Start();
    FakeGL& gl = FakeGL::Get();
    std::vector<Ref<Shape>> shapes;
    engine.InitDraw(true);
    for (int steps = 0; steps < 60 && script.More(); steps++)
    {
        const int step = script.Choice(12);
        out.Int("step", step);
        if (step < 4 || shapes.empty())
        {
            SomeFailure(script, gl.failMapIn);
            shapes.push_back(step == 0 ? SomeShape(script) : OddShape(script));
            out.Int("buffer", shapes.back()->GetVertexBuffer() != nullptr);
            gl.failMapIn = 0;
            stage.NoteErrors();
            continue;
        }
        const size_t index = script.Choice(static_cast<unsigned>(shapes.size()));
        Shape& shape = *shapes[index];
        switch (step)
        {
            case 4:
            case 5:
            case 6:
                Draw(engine, shape, script);
                break;
            case 7:
                // An animation. It may leave out vertices, but never adds any.
                if (script.Choice(4) == 0)
                    shape.ReallocTable(script.Choice(shape.NVertex() + 1));
                for (int i = 0; i < shape.NVertex(); i++)
                    shape.SetPos(i) = VectorBetween(script, -9, 9);
                shape.InvalidateBuffer();
                SomeFailure(script, gl.failMapIn);
                if (shape.GetVertexBuffer())
                    shape.GetVertexBuffer()->Update(shape, script.Flag());
                gl.failMapIn = 0;
                break;
            case 8:
                if (script.Flag())
                    shape.ReleaseVBuffer();
                else
                    shapes.erase(shapes.begin() + static_cast<std::ptrdiff_t>(index));
                break;
            case 9:
                ClearSome(engine, script);
                DrawSomeRect(engine, script);
                break;
            case 10:
                engine.FinishDraw();
                engine.NextFrame();
                if (script.Choice(3) == 0)
                    out.Int("reset", SomeReset(engine, script));
                engine.InitDraw(script.Flag());
                break;
            case 11:
            {
                render::frame::Draw draw;
                draw.mesh.vao = script.Choice(3);
                draw.indexBegin = script.Choice(9);
                draw.indexCount = script.Choice(3) * 3;
                draw.textures[0].id = script.Choice(3);
                draw.textures[1].id = script.Choice(3);
                engine.EmitDraw(draw);
                break;
            }
        }
        stage.NoteErrors();
    }
    out.Int("compared", !shapes.empty() ? engine.CompareBuffers(*shapes[0], *shapes[0]) : 0);
    engine.FinishDraw();
    shapes.clear();
    stage.Stop();
}

ORACLE_OP(gl33_buffer_target)
{
    Script script(in.data);
    Stage stage(out);
    FakeGL& gl = FakeGL::Get();
    gl.maxSamples = 1 << script.Choice(5);
    SomeFailure(script, gl.failFramebufferIn);
    Engine& engine = stage.Start(96, 64);
    for (int steps = 0; steps < 60 && script.More(); steps++)
    {
        const int step = script.Choice(16);
        out.Int("step", step);
        switch (step)
        {
            case 0:
                engine.SetRenderScale(script.Flag() ? Between(script, 0.9f, 2.2f) : 1.0f + script.Choice(3) * 0.0008f);
                break;
            case 1:
                engine.SetMsaaSamples(script.Choice(20) - 1);
                break;
            case 2:
                SomeFailure(script, gl.failFramebufferIn);
                engine.OnWindowResized(20 + script.Choice(200), 20 + script.Choice(200));
                break;
            case 3:
                SomeFailure(script, gl.failFramebufferIn);
                break;
            case 4:
                gl.maxSamples = script.Choice(17);
                break;
            case 5:
            {
                uint8_t color[3] = {1, 2, 3};
                const int x = script.Choice(110) - 5, y = script.Choice(80) - 5;
                out.Int("sampled", engine.SamplePixel(x, y, script.Choice(8) == 0 ? nullptr : color));
                out.Int("color", color[0] << 16 | color[1] << 8 | color[2]);
                break;
            }
            case 6:
                out.Int("not black", engine.SampleBackBufferNonBlack());
                break;
            case 7:
            case 8:
            {
                static const char* const names[] = {"/shot.png", "/shot.bmp", "/shot"};
                const std::string base = stage.Folder() + names[script.Choice(3)];
                engine.Screenshot(base.c_str());
                if (step == 7)
                    engine.FlushPendingScreenshot(); // else at the end of the frame
                else
                    engine.NextFrame();
                for (const char* extension : {"", ".png", ".bmp"})
                    NoteFile(out, base + extension);
                break;
            }
            case 9:
            case 10:
                engine.FinishDraw();
                engine.NextFrame();
                engine.InitDraw(script.Flag(), PackedColor(script.Bits()));
                break;
            case 11:
                DrawSomeRect(engine, script);
                break;
            case 12:
                ClearSome(engine, script);
                break;
            case 13:
                engine.SetGamma(script.Flag() ? 1 : Between(script, 0.5f, 2));
                break;
            case 14:
                out.Int("reset", SomeReset(engine, script));
                break;
            case 15:
            {
                // As with a window that has been minimized.
                glViewport(0, 0, script.Choice(3), script.Choice(3));
                out.Int("not black", engine.SampleBackBufferNonBlack());
                uint8_t color[3] = {};
                out.Int("sampled", engine.SamplePixel(script.Choice(3), script.Choice(3), color));
                break;
            }
        }
        out.Float("scale", engine.GetRenderScale());
        out.Int("samples", engine.GetMsaaSamples());
        out.Int("coverage", engine.GetAlphaToCoverage());
        stage.NoteErrors();
    }
    engine.FinishDraw();
    stage.Stop();
}

namespace
{
// Numbers for vertices and matrices.
std::vector<float> SomeNumbers(Script& script, size_t count)
{
    std::vector<float> numbers(count);
    const float step = Between(script, 0.1f, 3);
    for (size_t i = 0; i < count; i++)
        numbers[i] = step * static_cast<float>(i % 17) - 4;
    return numbers;
}

// A resolution of 0 leaves it to the script.
void DrawShadows(Engine& engine, Script& script, Texture* broken, int resolution = 0)
{
    const bool pictures = FakeGL::Get().context;
    static const int resolutions[] = {16, 64, 100, 16, 64, 0, -1};
    const int count = script.Choice(4) == 0 ? script.Choice(7) - 1 : 4;
    if (resolution == 0)
        resolution = resolutions[script.Choice(7)];
    const std::vector<float> projections = SomeNumbers(script, 16 * 6), splits = SomeNumbers(script, 6),
                             forward = SomeNumbers(script, 3);
    const int solid = script.Choice(4) == 0 ? script.Choice(4) : 3 * script.Choice(20), corners = 3 * script.Choice(9);
    const std::vector<float> points = SomeNumbers(script, 3 * solid), leaves = SomeNumbers(script, 5 * corners);
    std::vector<Engine::ShadowCasterBatch> batches(script.Choice(4));
    for (size_t i = 0; i < batches.size(); i++)
    {
        batches[i].texture = script.Choice(8) == 0 || !pictures ? broken : SomeTexture(script);
        batches[i].firstVertex = static_cast<int>(3 * i);
        batches[i].vertexCount = script.Choice(4) * 3 / 2;
    }
    Engine::ShadowCasterSet casters;
    casters.solidXYZ = script.Choice(8) == 0 ? nullptr : points.data();
    casters.solidVertexCount = solid;
    casters.alphaXYZUV = script.Choice(8) == 0 ? nullptr : leaves.data();
    casters.alphaVertexCount = corners;
    casters.alphaBatches = batches.data();
    casters.alphaBatchCount = static_cast<int>(batches.size());
    engine.RenderShadowDepthScene(script.Choice(16) == 0 ? nullptr : projections.data(), splits.data(), forward.data(),
                                  count, script.Choice(7) - 1, resolution, casters);
}

void Probe(Engine& engine, Script& script, Dump& out)
{
    const int resolution = script.Choice(8) == 0 ? 0 : 8 << script.Choice(3), count = script.Choice(5) * 2;
    const std::vector<float> projection = SomeNumbers(script, 16), points = SomeNumbers(script, 3 * count + 1);
    std::vector<float> depth(resolution * resolution, 1.0f);
    const int missing = script.Choice(12);
    out.Int("probed",
            engine.ShadowDepthProbe(missing == 1 ? nullptr : projection.data(), missing == 2 ? nullptr : points.data(),
                                    count, resolution, missing == 3 ? nullptr : depth.data()));
    out.Blob("depth", depth.data(), depth.size() * 4);
}

void ChangeShadows(Engine& engine, Script& script)
{
    Engine::ShadowMapTuning tuning = engine.GetShadowMapTuning();
    tuning.enabled = script.Choice(4) != 0;
    tuning.darkness = Between(script, 0, 1);
    tuning.fadeRange = Between(script, 0, 90);
    engine.SetShadowMapTuning(tuning);
    engine.SetShadowMapSunFactor(Between(script, -0.2f, 1.2f));
}
} // namespace

ORACLE_OP(gl33_buffer_shadow)
{
    Script script(in.data);
    Stage stage(out);
    Engine& engine = stage.Start(96, 64);
    FakeGL& gl = FakeGL::Get();
    engine.SetShadowMapsEnabled(true);
    // A texture whose file is gone before its pixels have been loaded.
    const std::string path = stage.Folder() + "/gone.paa";
    std::filesystem::copy_file(static_cast<const char*>(Fixture("paa/synthetic_argb4444.paa")), path);
    Ref<Texture> broken = engine.TextBank()->Load(path.c_str());
    std::filesystem::remove(path);

    Ref<Shape> shape = SomeShape(script);
    const auto fail = [&]
    {
        const int what = script.Choice(3);
        SomeFailure(script, what == 0 ? gl.failShaderIn : what == 1 ? gl.failLinkIn : gl.failFramebufferIn);
    };
    fail();
    engine.InitDraw(true);
    for (int steps = 0; steps < 60 && script.More(); steps++)
    {
        const int step = script.Choice(14);
        out.Int("step", step);
        switch (step)
        {
            case 0:
            case 1:
            case 2:
            case 3:
            case 4:
                DrawShadows(engine, script, broken);
                break;
            case 5:
                Probe(engine, script, out);
                break;
            case 6:
            {
                const std::string picture = stage.Folder() + "/map.png";
                out.Int("dumped", engine.DumpShadowMap(script.Choice(8) == 0 ? nullptr : picture.c_str()));
                NoteFile(out, picture);
                break;
            }
            case 7:
                out.Int("cache is right", engine.ShadowMapCacheSelfTest());
                break;
            case 8:
            case 9:
                Draw(engine, *shape, script);
                break;
            case 10:
                ChangeShadows(engine, script);
                break;
            case 11:
                engine.FinishDraw();
                engine.NextFrame();
                if (script.Choice(4) == 0)
                    engine.ResetForRemount();
                engine.InitDraw(true);
                break;
            case 12:
                fail();
                break;
            case 13:
            {
                // The maps cannot be made, and are wanted again.
                const int resolution = 16 << script.Choice(3);
                gl.failFramebufferIn = 1 + script.Choice(2);
                DrawShadows(engine, script, nullptr, resolution);
                gl.failFramebufferIn = 0;
                DrawShadows(engine, script, nullptr, resolution);
                break;
            }
        }
        stage.NoteErrors();
    }
    engine.FinishDraw();
    shape.Free();
    broken.Free();
    stage.Stop();
}

namespace Oracle
{
ORACLE_EXPOSE(EngineWindow, &EngineGL33::_sdlWindow)
ORACLE_EXPOSE(EngineWidth, &EngineGL33::_w)
ORACLE_EXPOSE(EngineHeight, &EngineGL33::_h)
} // namespace Oracle

namespace
{
// A picture without a window, or with one that has no width or height.
void DrawMinimized(Engine& engine, Script& script, Dump& out, const std::string& folder)
{
    auto& backend = static_cast<EngineGL33&>(engine);
    SDL_Window*& window = backend.*Get(EngineWindow{});
    int& width = backend.*Get(EngineWidth{});
    int& height = backend.*Get(EngineHeight{});
    const auto before = std::tuple(window, width, height);
    engine.FinishDraw();
    window = nullptr;
    width = script.Choice(2) * 7;
    height = script.Choice(2) * 5;
    FakeGL::Get().failFramebufferIn = script.Choice(3);
    const std::string picture = folder + "/screen.png";
    if (script.Flag())
        engine.Screenshot(picture.c_str());
    engine.NextFrame();
    out.Int("not black", engine.SampleBackBufferNonBlack());
    std::tie(window, width, height) = before;
    NoteFile(out, picture);
    engine.InitDraw(true);
}
} // namespace

// Three engines, one after the other. Shapes with their buffers can outlive them.
ORACLE_OP(gl33_buffer_second)
{
    Script script(in.data);
    Stage stage(out);
    FakeGL& gl = FakeGL::Get();
    std::vector<Ref<Shape>> shapes;
    for (int round = 0; round < 3; round++)
    {
        out.Int("round", round);
        Engine& engine = stage.Start(96, 64);
        engine.SetShadowMapsEnabled(true);
        engine.InitDraw(true);
        for (int steps = 0; steps < 20 && script.More(); steps++)
        {
            const int step = script.Choice(10);
            out.Int("step", step);
            switch (step)
            {
                case 0:
                    engine.SetRenderScale(Between(script, 0.9f, 2.2f));
                    break;
                case 1:
                    engine.SetMsaaSamples(script.Choice(20) - 1);
                    break;
                case 2:
                    engine.FinishDraw();
                    engine.NextFrame();
                    engine.InitDraw(true);
                    break;
                case 3:
                    gl.context = script.Flag();
                    DrawShadows(engine, script, nullptr);
                    gl.context = true;
                    break;
                case 4:
                    Probe(engine, script, out);
                    break;
                case 5:
                {
                    const std::string picture = stage.Folder() + "/map.png";
                    out.Int("dumped", engine.DumpShadowMap(picture.c_str()));
                    NoteFile(out, picture);
                    break;
                }
                case 6:
                    shapes.push_back(OddShape(script));
                    break;
                case 7:
                    if (!shapes.empty())
                        Draw(engine, *shapes[script.Choice(static_cast<int>(shapes.size()))], script);
                    break;
                case 8:
                    DrawMinimized(engine, script, out, stage.Folder());
                    break;
                case 9:
                    out.Int("reset", SomeReset(engine, script));
                    break;
            }
            out.Float("scale", engine.GetRenderScale());
            out.Int("samples", engine.GetMsaaSamples());
            out.Int("coverage", engine.GetAlphaToCoverage());
            stage.NoteErrors();
        }
        engine.FinishDraw();
        stage.Stop();
        if (script.Flag() && !shapes.empty())
            shapes.erase(shapes.begin());
    }
}

// Without an OpenGL, the engine stays, but does nothing. The game ends then, so it is not deleted here.
ORACLE_OP(gl33_buffer_none)
{
    Script script(in.data);
    Stage stage(out);
    FakeGL::Get().context = false;
    Engine& engine = *CreateEngineGL33(96, 64, true, 32);
    out.Int("able to draw", engine.IsAbleToDraw());
    engine.SetRenderScale(Between(script, 0, 3));
    out.Float("scale", engine.GetRenderScale());
    engine.SetMsaaSamples(script.Choice(20));
    out.Int("samples", engine.GetMsaaSamples());
    out.Int("coverage", engine.GetAlphaToCoverage());
    static_cast<EngineGL33&>(engine).CreateVB();
    static_cast<EngineGL33&>(engine).DestroyVB();
    ClearSome(engine, script);
    uint8_t color[3] = {};
    out.Int("sampled", engine.SamplePixel(1, 1, color));
    out.Int("not black", engine.SampleBackBufferNonBlack());
    render::frame::Draw draw;
    draw.mesh.vao = 1;
    draw.indexCount = 3;
    engine.EmitDraw(draw);
    Probe(engine, script, out);
    DrawShadows(engine, script, nullptr);
    out.Int("dumped", engine.DumpShadowMap("/tmp/none.png"));
    out.Int("cache is right", engine.ShadowMapCacheSelfTest());
}
