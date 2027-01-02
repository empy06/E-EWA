#include "Oracle.hpp"

#include <Poseidon/AI/AICore.hpp>
#include <Poseidon/Audio/Voice/VonNet.hpp>
#include <Poseidon/Foundation/Math/MathDefs.hpp>
#include <Poseidon/Game/Chat.hpp>

#include <cfloat>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

using namespace Poseidon;

namespace
{
class Cursor
{
  public:
    Cursor(const char* data, size_t size) : _data(data), _size(size) {}

    bool ReadU8(uint8_t& out)
    {
        if (_pos + 1 > _size)
        {
            return false;
        }
        out = static_cast<uint8_t>(_data[_pos++]);
        return true;
    }

    bool ReadU16(uint16_t& out)
    {
        if (_pos + 2 > _size)
        {
            return false;
        }
        std::memcpy(&out, _data + _pos, 2);
        _pos += 2;
        return true;
    }

    bool ReadI32(int32_t& out)
    {
        if (_pos + 4 > _size)
        {
            return false;
        }
        uint32_t v = 0;
        std::memcpy(&v, _data + _pos, 4);
        _pos += 4;
        out = static_cast<int32_t>(v);
        return true;
    }

    bool ReadF32(float& out)
    {
        if (_pos + 4 > _size)
        {
            return false;
        }
        std::memcpy(&out, _data + _pos, 4);
        _pos += 4;
        return true;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

std::string HexF32(float v)
{
    uint32_t bits = 0;
    if (std::isnan(v))
    {
        bits = 0x7fc00000u;
    }
    else
    {
        std::memcpy(&bits, &v, 4);
    }
    char buf[16];
    std::snprintf(buf, sizeof(buf), "%08x", bits);
    return std::string(buf);
}

// Reference copy of AITimeRelative from engine/Poseidon/AI/AICenter.cpp (#else).
union RefAITimeRelative
{
    uint16_t _packed;
    struct
    {
        signed _mantisa : 7;
        unsigned _exponent : 3;
        unsigned _owner : 6;
    };

    RefAITimeRelative() : _packed(0) {}
    RefAITimeRelative(int32_t delta, int32_t owner)
    {
        _owner = owner;
        bool negative = delta < 0;
        if (negative)
        {
            delta = -delta;
        }
        int exponent = 0;
        while (delta >= 0x40)
        {
            delta >>= 4;
            exponent++;
        }
        if (negative)
        {
            delta = -delta;
        }
        _exponent = exponent;
        _mantisa = delta;
    }
    int32_t Decode() const { return _mantisa << (_exponent * 4); }
};

float RefExpForRank(int32_t rank, bool ingame, const std::vector<float>& table)
{
    if (rank < RankPrivate)
    {
        return 0;
    }
    if (rank > RankColonel)
    {
        return FLT_MAX;
    }
    if (static_cast<size_t>(rank) >= table.size())
    {
        return 0;
    }
    if (ingame)
    {
        return 0.8 * table[static_cast<size_t>(rank)];
    }
    return table[static_cast<size_t>(rank)];
}

int32_t RefRankFromExp(float exp, bool ingame, const std::vector<float>& table)
{
    for (int32_t i = RankPrivate + 1; i <= RankColonel; i++)
    {
        if (exp < RefExpForRank(i, ingame, table))
        {
            return i - 1;
        }
    }
    return RankColonel;
}

float RefExperienceForDestroyedCost(float cost, const std::vector<ExperienceDestroyInfo>& table)
{
    int n = static_cast<int>(table.size());
    if (n <= 0)
    {
        return 0;
    }
    if (n < 2 || cost > table[static_cast<size_t>(n - 2)].maxCost)
    {
        return table[static_cast<size_t>(n - 1)].exp;
    }
    for (int i = 0; i < n - 1; i++)
    {
        if (cost <= table[static_cast<size_t>(i)].maxCost)
        {
            return table[static_cast<size_t>(i)].exp;
        }
    }
    return table[static_cast<size_t>(n - 1)].exp;
}

float RefAssStepCost(int32_t dx, int32_t dz, float cFrom, float cTo, float cMid1, float cMid2)
{
    const float H_SQRT5 = 2.2360679775;
    const float H_SQRT5_4 = 0.25 * H_SQRT5;
    const float H_SQRT2_2 = 0.5 * H_SQRT2;

    float result = cFrom + cTo;
    switch (dx)
    {
        case -2:
            switch (dz)
            {
                case -1:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
                case 0:
                    result *= 0.5;
                    result += cMid1;
                    break;
                case 1:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
            }
            break;
        case -1:
            switch (dz)
            {
                case -2:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
                case -1:
                    result *= H_SQRT2_2;
                    break;
                case 0:
                    result *= 0.5;
                    break;
                case 1:
                    result *= H_SQRT2_2;
                    break;
                case 2:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
            }
            break;
        case 0:
            switch (dz)
            {
                case -2:
                    result *= 0.5;
                    result += cMid1;
                    break;
                case -1:
                    result *= 0.5;
                    break;
                case 1:
                    result *= 0.5;
                    break;
                case 2:
                    result *= 0.5;
                    result += cMid1;
                    break;
            }
            break;
        case 1:
            switch (dz)
            {
                case -2:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
                case -1:
                    result *= H_SQRT2_2;
                    break;
                case 0:
                    result *= 0.5;
                    break;
                case 1:
                    result *= H_SQRT2_2;
                    break;
                case 2:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
            }
            break;
        case 2:
            switch (dz)
            {
                case -1:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
                case 0:
                    result *= 0.5;
                    result += cMid1;
                    break;
                case 1:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
            }
            break;
    }
    return result;
}

ChatChannel RefVoNChatChannelToChatChannel(int32_t channel)
{
    switch (static_cast<VoNChatChannel>(channel))
    {
        case VoNChatChannel::Direct:
            return CCDirect;
        case VoNChatChannel::Vehicle:
            return CCVehicle;
        case VoNChatChannel::Group:
            return CCGroup;
        case VoNChatChannel::Side:
            return CCSide;
        case VoNChatChannel::Global:
        default:
            return CCGlobal;
    }
}

int32_t RefBrowseUp(int32_t offset, int32_t size)
{
    if (offset < size - 1)
    {
        offset++;
    }
    return offset;
}

int32_t RefBrowseDown(int32_t offset)
{
    if (offset > 0)
    {
        offset--;
    }
    return offset;
}
} // namespace

ORACLE_OP(ai_game_r7)
{
    Cursor cur(in.data.data(), in.data.size());
    uint8_t tag = 0;
    if (!cur.ReadU8(tag))
    {
        return;
    }
    switch (tag)
    {
        case 0:
        {
            int32_t nEnc = 0;
            if (!cur.ReadI32(nEnc) || nEnc < 0 || nEnc > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nEnc; i++)
            {
                int32_t delta = 0;
                int32_t owner = 0;
                if (!cur.ReadI32(delta) || !cur.ReadI32(owner))
                {
                    return;
                }
                RefAITimeRelative tr(delta, owner);
                out.Int("e" + std::to_string(i) + ".p", tr._packed);
                out.Int("e" + std::to_string(i) + ".d", tr.Decode());
            }
            int32_t nDec = 0;
            if (!cur.ReadI32(nDec) || nDec < 0 || nDec > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nDec; i++)
            {
                uint16_t packed = 0;
                if (!cur.ReadU16(packed))
                {
                    return;
                }
                RefAITimeRelative tr;
                tr._packed = packed;
                out.Int("d" + std::to_string(i), tr.Decode());
            }
            break;
        }
        case 1:
        {
            int32_t tlen = 0;
            if (!cur.ReadI32(tlen) || tlen < 0 || tlen > 32)
            {
                return;
            }
            std::vector<float> table(static_cast<size_t>(tlen));
            for (int32_t i = 0; i < tlen; i++)
            {
                if (!cur.ReadF32(table[static_cast<size_t>(i)]))
                {
                    return;
                }
            }
            int32_t nr = 0;
            if (!cur.ReadI32(nr) || nr < 0 || nr > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nr; i++)
            {
                int32_t rank = 0;
                uint8_t ingame = 0;
                if (!cur.ReadI32(rank) || !cur.ReadU8(ingame))
                {
                    return;
                }
                out.Text("er" + std::to_string(i), HexF32(RefExpForRank(rank, ingame != 0, table)));
            }
            int32_t ne = 0;
            if (!cur.ReadI32(ne) || ne < 0 || ne > 64)
            {
                return;
            }
            for (int32_t i = 0; i < ne; i++)
            {
                float exp = 0;
                uint8_t ingame = 0;
                if (!cur.ReadF32(exp) || !cur.ReadU8(ingame))
                {
                    return;
                }
                out.Int("re" + std::to_string(i), RefRankFromExp(exp, ingame != 0, table));
            }
            break;
        }
        case 2:
        {
            int32_t nt = 0;
            if (!cur.ReadI32(nt) || nt < 0 || nt > 16)
            {
                return;
            }
            for (int32_t t = 0; t < nt; t++)
            {
                int32_t tlen = 0;
                if (!cur.ReadI32(tlen) || tlen < 0 || tlen > 32)
                {
                    return;
                }
                std::vector<ExperienceDestroyInfo> table(static_cast<size_t>(tlen));
                for (int32_t i = 0; i < tlen; i++)
                {
                    if (!cur.ReadF32(table[static_cast<size_t>(i)].maxCost) ||
                        !cur.ReadF32(table[static_cast<size_t>(i)].exp))
                    {
                        return;
                    }
                }
                int32_t nc = 0;
                if (!cur.ReadI32(nc) || nc < 0 || nc > 64)
                {
                    return;
                }
                for (int32_t c = 0; c < nc; c++)
                {
                    float cost = 0;
                    if (!cur.ReadF32(cost))
                    {
                        return;
                    }
                    out.Text("t" + std::to_string(t) + ".c" + std::to_string(c),
                             HexF32(RefExperienceForDestroyedCost(cost, table)));
                }
            }
            break;
        }
        case 3:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 64)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                int32_t dx = 0;
                int32_t dz = 0;
                float cf = 0;
                float ct = 0;
                float m1 = 0;
                float m2 = 0;
                if (!cur.ReadI32(dx) || !cur.ReadI32(dz) || !cur.ReadF32(cf) || !cur.ReadF32(ct) || !cur.ReadF32(m1) ||
                    !cur.ReadF32(m2))
                {
                    return;
                }
                out.Text("s" + std::to_string(i), HexF32(RefAssStepCost(dx, dz, cf, ct, m1, m2)));
            }
            break;
        }
        case 4:
        {
            int32_t nc = 0;
            if (!cur.ReadI32(nc) || nc < 0 || nc > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nc; i++)
            {
                int32_t ch = 0;
                if (!cur.ReadI32(ch))
                {
                    return;
                }
                out.Int("c" + std::to_string(i), static_cast<int32_t>(RefVoNChatChannelToChatChannel(ch)));
            }
            int32_t nb = 0;
            if (!cur.ReadI32(nb) || nb < 0 || nb > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nb; i++)
            {
                int32_t offset = 0;
                int32_t size = 0;
                if (!cur.ReadI32(offset) || !cur.ReadI32(size))
                {
                    return;
                }
                out.Int("u" + std::to_string(i), RefBrowseUp(offset, size));
                out.Int("d" + std::to_string(i), RefBrowseDown(offset));
            }
            break;
        }
    }
}
