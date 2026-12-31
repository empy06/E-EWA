#include "Stage.hpp"

#include <Poseidon/UI/Settings/Presentation.hpp>

using namespace Oracle;

namespace
{
Rect2DAbs SomeRect(Script& script)
{
    const float x = Between(script, -100, 600), y = Between(script, -100, 440);
    return Rect2DAbs(x, y, Between(script, 0, 400), Between(script, 0, 300));
}

Rect2DAbs SomeClip(Script& script)
{
    return script.Flag() ? Rect2DClipAbs : SomeRect(script);
}

void DrawFlat(Engine& engine, Script& script)
{
    switch (script.Choice(6))
    {
        case 0:
        {
            Draw2DPars pars;
            pars.mip = SomeMip(script);
            pars.colorTL = PackedColor(script.Bits());
            pars.colorTR = PackedColor(script.Bits());
            pars.colorBL = PackedColor(script.Bits());
            pars.colorBR = PackedColor(script.Bits());
            pars.Init();
            const float u = Between(script, -1, 1), v = Between(script, -1, 1);
            pars.SetU(u, u + Between(script, 0, 2));
            pars.SetV(v, v + Between(script, 0, 2));
            if (script.Flag())
                pars.spec = SomeFlags(script);
            const Rect2DAbs rect = SomeRect(script);
            engine.Draw2D(pars, rect, SomeClip(script));
            break;
        }
        case 1:
        {
            Vertex2DAbs corners[4];
            const MipInfo mip = SomeMip(script);
            const int count = 3 + script.Choice(2);
            for (Vertex2DAbs& corner : corners)
            {
                corner.x = Between(script, -200, 900);
                corner.y = Between(script, -200, 700);
                corner.u = Between(script, 0, 1);
                corner.v = Between(script, 0, 1);
                corner.color = PackedColor(script.Bits());
            }
            const Rect2DAbs clip = SomeClip(script);
            engine.DrawPoly(mip, corners, count, clip, script.Flag() ? DefSpecFlags2D : SomeFlags(script));
            break;
        }
        case 2:
        {
            Vertex2DPixel corners[4];
            const MipInfo mip = SomeMip(script);
            const int count = 3 + script.Choice(2);
            for (Vertex2DPixel& corner : corners)
            {
                corner.x = Between(script, -200, 900);
                corner.y = Between(script, -200, 700);
                corner.u = Between(script, 0, 1);
                corner.v = Between(script, 0, 1);
                corner.color = PackedColor(script.Bits());
            }
            const Rect2DAbs clip = SomeClip(script);
            engine.DrawPoly(mip, corners, count, Rect2DPixel(clip.x, clip.y, clip.w, clip.h),
                            script.Flag() ? DefSpecFlags2D : SomeFlags(script));
            break;
        }
        case 3:
        {
            const float x = Between(script, -100, 700), y = Between(script, -100, 500);
            const Line2DAbs line(x, y, Between(script, -100, 700), Between(script, -100, 500));
            const PackedColor from(script.Bits()), to(script.Bits());
            engine.DrawLine(line, from, to, SomeClip(script));
            break;
        }
        case 4:
        {
            const Vector3 at(Between(script, -50, 700), Between(script, -50, 500), Between(script, 0, 1));
            const float rhw = Between(script, 0, 1), w = Between(script, 1, 90), h = Between(script, 1, 90);
            const PackedColor color(script.Bits());
            const MipInfo mip = SomeMip(script);
            engine.DrawDecal(at, rhw, w, h, color, mip, SomeFlags(script));
            break;
        }
        case 5:
        {
            static const char* const patterns[] = {"gradient3d", "colorbar", "depthtest", "alphablend", "none"};
            engine.DrawTestPattern(patterns[script.Choice(5)]);
            break;
        }
    }
}

void DrawMesh(Engine& engine, Script& script)
{
    static std::vector<Shape*> shapes;
    if (shapes.size() < 4)
        shapes.push_back(SomeShape(script));
    Shape& shape = *shapes[script.Choice(static_cast<unsigned>(shapes.size()))];
    const Matrix4 place = SomeTransform(script);
    LightList lamps;
    SomeLamps(script, lamps);
    const render::LegacySpec spec = render::SplitLegacy(SomeFlags(script));
    if (script.Choice(4) == 0)
        GScene->SetConstantColor(SomeColor(script));
    engine.PrepareMeshTL(lamps, place, spec);
    const TLMaterial material = SomeMaterial(script);
    engine.BeginMeshTL(shape, 0, script.Flag());
    const int copies = script.Choice(6) == 0 ? script.Choice(4) : 0;
    if (copies > 0)
    {
        engine.InstancedRunReset();
        for (int i = 0; i < copies; i++)
            engine.InstancedRunAdd(SomeTransform(script));
        engine.BeginInstancedRunUpload();
    }
    for (int i = 0; i < shape.NSections(); i++)
    {
        shape.GetSection(i).PrepareTL(material, lamps, render::MergeLegacy(spec));
        engine.DrawSectionTL(shape, i, i + 1);
    }
    if (copies > 0)
        FakeGL::Get().Note("only instances", engine.EndInstancedRun());
    engine.EndMeshTL(shape);
}

void ChangeSettings(Engine& engine, Script& script)
{
    switch (script.Choice(14))
    {
        case 0:
            engine.SetFogColor(SomeColor(script));
            break;
        case 1:
            engine.SetGamma(Between(script, 0.5f, 2));
            break;
        case 2:
            engine.SetBias(script.Choice(20));
            break;
        case 3:
            engine.EnableNightEye(script.Flag() ? 0 : Between(script, 0, 1));
            break;
        case 4:
            engine.EnableSunLight(script.Flag());
            break;
        case 5:
            engine.SetGrassParams(Between(script, 0, 1), Between(script, 0, 1), Between(script, 0, 1), 0.5f);
            break;
        case 6:
            engine.EnableReorderQueues(script.Flag());
            break;
        case 7:
            engine.SetShadowFactor(script.Choice(256));
            break;
        case 8:
            engine.SetAlphaToCoverage(script.Flag());
            break;
        case 9:
            engine.SetDebugFlatColor(script.Flag());
            break;
        case 10:
        {
            Camera camera;
            camera.SetPosition(VectorBetween(script, 50, 350));
            camera.SetOrientation(Matrix3(MRotationY, Between(script, -3, 3)));
            const float near = Between(script, 0.05f, 2);
            camera.SetPerspective(near, near + Between(script, 100, 2000), 1, Between(script, 0.4f, 1));
            camera.Adjust(&engine);
            GScene->SetCamera(camera);
            break;
        }
        case 11:
            engine.UpdateProjection();
            break;
        case 12:
        {
            auto& aspect = AspectRatio::Live();
            aspect.overrideEnabled = aspect.manualRect = true;
            aspect.rectL = script.Flag() ? 0 : Between(script, 0, 0.3f);
            aspect.rectT = script.Flag() ? 0 : Between(script, 0, 0.3f);
            aspect.rectR = 1 - aspect.rectL;
            aspect.rectB = 1 - aspect.rectT;
            Presentation::Apply(engine.Width(), engine.Height());
            break;
        }
        case 13:
            engine.SetMultitexturing(script.Flag());
            break;
    }
}

void BetweenFrames(Engine& engine, Script& script)
{
    switch (script.Choice(7))
    {
        case 0:
            engine.SetRenderScale(Between(script, 0.4f, 2.2f));
            break;
        case 1:
            engine.SetMsaaSamples(1 << script.Choice(5));
            break;
        case 2:
            engine.OnWindowResized(200 + script.Choice(256), 200 + script.Choice(256));
            break;
        case 3:
        {
            uint8_t color[3] = {};
            FakeGL::Get().Note("sampled", engine.SamplePixel(script.Choice(256), script.Choice(256), color));
            FakeGL::Get().Note("color", color[0] << 16 | color[1] << 8 | color[2]);
            break;
        }
        case 4:
            FakeGL::Get().Note("not black", engine.SampleBackBufferNonBlack());
            break;
        case 5:
            engine.SetSwapInterval(script.Choice(3) - 1);
            FakeGL::Get().Note("interval", engine.GetSwapInterval());
            break;
        case 6:
            if (script.Choice(4) == 0)
                engine.ResetForRemount();
            break;
    }
}
} // namespace

// A bit of everything, as one game would do it.
ORACLE_OP(gl33_frames)
{
    Script script(in.data);
    Stage stage(out);
    Engine& engine = stage.Start();
    for (int frame = 0; frame < 12 && script.More(); frame++)
    {
        if (script.Choice(3) == 0)
            BetweenFrames(engine, script);
        engine.InitDraw(script.Flag(), PackedColor(script.Bits()));
        for (int steps = script.Choice(20); steps > 0 && script.More(); steps--)
        {
            switch (script.Choice(5))
            {
                case 0:
                case 1:
                    DrawFlat(engine, script);
                    break;
                case 2:
                case 3:
                    DrawMesh(engine, script);
                    break;
                case 4:
                    ChangeSettings(engine, script);
                    break;
            }
        }
        out.Int("draws", static_cast<int64_t>(engine.GetDrawItemCount()));
        engine.FinishDraw();
        engine.NextFrame();
    }
    stage.Stop();
}
