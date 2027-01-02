#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Foundation/Math/MathOpt.hpp>

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>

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

    bool ReadU32(uint32_t& out)
    {
        if (_pos + 4 > _size)
        {
            return false;
        }
        std::memcpy(&out, _data + _pos, 4);
        _pos += 4;
        return true;
    }

    bool ReadI32(int32_t& out)
    {
        if (_pos + 4 > _size)
        {
            return false;
        }
        std::memcpy(&out, _data + _pos, 4);
        _pos += 4;
        return true;
    }

    bool ReadF32(float& out)
    {
        if (_pos + 4 > _size)
        {
            return false;
        }
        uint32_t bits = 0;
        std::memcpy(&bits, _data + _pos, 4);
        _pos += 4;
        std::memcpy(&out, &bits, 4);
        return true;
    }

    bool ReadVec3(float out[3]) { return ReadF32(out[0]) && ReadF32(out[1]) && ReadF32(out[2]); }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

void PushF32Hex(Oracle::Dump& out, const char* key, float v)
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
    std::snprintf(buf, sizeof(buf), "0x%08x", bits);
    out.Text(key, buf);
}

void BuildRandomTable(uint32_t tableSeed, float table[1024])
{
    uint32_t state = tableSeed;
    for (int i = 0; i < 1024; ++i)
    {
        state = state * 1664525u + 1013904223u;
        uint32_t top16 = (state >> 16) & 0x7fffu;
        table[i] = static_cast<float>(top16) * (1.0f / 32768.0f);
    }
}

float RandTableValue(const float table[1024], int32_t seed)
{
    return table[static_cast<uint32_t>(seed) & 0x3ffu];
}
} // namespace

ORACLE_OP(world_r10)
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
            float pos[3] = {};
            float yOffset = 0.0f;
            int32_t seed = 0;
            float coef = 0.0f;
            uint32_t tableSeed = 0;
            if (!cur.ReadVec3(pos) || !cur.ReadF32(yOffset) || !cur.ReadI32(seed) || !cur.ReadF32(coef) ||
                !cur.ReadU32(tableSeed))
            {
                return;
            }
            float table[1024];
            BuildRandomTable(tableSeed, table);
            float yFactor = pos[1] + yOffset;
            saturateMax(yFactor, 0.1);
            int32_t iSeed =
                toIntFloor(pos[0] + pos[1] + pos[2]) & static_cast<int32_t>(0x3ffu + static_cast<uint32_t>(seed));
            pos[1] = static_cast<float>((1 - RandTableValue(table, iSeed) * 0.2 * coef) * yFactor +
                                        (RandTableValue(table, iSeed + 1) - 0.5) * 0.1 * coef - yOffset);
            pos[0] += (RandTableValue(table, iSeed + 2) - 0.5) * yFactor * 0.25 * coef;
            pos[2] += (RandTableValue(table, iSeed + 3) - 0.5) * yFactor * 0.55 * coef;
            PushF32Hex(out, "x", pos[0]);
            PushF32Hex(out, "y", pos[1]);
            PushF32Hex(out, "z", pos[2]);
            break;
        }
        case 1:
        {
            float pos[3] = {};
            float yOffset = 0.0f;
            int32_t seed = 0;
            float coef = 0.0f;
            uint32_t tableSeed = 0;
            if (!cur.ReadVec3(pos) || !cur.ReadF32(yOffset) || !cur.ReadI32(seed) || !cur.ReadF32(coef) ||
                !cur.ReadU32(tableSeed))
            {
                return;
            }
            float table[1024];
            BuildRandomTable(tableSeed, table);
            float yFactor = pos[1] + yOffset;
            saturateMax(yFactor, 0.1);
            int32_t iSeed =
                toIntFloor(pos[0] + pos[1] + pos[2]) & static_cast<int32_t>(0x3ffu + static_cast<uint32_t>(seed));
            pos[1] = static_cast<float>((RandTableValue(table, iSeed) * 0.1 + 0.05) * yFactor +
                                        (RandTableValue(table, iSeed + 1) - 0.5) * 0.05 * coef - yOffset);
            pos[0] += (RandTableValue(table, iSeed + 2) - 0.5) * yFactor * 0.25 * coef;
            pos[2] += (RandTableValue(table, iSeed + 3) - 0.5) * yFactor * 0.55 * coef;
            pos[0] += (1 - RandTableValue(table, iSeed + 4) * 0.2 * coef) * yFactor;
            PushF32Hex(out, "x", pos[0]);
            PushF32Hex(out, "y", pos[1]);
            PushF32Hex(out, "z", pos[2]);
            break;
        }
        case 2:
        {
            uint32_t clip = 0, landMask = 0, landKeep = 0;
            if (!cur.ReadU32(clip) || !cur.ReadU32(landMask) || !cur.ReadU32(landKeep))
            {
                return;
            }
            clip &= ~landMask;
            clip |= landKeep;
            out.Int("clip", static_cast<int64_t>(clip));
            break;
        }
        case 3:
        {
            float x = 0.0f, z = 0.0f, invLandGrid = 0.0f;
            int32_t landRangeMask = 0;
            if (!cur.ReadF32(x) || !cur.ReadF32(z) || !cur.ReadF32(invLandGrid) || !cur.ReadI32(landRangeMask))
            {
                return;
            }
            int xx = toIntFloor(x * invLandGrid);
            int zz = toIntFloor(z * invLandGrid);
            if (xx < 0)
            {
                xx = 0;
            }
            else if (xx > landRangeMask)
            {
                xx = landRangeMask;
            }
            if (zz < 0)
            {
                zz = 0;
            }
            else if (zz > landRangeMask)
            {
                zz = landRangeMask;
            }
            out.Int("x", xx);
            out.Int("z", zz);
            break;
        }
        case 4:
        {
            float pos[3] = {};
            float speed[3] = {};
            float timeFromSeen = 0.0f;
            if (!cur.ReadVec3(pos) || !cur.ReadVec3(speed) || !cur.ReadF32(timeFromSeen))
            {
                return;
            }
            saturateMin(timeFromSeen, 10);
            PushF32Hex(out, "x", pos[0] + speed[0] * timeFromSeen);
            PushF32Hex(out, "y", pos[1] + speed[1] * timeFromSeen);
            PushF32Hex(out, "z", pos[2] + speed[2] * timeFromSeen);
            break;
        }
    }
}
