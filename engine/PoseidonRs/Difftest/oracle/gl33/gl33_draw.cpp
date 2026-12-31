#include "Stage.hpp"

#include <Poseidon/Graphics/Rendering/Frame/Frame.hpp>
#include <Poseidon/IO/ParamFile/ParamFile.hpp>
#include <Poseidon/UI/Settings/Presentation.hpp>

#include <fstream>

using namespace Oracle;

extern ParamFile Remaster;

// What the CPU has transformed, pictures in 2D, the queues that both go through, and the state of a
// draw.
namespace
{
// Pictures from files besides those of SomeTexture. Some have alpha, which decides about the queue.
class Pictures
{
  public:
    explicit Pictures(Engine& engine) : _engine(engine)
    {
        static const char* const names[] = {"argb4444", "dxt1", "dxt5", "ai88"};
        for (int i = 0; i < 4; i++)
        {
            const std::string name = std::string("paa/synthetic_") + names[i] + ".paa";
            _files[i] = engine.TextBank()->Load(Fixture(name.c_str()));
        }
    }
    MipInfo Some(Script& script)
    {
        const int index = script.Choice(6);
        if (index > 3)
            return SomeMip(script);
        // The first levels are often loaded only after something has been queued with a later one.
        const int level = script.Choice(3);
        return _engine.TextBank()->UseMipmap(_files[index], level, level);
    }

  private:
    Engine& _engine;
    Ref<Texture> _files[4];
};

// Flags that game code gives to flat pictures, or anything.
int QueueFlags(Script& script)
{
    static const int common[] = {DefSpecFlags2D,
                                 NoZBuf | IsAlpha | ClampU | ClampV | IsAlphaFog,
                                 NoZWrite | IsAlpha | IsAlphaFog,
                                 NoZBuf | IsLight,
                                 IsShadow | IsAlphaFog,
                                 IsTransparent | ClampU,
                                 0,
                                 DetailTexture | FogDisabled,
                                 GrassTexture | IsTransparent,
                                 GrassTexture | NoZWrite};
    const int index = script.Choice(20);
    return index < 10 ? common[index] : SomeFlags(script);
}

void FillMesh(TLVertexTable& mesh, Script& script, int count)
{
    for (int i = 0; i < count; i++)
    {
        const int index = mesh.AddPos();
        TLVertex& vertex = mesh.SetVertex(index);
        // More would only make the scripts longer.
        const bool same = i >= 40;
        vertex = same ? mesh.GetVertex(i - 40) : TLVertex{};
        mesh.SetClip(index, same ? mesh.Clip(i - 40) : script.Choice(6) == 0 ? 1 << script.Choice(8) : 0);
        if (same)
        {
            vertex.pos[0] += 1;
            continue;
        }
        vertex.pos = Vector3P(Between(script, -40, 700), Between(script, -40, 520), Between(script, 0, 1));
        vertex.rhw = Between(script, 0, 1);
        vertex.color = PackedColor(script.Bits());
        vertex.specular = PackedColor(script.Bits());
        vertex.t0 = {Between(script, 0, 1), Between(script, 0, 1)};
        vertex.t1 = {Between(script, 0, 1), Between(script, 0, 1)};
    }
}

void AddFaces(Shape& shape, Script& script, int vertices, int count)
{
    for (; count > 0; count--)
    {
        Poly face;
        face.Init();
        face.SetN(script.Choice(8) == 0 ? script.Choice(12) : 3 + script.Choice(2));
        for (int i = 0; i < face.N(); i++)
            face.Set(i, script.Choice(vertices));
        shape.Faces().Add(face);
    }
}

void DrawSoup(Engine& engine, Pictures& pictures, Script& script)
{
    TLVertexTable mesh;
    static const int sizes[] = {4, 8, 12, 20, 40, 0, 1500, 3500};
    const int vertices = sizes[script.Choice(8)];
    FillMesh(mesh, script, vertices);
    const render::LegacySpec spec = render::SplitLegacy(SomeFlags(script));
    if (script.Flag())
        engine.PrepareMesh(spec);
    engine.BeginMesh(mesh, spec);
    for (int parts = vertices > 0 ? 1 + script.Choice(4) : 0; parts > 0; parts--)
    {
        const MipInfo mip = pictures.Some(script);
        engine.PrepareTriangle(mip, QueueFlags(script));
        const unsigned range = std::min(vertices, 256);
        switch (script.Choice(6))
        {
            case 0:
            case 1:
            {
                std::vector<VertexIndex> corners(3 + script.Choice(5));
                for (VertexIndex& corner : corners)
                    corner = script.Choice(range);
                // Sometimes more than a queue has room for.
                const int size = static_cast<int>(corners.size());
                for (int copies = script.Choice(12) == 0 ? 700 : 1 + script.Choice(3); copies > 0; copies--)
                    engine.DrawPolygon(corners.data(), size);
                engine.DrawPolygon(corners.data(), 2);
                break;
            }
            case 2:
            case 3:
            {
                Shape shape;
                AddFaces(shape, script, range, script.Choice(6));
                const Offset begin = shape.BeginFaces();
                engine.DrawSection(shape.Faces(), begin, shape.EndFaces());
                break;
            }
            case 4:
            {
                const int first = script.Choice(range);
                engine.DrawPoints(first, first + script.Choice(range - first));
                break;
            }
            case 5:
                engine.DrawLine(script.Choice(range), script.Choice(range));
                break;
        }
    }
    engine.EndMesh(mesh);
}

void DrawFlat(Engine& engine, Pictures& pictures, Script& script)
{
    const MipInfo mip = pictures.Some(script);
    const int flags = QueueFlags(script);
    const Rect2DAbs all(0, 0, static_cast<float>(engine.Width()), static_cast<float>(engine.Height()));
    const Rect2DAbs some(Between(script, 0, 300), Between(script, 0, 200), Between(script, 0, 400), 200);
    const Rect2DAbs& clip = script.Flag() ? all : some;
    switch (script.Choice(5))
    {
        case 0:
        {
            Draw2DPars pars;
            pars.mip = mip;
            pars.SetColor(PackedColor(script.Bits()));
            pars.Init();
            pars.spec = flags;
            const float x = Between(script, -100, 640), y = Between(script, -100, 480);
            engine.Draw2D(pars, Rect2DAbs(x, y, Between(script, 0, 300), Between(script, 0, 300)), clip);
            break;
        }
        case 1:
        case 2:
        {
            // A regular shape, like those of the map, with up to 27 corners.
            const int corners = 2 + script.Choice(26);
            const float x = Between(script, -50, 690), y = Between(script, -50, 530), size = Between(script, 1, 400);
            const auto fill = [&](auto& vertex, int i)
            {
                const float angle = 6.2831853f * static_cast<float>(i) / static_cast<float>(corners);
                vertex.x = x + size * std::cos(angle);
                vertex.y = y + size * std::sin(angle);
                vertex.u = static_cast<float>(i) / 8;
                vertex.v = angle;
                vertex.color = PackedColor(0x80203040u * static_cast<unsigned>(i + 1));
            };
            Vertex2DAbs absolute[32];
            Vertex2DPixel pixel[32];
            for (int i = 0; i < corners; i++)
            {
                fill(absolute[i], i);
                fill(pixel[i], i);
            }
            if (script.Flag())
                engine.DrawPoly(mip, absolute, corners, clip, flags);
            else
                engine.DrawPoly(mip, pixel, corners, Rect2DPixel(clip.x, clip.y, clip.w, clip.h), flags);
            break;
        }
        case 3:
        {
            const Vector3 at(Between(script, -50, 700), Between(script, -50, 500), Between(script, 0, 1));
            const float w = Between(script, 0, 300), h = Between(script, 0, 300);
            engine.DrawDecal(at, Between(script, 0, 1), w, h, PackedColor(script.Bits()), mip, flags);
            break;
        }
        case 4:
        {
            const float x = Between(script, -100, 700), y = Between(script, -100, 500);
            const Line2DAbs line(x, y, script.Flag() ? x : Between(script, -100, 700), y);
            const PackedColor from(script.Bits()), to(script.Bits());
            engine.DrawLine(line, from, to, clip);
            break;
        }
    }
}

// Stars, which the game draws one after the other between a mesh and its end.
void DrawMany(Engine& engine, Pictures& pictures, Script& script)
{
    const int kinds = 1 + script.Choice(48);
    Draw2DPars pars;
    pars.mip = pictures.Some(script);
    pars.SetColor(PackedColor(script.Bits()));
    pars.Init();
    const int step = 1 + script.Choice(5);
    for (int i = 0; i < 2 * kinds; i++)
    {
        // Each one with another look, and so with another queue.
        pars.spec = (i * step % kinds) << 3;
        engine.Draw2D(pars, Rect2DAbs(static_cast<float>(i), 5, 30, 40), Rect2DClipAbs);
    }
}

void DrawShape(Engine& engine, Pictures& pictures, Shape& shape, Script& script)
{
    LightList lamps;
    const int flags = script.Choice(3) == 0 ? QueueFlags(script) : SomeFlags(script);
    const render::LegacySpec spec = render::SplitLegacy(flags);
    if (script.Choice(3) == 0)
        GScene->SetConstantColor(SomeColor(script));
    engine.PrepareMeshTL(lamps, SomeTransform(script), spec);
    const TLMaterial material = SomeMaterial(script);
    engine.BeginMeshTL(shape, 0, false);
    const int copies = script.Choice(3) == 0 ? script.Choice(5) : 0;
    if (copies > 0)
    {
        engine.InstancedRunReset();
        for (int i = 0; i < copies; i++)
            engine.InstancedRunAdd(SomeTransform(script));
        engine.BeginInstancedRunUpload();
    }
    engine.SetMaterial(material, lamps, spec);
    for (int i = 0; i < shape.NSections(); i++)
    {
        engine.PrepareTriangleTL(pictures.Some(script), render::SplitLegacy(QueueFlags(script)));
        engine.DrawSectionTL(shape, i, i + 1);
        // Has to be told, because it cannot be drawn more than once.
        if (copies > 0 && script.Choice(6) == 0)
            DrawFlat(engine, pictures, script);
        if (script.Choice(12) == 0)
            engine.UpdateProjection();
        if (script.Choice(12) == 0)
            engine.SetBias(script.Choice(20));
        if (script.Choice(6) == 0)
            engine.SetGrassParams(0.5f, script.Choice(2), 0.5f);
        if (script.Choice(12) == 0)
            engine.SetFogColor(SomeColor(script));
    }
    if (copies > 0)
        FakeGL::Get().Note("only instances", engine.EndInstancedRun());
    engine.EndMeshTL(shape);
}

void DrawPattern(Engine& engine, Script& script)
{
    static const char* const patterns[] = {"gradient3d", "colorbar", "clear_blue",  "clear_magenta", "quad2d",
                                           "lines2d",    "none",     "alpha_blend", "depth_test"};
    engine.DrawTestPattern(patterns[script.Choice(9)]);
}

void NoteDraws(Engine& engine, Dump& out)
{
    const std::vector<DrawItem>& draws = *engine.GetRecordedDraws();
    out.Int("draws", static_cast<int64_t>(engine.GetDrawItemCount()));
    out.Int("recorded", static_cast<int64_t>(draws.size()));
    for (const DrawItem& draw : draws)
    {
        out.Floats("world", &draw.worldMatrix._11, 16);
        const int64_t numbers[] = {static_cast<int64_t>(draw.passId),
                                   draw.bias,
                                   render::MergeLegacy(draw.specFlags),
                                   draw.texture != nullptr,
                                   draw.textureLevel,
                                   draw.sectionBegin,
                                   draw.sectionEnd,
                                   draw.firstIndex,
                                   draw.indexCount,
                                   draw.vertexBuffer != nullptr,
                                   draw.isTLDraw,
                                   draw.backendMeshHandle,
                                   draw.backendTextureHandle,
                                   draw.backendTexture1Handle};
        std::string text;
        for (int64_t number : numbers)
            text += std::to_string(number) + ' ';
        out.Text("draw", text);
    }
}

void NoteNumbers(Engine& engine, Dump& out)
{
    int viewport[4] = {};
    out.Int("has viewport", engine.GetGLViewport(viewport));
    for (int number : viewport)
        out.Int("viewport", number);
    float add = 0, factor = 0;
    engine.GetZCoefs(add, factor);
    out.Float("add", add);
    out.Float("factor", factor);
    out.Int("bias", engine.GetBias());
    out.Int("can bias", engine.CanZBias());
    out.Int("can grass", engine.CanGrass());
    out.Int("flat color", engine.GetDebugFlatColor());
    out.Int("coverage", engine.GetAlphaToCoverage());
    out.Int("3d", static_cast<EngineGL33&>(engine).IsIn3DPass());
    out.Int("triangles", Poseidon::gPerfDrawCalls);
}

void ChangeLook(Engine& engine, Script& script)
{
    switch (script.Choice(13))
    {
        case 0:
        case 1:
        case 2:
            engine.EnableReorderQueues(script.Choice(4) != 0);
            break;
        case 3:
            engine.SetPassKindHint(static_cast<render::PassKindHint>(script.Choice(3)));
            break;
        case 4:
            engine.SetMultitexturing(script.Choice(4) != 0);
            break;
        case 5:
            engine.SetShadowFactor(script.Choice(256));
            break;
        case 6:
            engine.SetBias(script.Choice(20));
            break;
        case 7:
            engine.EnableSunLight(script.Flag());
            break;
        case 8:
            if (script.Flag())
                engine.SetAlphaToCoverage(script.Flag());
            else
                engine.SetDebugFlatColor(script.Flag());
            break;
        case 9:
        case 10:
        {
            auto& aspect = AspectRatio::Live();
            const bool all = script.Choice(3) == 0;
            aspect.overrideEnabled = aspect.manualRect = true;
            aspect.rectL = all ? 0 : Between(script, 0, 0.6f);
            aspect.rectT = all ? 0 : Between(script, 0, 0.6f);
            // Sometimes less than a pixel is left.
            aspect.rectR = all ? 1 : Between(script, 0.5f, 1);
            aspect.rectB = all ? 1 : Between(script, 0.5f, 1);
            Presentation::Apply(engine.Width(), engine.Height());
            break;
        }
        case 11:
            engine.EnableNightEye(Between(script, 0, 1));
            break;
        case 12:
            engine.SetGrassParams(Between(script, 0, 1), Between(script, 0, 1));
            break;
    }
}

void NextFrame(Engine& engine, Script& script, Dump& out)
{
    NoteDraws(engine, out);
    engine.FinishDraw();
    engine.NextFrame();
    auto& backend = static_cast<EngineGL33&>(engine);
    switch (script.Choice(16))
    {
        case 0:
            out.Int("reset", backend.Reset());
            break;
        case 1:
            out.Int("reset", backend.ResetHard());
            break;
        case 2:
            engine.OnWindowResized(100 + script.Choice(256), 100 + script.Choice(256));
            break;
        case 3:
            engine.SetMsaaSamples(1 << script.Choice(4));
            break;
        case 4:
            engine.SetRenderScale(Between(script, 1, 2));
            break;
    }
    engine.InitDraw(script.Flag(), PackedColor(script.Bits()));
}

void Step(Stage& stage, Engine& engine, Pictures& pictures, Shape& shape, Script& script, Dump& out)
{
    const int step = script.Choice(24);
    out.Int("step", step);
    auto& backend = static_cast<EngineGL33&>(engine);
    switch (step)
    {
        case 0:
        case 1:
        case 2:
        case 3:
        case 4:
            DrawSoup(engine, pictures, script);
            break;
        case 5:
        case 6:
        case 7:
        case 8:
            DrawFlat(engine, pictures, script);
            break;
        case 9:
            DrawMany(engine, pictures, script);
            break;
        case 10:
        case 11:
        case 12:
        case 13:
            DrawShape(engine, pictures, shape, script);
            break;
        case 14:
            DrawPattern(engine, script);
            break;
        case 15:
        case 16:
        case 17:
            ChangeLook(engine, script);
            break;
        case 18:
            NextFrame(engine, script, out);
            break;
        case 19:
            NoteNumbers(engine, out);
            break;
        case 20:
            engine.FlushQueues();
            break;
        case 21:
            if (script.Flag())
                engine.BeginShadowPass();
            else
                engine.EndShadowPass();
            break;
        case 22:
            // While something may be queued.
            switch (script.Choice(6))
            {
                case 0:
                    engine.ResetForRemount();
                    break;
                case 1:
                    out.Int("reset", backend.Reset());
                    break;
                case 2:
                    out.Int("reset", backend.ResetHard());
                    break;
                case 3:
                case 4:
                    engine.TextBank()->ReleaseAllTextures();
                    break;
                case 5:
                    engine.Clear(script.Flag(), script.Flag(), PackedColor(script.Bits()));
                    break;
            }
            break;
        case 23:
            engine.BeginDebugGroup(script.Flag() ? "something" : nullptr);
            engine.EndDebugGroup();
            break;
    }
    stage.NoteErrors();
}

// The textures for details, which a draw only loads when it needs them. Some may not exist.
void WriteDetails(const Stage& stage, int present)
{
    static constexpr const char* names[] = {"detail", "specular", "grass", "waterBump"};
    std::string config = "class CfgDetailTextures {";
    for (int i = 0; i < 4; i++)
    {
        const std::string file = stage.Folder() + "/" + names[i] + ".paa";
        config += std::string(names[i]) + "=\"" + file + "\";";
        if (present >> i & 1)
            std::filesystem::copy_file(static_cast<const char*>(Fixture("paa/synthetic_dxt5.paa")), file);
    }
    const std::string path = stage.Folder() + "/remaster.cpp";
    std::ofstream(path) << config << "};";
    Remaster.Parse(path.c_str());
}
} // namespace

ORACLE_OP(gl33_draw)
{
    Script script(in.data);
    Stage stage(out);
    FakeGL& gl = FakeGL::Get();
    gl.missingExtensions = std::max(script.Choice(8) - 5, 0);
    static const float anisotropies[] = {16, 16, 1, 0, 8, 32};
    gl.maxAnisotropy = anisotropies[script.Choice(6)];
    WriteDetails(stage, script.Flag() ? 15 : script.Choice(16));
    Engine& engine = stage.Start();
    {
        Pictures pictures(engine);
        Ref<Shape> shape = SomeShape(script);
        engine.SetMsaaSamples(1 << script.Choice(3));
        engine.InitDraw(true);
        for (int steps = 0; steps < 150 && script.More(); steps++)
            Step(stage, engine, pictures, *shape, script, out);
        NoteDraws(engine, out);
        engine.FinishDraw();
    }
    stage.Stop();
}

// Nothing but what goes through the queues, until the buffers for vertices and indices are full.
ORACLE_OP(gl33_draw_queue)
{
    Script script(in.data);
    const int last = script.Choice(4); // the script is used up in the end
    Stage stage(out);
    WriteDetails(stage, 15);
    Engine& engine = stage.Start();
    {
        Pictures pictures(engine);
        engine.InitDraw(true);
        engine.EnableReorderQueues(true);
        for (int steps = 0; steps < 400 && script.More(); steps++)
        {
            switch (script.Choice(16))
            {
                default:
                    DrawFlat(engine, pictures, script);
                    break;
                case 0:
                case 1:
                case 2:
                case 3:
                    DrawSoup(engine, pictures, script);
                    break;
                case 4:
                    DrawMany(engine, pictures, script);
                    break;
                case 5:
                    if (script.Choice(4) == 0)
                        NextFrame(engine, script, out);
                    break;
                case 6:
                    engine.EnableReorderQueues(script.Choice(8) != 0);
                    break;
            }
        }
        if (last < 2)
        {
            // More than there is room for, which is an error, or so many that a quad fills the buffer.
            TLVertexTable mesh, quad;
            FillMesh(mesh, script, last == 0 ? MeshBufferLength + 1 : MeshBufferLength - 4);
            FillMesh(quad, script, 4);
            for (TLVertexTable* next : {&mesh, &quad, &quad})
            {
                engine.BeginMesh(*next, render::LegacySpec{});
                engine.PrepareTriangle(pictures.Some(script), QueueFlags(script));
                const VertexIndex corners[] = {0, 1, 2, 3};
                engine.DrawPolygon(corners, 4);
                engine.EndMesh(*next);
            }
        }
        NoteDraws(engine, out);
        engine.FinishDraw();
        NoteNumbers(engine, out);
    }
    stage.Stop();
}

// Three engines, one after the other. The first ones end in the middle of a frame.
ORACLE_OP(gl33_draw_second)
{
    Script script(in.data);
    Stage stage(out);
    WriteDetails(stage, 15);
    for (int round = 0; round < 3; round++)
    {
        out.Int("round", round);
        Engine& engine = stage.Start(320, 200);
        NoteNumbers(engine, out);
        {
            // SomeTexture keeps its textures, which belong to one engine.
            const MipInfo none(nullptr, 0);
            engine.InitDraw(true);
            for (int steps = 0; steps < 30 && script.More(); steps++)
            {
                switch (script.Choice(8))
                {
                    case 0:
                    case 1:
                    {
                        Draw2DPars pars;
                        pars.mip = none;
                        pars.SetColor(PackedColor(script.Bits()));
                        pars.Init();
                        pars.spec = QueueFlags(script);
                        engine.Draw2D(pars, Rect2DAbs(5, 5, 30, 40), Rect2DClipAbs);
                        break;
                    }
                    case 2:
                    case 3:
                    {
                        LightList lamps;
                        const render::LegacySpec spec = render::SplitLegacy(QueueFlags(script));
                        engine.PrepareMeshTL(lamps, SomeTransform(script), spec);
                        engine.PrepareTriangleTL(none, spec);
                        render::frame::Draw draw;
                        draw.mesh.vao = 1;
                        draw.indexCount = 3;
                        engine.EmitDraw(draw);
                        break;
                    }
                    case 4:
                    case 5:
                        ChangeLook(engine, script);
                        break;
                    case 6:
                        DrawPattern(engine, script);
                        break;
                    case 7:
                    {
                        engine.InstancedRunReset();
                        for (int i = script.Choice(4); i > 0; i--)
                            engine.InstancedRunAdd(SomeTransform(script));
                        engine.BeginInstancedRunUpload();
                        if (script.Flag())
                            out.Int("only instances", engine.EndInstancedRun());
                        break;
                    }
                }
            }
            NoteDraws(engine, out);
            if (script.Flag())
                engine.FinishDraw();
        }
        stage.Stop();
    }
}

// Without an OpenGL. The game ends then, so the engine is not deleted here.
ORACLE_OP(gl33_draw_none)
{
    Script script(in.data);
    Stage stage(out);
    FakeGL::Get().context = false;
    Engine& engine = *CreateEngineGL33(96, 64, true, 32);
    auto& backend = static_cast<EngineGL33&>(engine);
    engine.InitDraw(true);
    engine.DrawTestPattern("colorbar");
    engine.SetFogColor(SomeColor(script));
    engine.SetBias(script.Choice(20));
    engine.SetGamma(Between(script, 0, 3));
    engine.EnableReorderQueues(true);
    Draw2DPars pars;
    pars.mip = MipInfo(nullptr, 0);
    pars.Init();
    engine.Draw2D(pars, Rect2DAbs(5, 5, 30, 40), Rect2DAbs(0, 0, 96, 64));
    NoteNumbers(engine, out);
    out.Int("reset", backend.Reset());
    out.Int("reset", backend.ResetHard());
    engine.FinishDraw();
    NoteDraws(engine, out);
}
