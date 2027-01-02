#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/MathDefs.hpp>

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

float DeterministicFieldCost(int32_t x, int32_t z, int32_t blockX, int32_t blockZ, float unacc)
{
    if (x == blockX && z == blockZ)
    {
        return unacc;
    }
    float h = static_cast<float>((x * 37 + z * 91) & 0xff);
    return 0.5F + h * 0.125F;
}

float RefOperMapGetCost(int32_t xf, int32_t zf, int32_t dir)
{
    auto fc = [](int32_t x, int32_t z) -> float { return DeterministicFieldCost(x, z, 999, 999, 1e20F); };
    const float H_SQRT5 = 2.2360679775;
    const float H_SQRT5_4 = 0.25 * H_SQRT5;
    const float H_SQRT2_2 = 0.5 * H_SQRT2;
    switch (dir)
    {
        case 0:
            return 0.5 * (fc(xf, zf) + fc(xf, zf - 1));
        case 1:
            return H_SQRT5_4 * (fc(xf, zf) + fc(xf, zf - 1) + fc(xf - 1, zf - 1) + fc(xf - 1, zf - 2));
        case 2:
            return H_SQRT2_2 * (fc(xf, zf) + fc(xf - 1, zf - 1));
        case 3:
            return H_SQRT5_4 * (fc(xf, zf) + fc(xf - 1, zf) + fc(xf - 1, zf - 1) + fc(xf - 2, zf - 1));
        case 4:
            return 0.5 * (fc(xf, zf) + fc(xf - 1, zf));
        case 5:
            return H_SQRT5_4 * (fc(xf, zf) + fc(xf - 1, zf) + fc(xf - 1, zf + 1) + fc(xf - 2, zf + 1));
        case 6:
            return H_SQRT2_2 * (fc(xf, zf) + fc(xf - 1, zf + 1));
        case 7:
            return H_SQRT5_4 * (fc(xf, zf) + fc(xf, zf + 1) + fc(xf - 1, zf + 1) + fc(xf - 1, zf + 2));
        case 8:
            return 0.5 * (fc(xf, zf) + fc(xf, zf + 1));
        case 9:
            return H_SQRT5_4 * (fc(xf, zf) + fc(xf, zf + 1) + fc(xf + 1, zf + 1) + fc(xf + 1, zf + 2));
        case 10:
            return H_SQRT2_2 * (fc(xf, zf) + fc(xf + 1, zf + 1));
        case 11:
            return H_SQRT5_4 * (fc(xf, zf) + fc(xf + 1, zf) + fc(xf + 1, zf + 1) + fc(xf + 2, zf + 1));
        case 12:
            return 0.5 * (fc(xf, zf) + fc(xf + 1, zf));
        case 13:
            return H_SQRT5_4 * (fc(xf, zf) + fc(xf + 1, zf) + fc(xf + 1, zf - 1) + fc(xf + 2, zf - 1));
        case 14:
            return H_SQRT2_2 * (fc(xf, zf) + fc(xf + 1, zf - 1));
        case 15:
            return H_SQRT5_4 * (fc(xf, zf) + fc(xf, zf - 1) + fc(xf + 1, zf - 1) + fc(xf + 1, zf - 2));
        case 16:
            return 0.5 * (fc(xf, zf) + fc(xf, zf - 2)) + fc(xf, zf - 1);
        case 17:
            return 0.5 * (fc(xf, zf) + fc(xf - 2, zf)) + fc(xf - 1, zf);
        case 18:
            return 0.5 * (fc(xf, zf) + fc(xf, zf + 2)) + fc(xf, zf + 1);
        case 19:
            return 0.5 * (fc(xf, zf) + fc(xf + 2, zf)) + fc(xf + 1, zf);
    }
    return 0;
}

bool RefIsIntersection(int32_t xs, int32_t zs, int32_t xe, int32_t ze, int32_t bx, int32_t bz, float unacc, float& cost,
                       float& costPerItem)
{
    auto GetFieldCost = [&](int32_t x, int32_t z) -> float { return DeterministicFieldCost(x, z, bx, bz, unacc); };
    if (xs == xe && zs == ze)
    {
        cost = 0;
        costPerItem = 1;
        return false;
    }
    float dx = xe - xs;
    float dz = ze - zs;
    int incz = zs < ze ? 1 : -1;
    int incx = xs < xe ? 1 : -1;
    cost = 0;

    if (std::fabs(dx) < std::fabs(dz))
    {
        float invabsdz = 1.0 / std::fabs(dz);
        dx *= invabsdz;
        float invdx = dx != 0 ? 1.0 / dx : 1e10;
        float coef = std::sqrt(1 + dx * dx);
        float x = xs + 0.5;
        for (int z = zs; z != ze + incz; z += incz)
        {
            x += 0.5 * dx;
            if (toIntFloor(x) != xs)
            {
                float cost1 = GetFieldCost(xs, z);
                float cost2 = GetFieldCost(xs + incx, z);
                float a;
                if (dx > 0)
                {
                    a = (x - (xs + 1)) * invdx;
                }
                else
                {
                    a = (x - xs) * invdx;
                }
                if (a < 0.99f && cost1 >= unacc)
                {
                    return true;
                }
                if (a > 0.01f && cost2 >= unacc)
                {
                    return true;
                }
                if (z != zs)
                {
                    cost += a * cost2 + (1.0 - a) * cost1;
                }
                xs += incx;
            }
            else
            {
                float cost1 = GetFieldCost(xs, z);
                if (cost1 >= unacc)
                {
                    return true;
                }
                if (z != zs)
                {
                    cost += cost1;
                }
            }
            x += 0.5 * dx;
        }
        costPerItem = cost * invabsdz;
        cost *= coef;
    }
    else
    {
        float invabsdx = 1.0 / std::fabs(dx);
        dz *= invabsdx;
        float invdz = dz != 0 ? 1.0 / dz : 1e10;
        float coef = std::sqrt(1 + dz * dz);
        float z = zs + 0.5;
        for (int x = xs; x != xe + incx; x += incx)
        {
            z += 0.5 * dz;
            if (toIntFloor(z) != zs)
            {
                float cost1 = GetFieldCost(x, zs);
                float cost2 = GetFieldCost(x, zs + incz);
                float a;
                if (dz > 0)
                {
                    a = (z - (zs + 1)) * invdz;
                }
                else
                {
                    a = (z - zs) * invdz;
                }
                if (a < 0.99f && cost1 >= unacc)
                {
                    return true;
                }
                if (a > 0.01f && cost2 >= unacc)
                {
                    return true;
                }
                if (x != xs)
                {
                    cost += a * cost2 + (1.0 - a) * cost1;
                }
                zs += incz;
            }
            else
            {
                float cost1 = GetFieldCost(x, zs);
                if (cost1 >= unacc)
                {
                    return true;
                }
                if (x != xs)
                {
                    cost += cost1;
                }
            }
            z += 0.5 * dz;
        }
        costPerItem = cost * invabsdx;
        cost *= coef;
    }
    return false;
}
} // namespace

ORACLE_OP(ai_game_r10)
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
            if (!cur.ReadI32(n) || n < 0 || n > 32)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                float px = 0, pz = 0, r = 0, g = 0, ig = 0;
                if (!cur.ReadF32(px) || !cur.ReadF32(pz) || !cur.ReadF32(r) || !cur.ReadF32(g) || !cur.ReadF32(ig))
                {
                    return;
                }
                if (!std::isfinite(px) || !std::isfinite(pz) || !std::isfinite(r) || !std::isfinite(g) ||
                    !std::isfinite(ig) || std::fabs(r * ig) > 32.0F)
                {
                    return;
                }
                int LockRange = toIntCeil(r * ig);
                if (LockRange < 0)
                {
                    LockRange = 0;
                }
                int x = toIntFloor(px * ig);
                int z = toIntFloor(pz * ig);
                int32_t idx = 0;
                for (int xx = -LockRange; xx <= LockRange; xx++)
                {
                    for (int zz = -LockRange; zz <= LockRange; zz++)
                    {
                        float xr = (x + xx + 0.5f) * g - px;
                        float zr = (z + zz + 0.5f) * g - pz;
                        if (xr * xr + zr * zr < r * r || (xx == 0 && zz == 0))
                        {
                            std::string p = "c" + std::to_string(i) + ".p" + std::to_string(idx);
                            out.Int(p + ".x", x + xx);
                            out.Int(p + ".z", z + zz);
                            idx++;
                        }
                    }
                }
                out.Int("c" + std::to_string(i) + ".n", idx);
            }
            break;
        }
        case 1:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 16)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                int32_t xf = 0, zf = 0;
                if (!cur.ReadI32(xf) || !cur.ReadI32(zf))
                {
                    return;
                }
                for (int32_t dir = -1; dir <= 20; dir++)
                {
                    out.Text("o" + std::to_string(i) + ".d" + std::to_string(dir),
                             HexF32(RefOperMapGetCost(xf, zf, dir)));
                }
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
                int32_t xs = 0, zs = 0, xe = 0, ze = 0, bx = 0, bz = 0;
                float u = 0;
                if (!cur.ReadI32(xs) || !cur.ReadI32(zs) || !cur.ReadI32(xe) || !cur.ReadI32(ze) || !cur.ReadI32(bx) ||
                    !cur.ReadI32(bz) || !cur.ReadF32(u))
                {
                    return;
                }
                if (std::abs(static_cast<int64_t>(xe) - static_cast<int64_t>(xs)) > 256 ||
                    std::abs(static_cast<int64_t>(ze) - static_cast<int64_t>(zs)) > 256)
                {
                    return;
                }
                float cost = 0.0F;
                float cpi = 0.0F;
                bool hit = RefIsIntersection(xs, zs, xe, ze, bx, bz, u, cost, cpi);
                std::string p = "c" + std::to_string(i);
                out.Int(p + ".h", hit ? 1 : 0);
                out.Text(p + ".c", HexF32(cost));
                if (!hit)
                {
                    out.Text(p + ".p", HexF32(cpi));
                }
            }
            break;
        }
        default:
            break;
    }
}
