#pragma once

#include <cstdio>

#include <Poseidon/Foundation/Containers/BoolArray.hpp>
#include <Poseidon/Foundation/Strings/RString.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/GameAi.h>
#include <cstdint>
#include <string>
#endif

// Join the 1-based positions of the set bits in `units` (scanning indices
// 0..count-1) into a comma-separated list: units {2,3,6,7,8} render as
// "2, 3, 6, 7, 8". Returns an empty string when no bit is set. Building the
// list as an RString keeps every id separated regardless of the running
// length, so adjacent ids never run together.

namespace Poseidon
{

inline RString JoinUnitNumbers(const PackedBoolArray& units, int count)
{
#if POSEIDON_USE_RUST
    if (count <= 0)
    {
        return RString();
    }
    uint8_t bits[PackedBoolArray::NBools];
    const int safeCount = count < PackedBoolArray::NBools ? count : PackedBoolArray::NBools;
    for (int i = 0; i < safeCount; i++)
    {
        bits[i] = units.Get(i) ? 1 : 0;
    }
    char stackBuf[256];
    const size_t needed = prs_join_unit_numbers(bits, static_cast<size_t>(safeCount),
                                                reinterpret_cast<uint8_t*>(stackBuf), sizeof(stackBuf) - 1);
    if (needed == 0)
    {
        return RString();
    }
    if (needed < sizeof(stackBuf))
    {
        stackBuf[needed] = '\0';
        return RString(stackBuf);
    }
    std::string heapBuf(needed, '\0');
    prs_join_unit_numbers(bits, static_cast<size_t>(safeCount), reinterpret_cast<uint8_t*>(heapBuf.data()), needed);
    return RString(heapBuf.c_str());
#else
    RString result;
    for (int i = 0; i < count; i++)
    {
        if (!units.Get(i))
        {
            continue;
        }
        char number[16];
        snprintf(number, sizeof(number), "%d", i + 1);
        result = result.GetLength() > 0 ? result + ", " + number : RString(number);
    }
    return result;
#endif
}

} // namespace Poseidon
