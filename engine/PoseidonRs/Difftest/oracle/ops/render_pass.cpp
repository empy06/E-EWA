#include "render_pass.hpp"

#include <Poseidon/Graphics/Core/RenderState.hpp>
#include <Poseidon/Graphics/Rendering/ValidateRenderPassDescriptor.hpp>

using namespace Poseidon;
using Oracle::Dump;
using Oracle::Script;

static void DumpDescriptor(Dump& out, const render::RenderPassDescriptor& d)
{
    out.Text("descriptor", std::string_view(reinterpret_cast<const char*>(&d), sizeof(d)));
    const char* error = render::ValidateRenderPassDescriptor(d);
    out.Text("error", error ? error : "");
}

ORACLE_OP(render_pass)
{
    Oracle::Play(in,
                 [&](Script& script)
                 {
                     if (script.Flag())
                     {
                         DumpDescriptor(out, Oracle::Descriptor(script));
                         return;
                     }
                     const uint32_t bits = script.Bits();
                     const render::LegacySpec spec = render::SplitLegacy(bits);
                     out.Int("bits", static_cast<uint32_t>(spec.routing));
                     out.Int("bits", static_cast<uint32_t>(spec.material));
                     out.Int("bits", static_cast<uint32_t>(spec.backend));
                     out.Int("bits", render::MergeLegacy(spec));
                     out.Int("on surface", render::IsOnSurfaceSpec(bits));
                     out.Text("pass id", PassIdName(SpecToPassId(static_cast<int>(bits))));
                     render::BuildContext ctx;
                     ctx.isIn3DPass = script.Flag();
                     ctx.isMultitexturing = script.Flag();
                     ctx.shadowAlphaRef = static_cast<uint8_t>(script.Choice(256));
                     ctx.passKindHint = static_cast<render::PassKindHint>(script.Choice(3));
                     DumpDescriptor(out, render::BuildRenderPassDescriptor(spec, ctx));
                     DumpDescriptor(out, render::BuildRenderPassDescriptor(spec));
                     out.Text("name", PassIdName(static_cast<PassId>(script.Choice(10))));
                 });
}
