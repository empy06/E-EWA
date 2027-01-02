#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/MathDefs.hpp>

#include <cmath>
#include <cstdint>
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

void EmitCellCase(int32_t i, int32_t x, int32_t z, int32_t operItemRange, int32_t landRange, Oracle::Dump& out)
{
    std::string p = "c" + std::to_string(i);
    if (operItemRange <= 0)
    {
        out.Int(p + ".ok", 0);
        return;
    }
    int32_t limit = static_cast<int32_t>(static_cast<uint32_t>(operItemRange) * static_cast<uint32_t>(landRange));
    if (x < 0 || x >= limit || z < 0 || z >= limit)
    {
        out.Int(p + ".ok", 0);
        return;
    }
    int32_t x0 = x / operItemRange;
    int32_t z0 = z / operItemRange;
    int32_t x1 = x - x0 * operItemRange;
    int32_t z1 = z - z0 * operItemRange;
    out.Int(p + ".ok", 1);
    out.Int(p + ".x0", x0);
    out.Int(p + ".z0", z0);
    out.Int(p + ".x1", x1);
    out.Int(p + ".z1", z1);
}
} // namespace

ORACLE_OP(ai_game_r11)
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
        case 1:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 64)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                int32_t x = 0, z = 0, r = 0, l = 0;
                if (!cur.ReadI32(x) || !cur.ReadI32(z) || !cur.ReadI32(r) || !cur.ReadI32(l))
                {
                    return;
                }
                EmitCellCase(i, x, z, r, l, out);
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
                int32_t x = 0, z = 0, xb = 0, zb = 0, xs = 0, zs = 0;
                if (!cur.ReadI32(x) || !cur.ReadI32(z) || !cur.ReadI32(xb) || !cur.ReadI32(zb) || !cur.ReadI32(xs) ||
                    !cur.ReadI32(zs))
                {
                    return;
                }
                int32_t xrest = static_cast<int32_t>(static_cast<uint32_t>(x) - static_cast<uint32_t>(xb));
                int32_t zrest = static_cast<int32_t>(static_cast<uint32_t>(z) - static_cast<uint32_t>(zb));
                int32_t nMax = xrest;
                if (zrest > nMax)
                {
                    nMax = zrest;
                }
                int32_t t = static_cast<int32_t>(static_cast<uint32_t>(xs) - 1u - static_cast<uint32_t>(xrest));
                if (t > nMax)
                {
                    nMax = t;
                }
                t = static_cast<int32_t>(static_cast<uint32_t>(zs) - 1u - static_cast<uint32_t>(zrest));
                if (t > nMax)
                {
                    nMax = t;
                }
                std::string p = "c" + std::to_string(i);
                if (nMax >= 160)
                {
                    out.Int(p + ".ok", 0);
                }
                else
                {
                    out.Int(p + ".ok", 1);
                    out.Int(p + ".n", nMax);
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
                int32_t nMax = 0;
                float nearestDist2 = 0.0F;
                float invOperItemGrid = 0.0F;
                if (!cur.ReadI32(nMax) || !cur.ReadF32(nearestDist2) || !cur.ReadF32(invOperItemGrid))
                {
                    return;
                }
                if (!std::isfinite(nearestDist2) || nearestDist2 < 0.0F || !std::isfinite(invOperItemGrid))
                {
                    return;
                }
                if (nearestDist2 < 1e9)
                {
                    float maxDist = std::sqrt(nearestDist2) * H_SQRT2;
                    int maxDistGrid = toIntCeil(maxDist * invOperItemGrid);
                    if (maxDistGrid < nMax)
                    {
                        nMax = maxDistGrid;
                    }
                }
                out.Int("c" + std::to_string(i) + ".n", nMax);
            }
            break;
        }
        default:
            break;
    }
}
