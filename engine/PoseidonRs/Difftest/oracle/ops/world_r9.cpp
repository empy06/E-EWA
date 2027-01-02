#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Foundation/Math/MathOpt.hpp>

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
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

    bool ReadVec3(Vector3& out)
    {
        float x = 0.0f, y = 0.0f, z = 0.0f;
        if (!ReadF32(x) || !ReadF32(y) || !ReadF32(z))
        {
            return false;
        }
        out = Vector3(x, y, z);
        return true;
    }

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

inline int AvoidSteepChangeOracle(int val, int x, bool& someChange)
{
    if (std::abs(x) > std::abs(val))
    {
        return val;
    }
    const int maxDif = 2;
    int dif = val - x;
    if (dif > maxDif)
    {
        dif = maxDif;
    }
    else if (dif < -maxDif)
    {
        dif = -maxDif;
    }
    if (dif)
    {
        someChange = true;
    }
    return x + dif;
}
} // namespace

ORACLE_OP(world_r9)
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
            int32_t val = 0, x = 0;
            uint8_t init = 0;
            if (!cur.ReadI32(val) || !cur.ReadI32(x) || !cur.ReadU8(init))
            {
                return;
            }
            if (val == INT32_MIN || x == INT32_MIN)
            {
                return;
            }
            const int64_t diff64 = static_cast<int64_t>(val) - static_cast<int64_t>(x);
            if (diff64 > INT32_MAX || diff64 < INT32_MIN)
            {
                return;
            }
            bool someChange = init != 0;
            int res = AvoidSteepChangeOracle(val, x, someChange);
            out.Int("val", res);
            out.Int("changed", someChange ? 1 : 0);
            break;
        }
        case 1:
        {
            float v0y = 0.0f, v1y = 0.0f;
            if (!cur.ReadF32(v0y) || !cur.ReadF32(v1y))
            {
                return;
            }
            out.Int("cmp", Poseidon::Foundation::sign(v1y - v0y));
            break;
        }
        case 2:
        {
            float visibleSize = 0.0f;
            Vector3 from, to;
            if (!cur.ReadF32(visibleSize) || !cur.ReadVec3(from) || !cur.ReadVec3(to))
            {
                return;
            }
            float unimportance = visibleSize;
            saturateMax(unimportance, 2);
            float dist2 = from.Distance2(to);
            if (dist2 > Square(200))
            {
                unimportance *= 2;
                if (dist2 > Square(600))
                {
                    unimportance *= 2;
                }
            }
            PushF32Hex(out, "unimp", unimportance);
            break;
        }
        case 3:
        {
            float alpha = 0.0f, deltaT = 0.0f, invTtl = 0.0f;
            uint8_t isShadow = 0;
            if (!cur.ReadF32(alpha) || !cur.ReadU8(isShadow) || !cur.ReadF32(deltaT) || !cur.ReadF32(invTtl))
            {
                return;
            }
            bool shouldDelete = false;
            if (!isShadow)
            {
                alpha = 0;
            }
            alpha -= deltaT * invTtl;
            if (alpha <= 0.05)
            {
                alpha = 0;
                shouldDelete = true;
            }
            PushF32Hex(out, "alpha", alpha);
            out.Int("delete", shouldDelete ? 1 : 0);
            break;
        }
        case 4:
        {
            float alpha = 0.0f;
            if (!cur.ReadF32(alpha))
            {
                return;
            }
            int a = toIntFloor(alpha * 255);
            if (a < 0)
            {
                a = 0;
            }
            if (a > 255)
            {
                a = 255;
            }
            out.Int("byte", a);
            break;
        }
    }
}
