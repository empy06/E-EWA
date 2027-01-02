#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/MathOpt.hpp>

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>

using namespace Poseidon;
using namespace Poseidon::Foundation;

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

std::string CanonF32Hex(float v)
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

// Mirrors the NDEBUG inline Time operators in Poseidon/Foundation/Time/Time.hpp.
float FadingPositionAccuracyRef(int32_t globTimeMs, int32_t timeMs)
{
    const float AccuracyLast = 7200;
    int32_t cutoffMs = static_cast<int32_t>(static_cast<uint32_t>(globTimeMs) -
                                            static_cast<uint32_t>(toLargeInt(1e3f * AccuracyLast)) -
                                            static_cast<uint32_t>(toLargeInt(1e3f * 2.0f)));
    if (timeMs < cutoffMs)
    {
        return 0;
    }
    const float invT = 1.0 / AccuracyLast;
    float dt = 1e-3f * static_cast<float>(static_cast<int32_t>(static_cast<uint32_t>(globTimeMs) -
                                                               static_cast<uint32_t>(timeMs)));
    float fade = 1 - (dt - 2) * invT;
    saturate(fade, 0, 1);
    return fade;
}

float FadingAccuracyRef(int32_t globTimeMs, int32_t timeMs, float accuracy)
{
    const float AccuracyLast = 7200;
    int32_t cutoffMs = static_cast<int32_t>(static_cast<uint32_t>(globTimeMs) -
                                            static_cast<uint32_t>(toLargeInt(1e3f * AccuracyLast)) -
                                            static_cast<uint32_t>(toLargeInt(1e3f * 2.0f)));
    if (timeMs < cutoffMs)
    {
        return 0;
    }
    const float invT = 1.0 / AccuracyLast;
    float dt = 1e-3f * static_cast<float>(static_cast<int32_t>(static_cast<uint32_t>(globTimeMs) -
                                                               static_cast<uint32_t>(timeMs)));
    float fade = 1 - (dt - 2) * invT;
    saturate(fade, 0, 1);
    return accuracy * fade;
}
} // namespace

ORACLE_OP(ai_game_r12)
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
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 64)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                int32_t g = 0, t = 0;
                if (!cur.ReadI32(g) || !cur.ReadI32(t))
                {
                    return;
                }
                out.Text("c" + std::to_string(i) + ".v", CanonF32Hex(FadingPositionAccuracyRef(g, t)));
            }
            break;
        }
        case 1:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 64)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                int32_t g = 0, t = 0;
                float acc = 0.0F;
                if (!cur.ReadI32(g) || !cur.ReadI32(t) || !cur.ReadF32(acc))
                {
                    return;
                }
                out.Text("c" + std::to_string(i) + ".v", CanonF32Hex(FadingAccuracyRef(g, t, acc)));
            }
            break;
        }
        case 2:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 64)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                float corners[4][2];
                for (int j = 0; j < 4; j++)
                {
                    if (!cur.ReadF32(corners[j][0]) || !cur.ReadF32(corners[j][1]))
                    {
                        return;
                    }
                }
                int32_t fx = 0, fz = 0, r = 0;
                if (!cur.ReadI32(fx) || !cur.ReadI32(fz) || !cur.ReadI32(r))
                {
                    return;
                }
                float xMin = corners[0][0];
                float xMax = corners[0][0];
                int32_t jzMin = 0;
                float zMin = corners[0][1];
                float zMax = corners[0][1];
                for (int j = 1; j < 4; j++)
                {
                    if (corners[j][0] < xMin)
                    {
                        xMin = corners[j][0];
                    }
                    else if (corners[j][0] > xMax)
                    {
                        xMax = corners[j][0];
                    }
                    if (corners[j][1] < zMin)
                    {
                        zMin = corners[j][1];
                        jzMin = j;
                    }
                    else if (corners[j][1] > zMax)
                    {
                        zMax = corners[j][1];
                    }
                }
                std::string p = "c" + std::to_string(i);
                int32_t xHi = static_cast<int32_t>(static_cast<uint32_t>(fx + 1) * static_cast<uint32_t>(r));
                int32_t xLo = static_cast<int32_t>(static_cast<uint32_t>(fx) * static_cast<uint32_t>(r));
                int32_t zHi = static_cast<int32_t>(static_cast<uint32_t>(fz + 1) * static_cast<uint32_t>(r));
                int32_t zLo = static_cast<int32_t>(static_cast<uint32_t>(fz) * static_cast<uint32_t>(r));
                if (xMin >= xHi || xMax < xLo || zMin >= zHi || zMax < zLo)
                {
                    out.Int(p + ".ok", 0);
                }
                else
                {
                    out.Int(p + ".ok", 1);
                    out.Text(p + ".xmin", CanonF32Hex(xMin));
                    out.Text(p + ".xmax", CanonF32Hex(xMax));
                    out.Text(p + ".zmin", CanonF32Hex(zMin));
                    out.Text(p + ".zmax", CanonF32Hex(zMax));
                    out.Int(p + ".jz", jzMin);
                }
            }
            break;
        }
        default:
            break;
    }
}
