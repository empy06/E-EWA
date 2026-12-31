#pragma once

#include "render.hpp"

#include <Poseidon/Core/Types.hpp>
#include <Poseidon/Graphics/Rendering/BuildRenderPassDescriptor.hpp>

namespace Oracle
{
static_assert(sizeof(Poseidon::render::RenderPassDescriptor) == 16);

inline uint8_t DescriptorValue(Script& script, int field)
{
    static const unsigned values[16] = {11, 4, 4, 3, 3, 2, 4, 4, 5, 2, 2, 2, 2, 6, 256, 2};
    return static_cast<uint8_t>(script.Choice(values[field]));
}

// Any combination of values.
inline Poseidon::render::RenderPassDescriptor Descriptor(Script& script)
{
    Poseidon::render::RenderPassDescriptor d;
    auto set = [&](int field)
    {
        const uint8_t value = DescriptorValue(script, field);
        memcpy(reinterpret_cast<char*>(&d) + field, &value, 1);
    };
    switch (script.Choice(3))
    {
        case 0:
            break;
        case 1:
            d = Poseidon::render::BuildRenderPassDescriptor(Poseidon::render::SplitLegacy(IsShadow));
            break;
        default:
            for (int field = 0; field < 16; field++)
            {
                set(field);
            }
            return d;
    }
    for (int i = script.Choice(4); i > 0; i--)
    {
        set(script.Choice(16));
    }
    return d;
}

} // namespace Oracle
