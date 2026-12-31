#pragma once

#if POSEIDON_USE_RUST

// How the textures in C++ lend their levels to PoseidonRs/GL33.h.

#include <PoseidonGL33/RustGL33.hpp>

#include <Poseidon/Graphics/Rendering/Font/Pactext.hpp>

#include <cstddef>
#include <type_traits>

namespace Poseidon
{

// The same values under another name.
inline prs_gl33_level* RustLevels(PacLevelMem* levels)
{
    static_assert(std::is_standard_layout_v<PacLevelMem> && sizeof(PacLevelMem) == sizeof(prs_gl33_level));
    static_assert(alignof(PacLevelMem) == alignof(prs_gl33_level));
    static_assert(offsetof(PacLevelMem, _w) == offsetof(prs_gl33_level, width));
    static_assert(offsetof(PacLevelMem, _h) == offsetof(prs_gl33_level, height));
    static_assert(offsetof(PacLevelMem, _pitch) == offsetof(prs_gl33_level, pitch));
    static_assert(offsetof(PacLevelMem, _sFormat) == offsetof(prs_gl33_level, source));
    static_assert(offsetof(PacLevelMem, _dFormat) == offsetof(prs_gl33_level, format));
    static_assert(offsetof(PacLevelMem, _start) == offsetof(prs_gl33_level, start));
    return reinterpret_cast<prs_gl33_level*>(levels);
}

} // namespace Poseidon

#endif
