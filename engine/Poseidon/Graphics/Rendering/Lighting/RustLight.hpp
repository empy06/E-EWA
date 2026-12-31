#pragma once

// Colours, materials and lamps as Rust sees them.

#include <Poseidon/Graphics/Rendering/Lighting/Lights.hpp>
#include <Poseidon/Graphics/Rendering/Primitives/RustMesh.hpp>

namespace Poseidon::Rust
{

static_assert(sizeof(Color) == sizeof(prs_color) && sizeof(PackedColor) == sizeof(uint32_t));
static_assert(sizeof(TLMaterial) == sizeof(prs_material));
static_assert(offsetof(TLMaterial, forcedDiffuse) == offsetof(prs_material, forced_diffuse));
static_assert(offsetof(TLMaterial, specFlags) == offsetof(prs_material, flags));

inline prs_color Same(ColorVal color)
{
    return {color.R(), color.G(), color.B(), color.A()};
}
inline Color Same(const prs_color& color)
{
    return Color(color.r, color.g, color.b, color.a);
}
inline const prs_material* Same(const TLMaterial* material)
{
    return reinterpret_cast<const prs_material*>(material);
}

inline prs_lamp Lamp(const Light& light)
{
    LightDescription description;
    light.GetDescription(description);
    return {Same(description.pos),     Same(description.dir),  Same(description.diffuse),
            Same(description.ambient), description.startAtten, description.type == LTSpotLight};
}

} // namespace Poseidon::Rust
