#pragma once

// A table of vertices from a script. The counterpart of Table in src/ops/render/mesh.rs.

#include "render_math.hpp"

#include <Poseidon/Graphics/Rendering/Primitives/Vertex.hpp>

namespace Oracle
{
inline void Fill(Poseidon::VertexTable& table, Script& script, int count)
{
    table.ReallocTable(count);
    for (int i = 0; i < count; i++)
    {
        const int like = script.Choice(4) == 0 && i > 0 ? script.Choice(i) : -1;
        const Vector3 position = Vector(script), normal = Vector(script);
        const auto uv = script.Floats<2>();
        const ClipFlags flags = script.Bits();
        table.SetPos(i) = like >= 0 ? table.Pos(like) + position * 1e-4f : position;
        table.SetNorm(i) = like >= 0 ? table.Norm(like) + normal * 1e-2f : normal;
        table.SetUV(i, like >= 0 ? table.U(like) + uv[0] * 1e-3f : uv[0], like >= 0 ? table.V(like) : uv[1]);
        table.SetClip(i, like >= 0 && script.Flag() ? table.Clip(like) : flags);
    }
}
} // namespace Oracle
