#pragma once

#include <cstddef>
#include <cstdio>
#if POSEIDON_USE_RUST
#include <PoseidonRs/UiLeaf.h>
#endif

namespace Poseidon
{

inline bool ShouldShowGroupUnitLeaderDebugSuffix()
{
#ifdef NDEBUG
    return false;
#else
    return true;
#endif
}

inline void FormatGroupUnitLabel(char* output, size_t outputSize, int id, int leader, bool showDebugLeaderSuffix)
{
#if POSEIDON_USE_RUST
    prs_format_group_unit_label(output, outputSize, id, leader, showDebugLeaderSuffix);
#else
    if (showDebugLeaderSuffix && leader >= 0)
    {
        std::snprintf(output, outputSize, "%d(%d)", id, leader);
    }
    else
    {
        std::snprintf(output, outputSize, "%d", id);
    }
#endif
}

} // namespace Poseidon
