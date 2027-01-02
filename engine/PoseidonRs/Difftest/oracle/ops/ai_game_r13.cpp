#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Foundation/Math/MathOpt.hpp>

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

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
} // namespace

ORACLE_OP(ai_game_r13)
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
            for (int32_t c = 0; c < n; c++)
            {
                int32_t x = 0, z = 0, landRange = 0, landRangeMask = 0;
                float maxRange = 0.0F, invLandGrid = 0.0F;
                if (!cur.ReadI32(x) || !cur.ReadI32(z) || !cur.ReadF32(maxRange) || !cur.ReadF32(invLandGrid) ||
                    !cur.ReadI32(landRange) || !cur.ReadI32(landRangeMask))
                {
                    return;
                }
                std::string cells;
                int64_t count = 0;
                if (!(maxRange < 0))
                {
                    int r = toIntCeil(maxRange * invLandGrid);
                    int xMin = static_cast<int>(static_cast<uint32_t>(x) - static_cast<uint32_t>(r));
                    int xMax = static_cast<int>(static_cast<uint32_t>(x) + static_cast<uint32_t>(r));
                    int zMin = static_cast<int>(static_cast<uint32_t>(z) - static_cast<uint32_t>(r));
                    int zMax = static_cast<int>(static_cast<uint32_t>(z) + static_cast<uint32_t>(r));
                    if (xMin < landRange && xMax >= 0 && zMin < landRange && zMax >= 0)
                    {
                        saturateMax(xMin, 0);
                        saturateMin(xMax, landRangeMask);
                        saturateMax(zMin, 0);
                        saturateMin(zMax, landRangeMask);
                        for (int i = zMin; i <= zMax; i++)
                        {
                            for (int j = xMin; j <= xMax; j++)
                            {
                                float dist2 = Square(j - x) + Square(i - z);
                                if (dist2 > r * r)
                                {
                                    continue;
                                }
                                if (count > 0)
                                {
                                    cells.push_back(';');
                                }
                                cells += std::to_string(j) + "," + std::to_string(i);
                                count++;
                            }
                        }
                    }
                }
                std::string p = "c" + std::to_string(c);
                out.Int(p + ".n", count);
                out.Text(p + ".cells", cells);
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
            for (int32_t c = 0; c < n; c++)
            {
                int32_t len = 0;
                if (!cur.ReadI32(len) || len < 0 || len > 128)
                {
                    return;
                }
                std::vector<int32_t> xs(len), zs(len);
                std::vector<uint8_t> h(len);
                for (int32_t k = 0; k < len; k++)
                {
                    if (!cur.ReadI32(xs[k]) || !cur.ReadI32(zs[k]) || !cur.ReadU8(h[k]))
                    {
                        return;
                    }
                }
                int32_t lastIndex = 0;
                if (!cur.ReadI32(lastIndex))
                {
                    return;
                }
                if (lastIndex < 0)
                {
                    lastIndex = 0;
                }
                int i = lastIndex + 1;
                if (i >= 1 && i < len)
                {
                    int dx = xs[i] - xs[i - 1];
                    int dz = zs[i] - zs[i - 1];
                    while (i < len - 1 && h[i] == 0 && h[i + 1] == 0 && xs[i + 1] - xs[i] == dx &&
                           zs[i + 1] - zs[i] == dz)
                    {
                        i++;
                    }
                }
                out.Int("c" + std::to_string(c) + ".next", i);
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
            for (int32_t c = 0; c < n; c++)
            {
                int32_t len = 0;
                float minCostPerM = 0.0F;
                if (!cur.ReadI32(len) || !cur.ReadF32(minCostPerM) || len < 0 || len > 128)
                {
                    return;
                }
                std::vector<Vector3> pos(len);
                std::vector<float> costs(len);
                for (int32_t k = 0; k < len; k++)
                {
                    float px = 0.0F, py = 0.0F, pz = 0.0F;
                    if (!cur.ReadF32(px) || !cur.ReadF32(py) || !cur.ReadF32(pz) || !cur.ReadF32(costs[k]))
                    {
                        return;
                    }
                    pos[k] = Vector3(px, py, pz);
                }
                std::string flags;
                int64_t highCount = 0;
                if (len > 1)
                {
                    float maxCostPerM = minCostPerM * 20;
                    saturateMin(maxCostPerM, 3.6);
                    Vector3 lastPos = pos[0];
                    float lastSrcCost = costs[0];
                    float lastDstCost = 0;
                    for (int32_t k = 1; k < len; k++)
                    {
                        Vector3Val p = pos[k];
                        float srcCost = costs[k];
                        float dist = p.Distance(lastPos);
                        float diffCost = srcCost - lastSrcCost;
                        float minCost = minCostPerM * dist;
                        float maxCost = maxCostPerM * dist;
                        if (diffCost < minCost)
                        {
                            diffCost = minCost;
                        }
                        else if (diffCost > maxCost)
                        {
                            if (diffCost > 1e5)
                            {
                                if (highCount > 0)
                                {
                                    flags.push_back(',');
                                }
                                flags += std::to_string(k);
                                highCount++;
                            }
                            diffCost = maxCost;
                        }
                        lastDstCost = lastDstCost + diffCost;
                        costs[k] = lastDstCost;
                        lastPos = p;
                        lastSrcCost = srcCost;
                    }
                }
                std::string p = "c" + std::to_string(c);
                out.Int(p + ".high", highCount);
                out.Text(p + ".flags", flags);
                for (int32_t k = 0; k < len; k++)
                {
                    out.Text(p + ".c" + std::to_string(k), CanonF32Hex(costs[k]));
                }
            }
            break;
        }
        default:
            break;
    }
}
