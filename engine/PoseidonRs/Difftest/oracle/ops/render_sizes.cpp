#include "render.hpp"

#include <Poseidon/Graphics/Core/MipmapLayout.hpp>
#include <Poseidon/Graphics/Rendering/Frame/Buffers.hpp>
#include <Poseidon/Graphics/Rendering/Frame/Coordinates.hpp>
#include <Poseidon/Graphics/Rendering/Frame/Frame.hpp>
#include <Poseidon/Graphics/Rendering/Frame/Geometry.hpp>
#include <Poseidon/Graphics/Rendering/Frame/TextureDesc.hpp>
#include <Poseidon/Graphics/Shared/WindowMetrics.hpp>
#include <Poseidon/Graphics/Shared/WindowPlacement.hpp>

using namespace Poseidon::render::frame;
using Oracle::Dump;
using Oracle::Script;

// Sizes in bytes that do not fit in an int are undefined, so textures stay below this.
static const int Limit = 0x4000;

// Usually a power of two, as textures have it.
static int Side(Script& script)
{
    if (script.Flag())
    {
        return 1 << script.Choice(13);
    }
    return script.Int();
}

static void Texture(Script& script, Dump& out)
{
    TextureDesc desc;
    desc.width = Side(script);
    desc.height = Side(script);
    desc.mipCount = script.Int();
    desc.format = static_cast<PixelFormat>(script.Choice(8));
    desc.sourceHasAlpha = script.Flag();
    out.Int("block", BlockWidth(desc.format));
    out.Int("bytes", BytesPerElement(desc.format));
    out.Int("alpha", HasAlpha(desc.format));
    out.Int("compressed", IsCompressed(desc.format));
    out.Int("stride", RowStride(desc.format, desc.width % Limit));
    out.Int("mips", MaxMipCount(desc.width, desc.height));
    out.Int("mip", MipDim(desc.width, script.Int()));
    const char* error = ValidateTextureDesc(desc);
    out.Text("error", error ? error : "");
}

static void MipLevel(Script& script, Dump& out)
{
    using namespace Poseidon;
    // Rust does not have PacRGB565.
    static const PacFormat formats[] = {PacP8,   PacAI88, PacARGB1555, PacARGB4444, PacARGB8888,
                                        PacDXT1, PacDXT2, PacDXT3,     PacDXT4,     PacDXT5};
    const PacFormat format = formats[script.Choice(10)];
    const int width = Side(script) % Limit;
    const auto layout = render::mipmap::ComputeLayout(format, width, Side(script) % Limit);
    out.Int("layout", layout.tightPitch);
    out.Int("layout", layout.rowCount);
    out.Int("layout", layout.dataSize);
}

static void Window(Script& script, Dump& out)
{
    static const std::string modes[] = {"windowed", "exclusive", "borderless",     "",
                                        "Windowed", "windowed ", {"exclusive", 10}};
    Poseidon::DisplayPlacementInput wanted;
    wanted.displayMode = modes[script.Choice(7)];
    wanted.width = script.Int();
    wanted.height = script.Int();
    wanted.refresh = script.Int();
    const int width = script.Int();
    const int height = script.Int();
    const auto placement = Poseidon::ResolveWindowPlacement(wanted, width, height, script.Int());
    out.Int("mode", static_cast<int>(placement.mode));
    out.Int("display", placement.width);
    out.Int("display", placement.height);
    out.Int("display", placement.refreshHz);
    out.Int("position", placement.posX);
    out.Int("position", placement.posY);

    Poseidon::WindowMetrics metrics;
    metrics.logicalWidth = script.Int();
    metrics.logicalHeight = script.Int();
    metrics.drawableWidth = script.Int();
    metrics.drawableHeight = script.Int();
    const auto size = Poseidon::GetWindowedModeSize(metrics);
    out.Int("size", size.first);
    out.Int("size", size.second);
    const int requested = script.Int();
    out.Int("applied", Poseidon::WindowedResolutionAlreadyApplied(metrics, requested, script.Int()));
}

static void Conventions(Script& script, Dump& out)
{
    const auto p = script.Floats<6>();
    out.Int("winding", static_cast<int>(ComputeWinding2D(p[0], p[1], p[2], p[3], p[4], p[5])));
    out.Int("front", static_cast<int>(kFrontFaceWinding));
    out.Float("forward", ViewForwardZSign(static_cast<Handedness>(script.Choice(2))));
    out.Float("forward", ViewForwardZSign());
    out.Float("centre", PixelCentreOffset(static_cast<PixelCentre>(script.Choice(2))));
    out.Float("centre", PixelCentreOffset());

    const MapFlag flags = static_cast<MapFlag>(script.Bits());
    out.Int("flags", MapFlagsValid<BufferUsage::Static>(flags));
    out.Int("flags", MapFlagsValid<BufferUsage::Dynamic>(flags));
    const int index = script.Int();
    out.Int("offset", ComputeIndexByteOffset(index, script.Choice(2) ? 4 : 2));
}

static void Fan(Script& script, Dump& out)
{
    const int vertices = script.Choice(40) - 2;
    std::vector<uint16_t> indices(script.Choice(3), 7);
    out.Int("count", AppendFanIndices(indices, vertices, static_cast<uint16_t>(script.Bits())));
    for (const uint16_t index : indices)
    {
        out.Int("index", index);
    }
    // A quarter, for the same reason.
    const int n = script.Int() / 4;
    out.Int("fan", FanTriangleCount(n));
    out.Int("fan", FanIndexCount(n));
}

ORACLE_OP(render_sizes)
{
    Oracle::Play(in,
                 [&](Script& script)
                 {
                     switch (script.Choice(5))
                     {
                         case 0:
                             return Texture(script, out);
                         case 1:
                             return MipLevel(script, out);
                         case 2:
                             return Window(script, out);
                         case 3:
                             return Conventions(script, out);
                         default:
                             return Fan(script, out);
                     }
                 });
}
