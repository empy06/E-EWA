#include "render.hpp"

#include <Poseidon/Graphics/Core/MatrixConversion.hpp>
#include <Poseidon/Graphics/Dummy/EngineDummy.hpp>
#include <Poseidon/Graphics/Rendering/Primitives/Clip2D.hpp>

#include <utility>

using namespace Poseidon;
using Oracle::Dump;
using Oracle::Script;

template <class Vertex, class Rect, class Inside>
static void Polygon(Script& script, Dump& out, const Inside (&edges)[4])
{
    const auto r = script.Floats<4>();
    const Rect rect(r[0], r[1], r[2], r[3]);
    // Every edge can add a vertex or, with numbers that are not finite, more of them.
    std::vector<Vertex> used(256);
    std::vector<Vertex> free(256);
    int n = 1 + script.Choice(8);
    for (int i = 0; i < n; i++)
    {
        const auto position = script.Floats<2>();
        const auto rest = script.Floats<4>();
        Vertex& v = used[i];
        v.x = position[0];
        v.y = position[1];
        v.z = rest[0];
        v.w = rest[1];
        v.u = rest[2];
        v.v = rest[3];
        v.color = PackedColor(static_cast<DWORD>(script.Bits()));
    }
    for (const Inside& edge : edges)
    {
        n = Clip2D(rect, free.data(), used.data(), n, edge);
        std::swap(free, used);
        out.Int("vertices", n);
        for (int i = 0; i < n; i++)
        {
            const Vertex& v = used[i];
            const float numbers[] = {v.x, v.y, v.z, v.w, v.u, v.v};
            Oracle::Computed(out, "vertex", numbers, 6);
            out.Int("color", static_cast<uint32_t>(static_cast<DWORD>(v.color)));
        }
        if (n == 0)
        {
            break;
        }
    }
}

namespace
{
// A graphics card that ConvertProjectionMatrix asks about itself.
class Card : public EngineDummy
{
  public:
    bool tl, hasWBuffer, isWBuffer;

    bool GetTL() const override { return tl; }
    bool HasWBuffer() const override { return hasWBuffer; }
    bool IsWBuffer() const override { return isWBuffer; }
};
} // namespace

static void Matrices(Script& script, Dump& out)
{
    Vector3 axes[4];
    for (Vector3& axis : axes)
    {
        const auto numbers = script.Floats<3>();
        axis = Vector3(numbers[0], numbers[1], numbers[2]);
    }
    Matrix4 matrix;
    matrix.SetDirectionAside(axes[0]);
    matrix.SetDirectionUp(axes[1]);
    matrix.SetDirection(axes[2]);
    matrix.SetPosition(axes[3]);
    GfxMatrix result;
    ConvertMatrix(result, matrix);
    out.Floats("matrix", result.m[0], 16);
    ConvertMatrixTransposed(result, matrix);
    out.Floats("transposed", result.m[0], 16);

    const float zBias = script.Float();
    static Card* card = new Card;
    card->tl = script.Choice(5) != 0;
    card->hasWBuffer = script.Choice(5) != 0;
    card->isWBuffer = script.Choice(5) != 0;
    Engine* before = GEngine;
    GEngine = card;
    ConvertProjectionMatrix(result, matrix, zBias);
    GEngine = before;
    Oracle::Computed(out, "projection", result.m[0], 16);
}

ORACLE_OP(render_clip)
{
    // Pixels and absolute coordinates have their own types with the same content.
    using Pixel = float (*)(const Vertex2DPixel&, const Rect2DPixel&);
    using Abs = float (*)(const Vertex2DAbs&, const Rect2DAbs&);
    static const Pixel pixel[] = {InsideTopPixel, InsideBottomPixel, InsideLeftPixel, InsideRightPixel};
    static const Abs abs[] = {InsideTopAbs, InsideBottomAbs, InsideLeftAbs, InsideRightAbs};
    Oracle::Play(in,
                 [&](Script& script)
                 {
                     switch (script.Choice(3))
                     {
                         case 0:
                             return Matrices(script, out);
                         case 1:
                             return Polygon<Vertex2DPixel, Rect2DPixel>(script, out, pixel);
                         default:
                             return Polygon<Vertex2DAbs, Rect2DAbs>(script, out, abs);
                     }
                 });
}
