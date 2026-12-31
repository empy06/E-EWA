#include "render_pass.hpp"

#include <Poseidon/Graphics/Rendering/Frame/BuildFrame.hpp>
#include <Poseidon/Graphics/Rendering/Frame/FrameStats.hpp>
#include <Poseidon/Graphics/Rendering/Frame/RuntimeChecks.hpp>
#include <Poseidon/Graphics/Rendering/Frame/ValidateFrame.hpp>

using namespace Poseidon;
using namespace Poseidon::render::frame;
// Poseidon has a class of this name as well.
using FrameValue = Poseidon::render::frame::Frame;
using Oracle::Dump;
using Oracle::Script;

// Numbers that are only copied, in places that show if they end up in another one.
static GfxMatrix Matrix(float first)
{
    GfxMatrix matrix;
    for (int i = 0; i < 16; i++)
    {
        matrix.m[i / 4][i % 4] = static_cast<float>(i);
    }
    matrix._11 = first;
    return matrix;
}

static CameraView MakeCamera(Script& script)
{
    CameraView camera;
    camera.view = Matrix(script.Float());
    Viewport& viewport = camera.viewport;
    viewport.x = script.Int();
    viewport.y = script.Int();
    viewport.width = script.Int();
    viewport.height = script.Int();
    camera.nearPlane = script.Float();
    camera.farPlane = script.Float();
    if (script.Flag())
    {
        camera.worldLeft = script.Float();
        camera.worldTop = script.Float();
        camera.worldRight = script.Float();
        camera.worldBottom = script.Float();
    }
    camera.projection = Matrix(script.Float());
    if (script.Flag())
    {
        camera.projection._22 = script.Float();
    }
    else
    {
        const float width = (camera.worldRight - camera.worldLeft) * static_cast<float>(viewport.width);
        const float height = (camera.worldBottom - camera.worldTop) * static_cast<float>(viewport.height);
        camera.projection._22 = width / height * camera.projection._11 * script.Float();
    }
    return camera;
}

static BufferHandle Buffer(Script& script)
{
    BufferHandle buffer;
    buffer.id = script.Bits();
    buffer.usage = static_cast<BufferUsage>(script.Choice(2));
    return buffer;
}

template <class Draw>
static std::vector<Draw> Draws(Script& script)
{
    static const int counts[] = {0, 0, 1, 2, 3};
    std::vector<Draw> draws(counts[script.Choice(5)]);
    for (Draw& draw : draws)
    {
        draw.descriptor = Oracle::Descriptor(script);
        draw.world = Matrix(script.Float());
        draw.mesh.vao = script.Bits();
        draw.mesh.vbo = Buffer(script);
        draw.mesh.ibo = Buffer(script);
        draw.indexBegin = script.Int();
        draw.indexCount = script.Int();
        draw.textures[0].id = script.Bits();
        draw.textures[1].id = 1;
        draw.textures[2].id = 2;
        draw.textures[3].id = script.Bits();
    }
    return draws;
}

static std::string Message(Script& script)
{
    static const std::string messages[] = {"", "bad", std::string("with\0null and \xff", 15)};
    return messages[script.Choice(3)];
}

template <class Violation>
static void DumpViolation(Dump& out, const Violation& violation)
{
    out.Text("rule", violation.ruleId);
    out.Text("detail", violation.detail);
}

static void DumpFrame(Dump& out, const FrameValue& frame)
{
    for (const Pass& pass : frame.passes)
    {
        out.Text("pass", FramePassKindName(pass.kind));
        out.Int("clear", pass.clearColor);
        out.Int("clear", pass.clearDepth);
        out.Int("clear", pass.clearStencil);
        for (const Draw& draw : pass.draws)
        {
            out.Text("descriptor",
                     std::string_view(reinterpret_cast<const char*>(&draw.descriptor), sizeof(draw.descriptor)));
            out.Floats("world", draw.world.m[0], 16);
            out.Int("mesh", draw.mesh.vao);
            out.Int("mesh", draw.mesh.vbo.id);
            out.Int("mesh", static_cast<int>(draw.mesh.vbo.usage));
            out.Int("mesh", draw.mesh.ibo.id);
            out.Int("mesh", static_cast<int>(draw.mesh.ibo.usage));
            out.Int("index", draw.indexBegin);
            out.Int("index", draw.indexCount);
            for (const TextureHandle& texture : draw.textures)
            {
                out.Int("texture", texture.id);
            }
        }
    }
    const FrameStats stats = CountFrameStats(frame);
    out.Int("stats", stats.passCount);
    out.Int("stats", stats.drawCount);
    out.Int("stats", stats.maxDrawsInPass);
    for (const Violation& violation : ValidateFrame(frame).violations)
    {
        DumpViolation(out, violation);
    }
}

static void BuiltFrame(Script& script, Dump& out)
{
    SceneInputs scene;
    scene.camera = MakeCamera(script);
    scene.sunMatrix = Matrix(script.Float());
    scene.sunEnabled = script.Flag();
    scene.fogStart = script.Float();
    scene.fogEnd = script.Float();
    scene.fogColorRGBA = script.Bits();
    scene.flags.shadowsEnabled = script.Flag();
    scene.flags.inFirstPersonView = script.Flag();
    scene.flags.hudEnabled = script.Flag();
    scene.currentDebugErrorCount = script.Bits();
    scene.lastObservedDebugErrorCount = script.Bits();
    scene.lastDebugMessage = Message(script);
    if (script.Choice(6) != 0)
    {
        for (auto* draws : {&scene.shadowDraws, &scene.skyDraws, &scene.worldOpaqueDraws, &scene.worldCutoutDraws,
                            &scene.surfaceOverlayDraws, &scene.waterDraws, &scene.worldTransparentDraws,
                            &scene.cockpitDraws, &scene.hudDraws})
        {
            *draws = Draws<SceneDraw>(script);
        }
    }
    const FrameValue frame = BuildFrame(scene);
    const CameraView& camera = frame.camera;
    out.Floats("view", camera.view.m[0], 16);
    Oracle::Computed(out, "projection", camera.projection.m[0], 16);
    out.Int("viewport", camera.viewport.x);
    out.Int("viewport", camera.viewport.y);
    out.Int("viewport", camera.viewport.width);
    out.Int("viewport", camera.viewport.height);
    const float rect[] = {camera.worldLeft, camera.worldTop, camera.worldRight, camera.worldBottom};
    out.Floats("world", rect, 4);
    const float planes[] = {camera.nearPlane, camera.farPlane};
    out.Floats("near and far", planes, 2);
    out.Floats("sun", frame.sunMatrix.m[0], 16);
    out.Int("sun", frame.sunEnabled);
    const float fog[] = {frame.fogStart, frame.fogEnd};
    out.Floats("fog", fog, 2);
    out.Int("fog", frame.fogColorRGBA);
    out.Int("errors", frame.newDebugErrors);
    out.Text("message", frame.lastDebugMessage);
    DumpFrame(out, frame);
}

// A frame that BuildFrame would not make.
static void AnyFrame(Script& script, Dump& out)
{
    FrameValue frame;
    frame.camera = MakeCamera(script);
    frame.newDebugErrors = script.Bits();
    frame.lastDebugMessage = Message(script);
    frame.passes.resize(script.Choice(5));
    for (Pass& pass : frame.passes)
    {
        pass.kind = static_cast<FramePassKind>(script.Choice(10));
        pass.draws = Draws<Draw>(script);
    }
    DumpFrame(out, frame);
}

static void Checks(Script& script, Dump& out)
{
    const bool had3DContent = script.Flag();
    uint8_t pixel[3];
    for (uint8_t& channel : pixel)
    {
        channel = static_cast<uint8_t>(script.Choice(12));
    }
    const auto black = DetectBlackFrame(had3DContent, pixel, script.Int());

    const unsigned draws = script.Bits();
    const auto missing = DetectMissingMeshHandles(draws, script.Bits());

    int numbers[8];
    for (int i = 0; i < 8; i++)
    {
        const bool same = i >= 4 && script.Flag();
        // Halved, because a difference that does not fit in an int is undefined.
        numbers[i] = same ? numbers[i % 4] : script.Int() / 2;
    }
    const auto viewport =
        DetectViewportMismatch(numbers[0], numbers[1], numbers[2], numbers[3], numbers + 4, script.Int());

    const int unit = script.Int();
    const unsigned cached = script.Bits();
    const auto bound = DetectBindCacheDivergence(unit, cached, script.Bits());
    for (const auto* violation : {&black, &missing, &viewport, &bound})
    {
        if (*violation)
        {
            DumpViolation(out, **violation);
        }
    }
}

ORACLE_OP(render_frame)
{
    Oracle::Play(in,
                 [&](Script& script)
                 {
                     switch (script.Choice(5))
                     {
                         case 0:
                         case 1:
                             return BuiltFrame(script, out);
                         case 2:
                         case 3:
                             return AnyFrame(script, out);
                         default:
                             return Checks(script, out);
                     }
                 });
}
