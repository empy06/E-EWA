#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/FltOpts.hpp>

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
} // namespace

ORACLE_OP(world_r11)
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
            float baseVal = 0.0f;
            uint8_t canFloat = 0, waterContact = 0, landContact = 0;
            if (!cur.ReadF32(baseVal) || !cur.ReadU8(canFloat) || !cur.ReadU8(waterContact) ||
                !cur.ReadU8(landContact))
            {
                return;
            }
            float val = baseVal;
            if (canFloat && waterContact && !landContact)
            {
                val *= 8;
            }
            PushF32Hex(out, "val", val);
            break;
        }
        case 1:
        {
            float baseVal = 0.0f;
            uint8_t canFloat = 0, waterContact = 0;
            if (!cur.ReadF32(baseVal) || !cur.ReadU8(canFloat) || !cur.ReadU8(waterContact))
            {
                return;
            }
            float val = baseVal;
            if (canFloat && waterContact)
            {
                val *= 3;
            }
            PushF32Hex(out, "val", val);
            break;
        }
        case 2:
        {
            float thrust = 0.0f, thrustWanted = 0.0f, dammage = 0.0f, exhaustSize = 0.0f;
            uint8_t gearSound = 0;
            if (!cur.ReadF32(thrust) || !cur.ReadF32(thrustWanted) || !cur.ReadF32(dammage) ||
                !cur.ReadU8(gearSound) || !cur.ReadF32(exhaustSize))
            {
                return;
            }
            float moreThrust = thrustWanted - thrust;
            saturate(moreThrust, 0, 0.2);
            float intensity = thrust * 0.3 + moreThrust * 3 + 0.1;
            if (gearSound)
            {
                intensity = 1;
            }
            intensity += dammage * 0.2;
            intensity *= 1 + dammage;
            float alpha = intensity * 0.3;
            float density = intensity * 0.5 + 0.05;
            float speedScale = 9 * floatMin(1, exhaustSize);
            float colorScale = 1 - dammage;
            PushF32Hex(out, "alpha", alpha);
            PushF32Hex(out, "density", density);
            PushF32Hex(out, "speed_scale", speedScale);
            PushF32Hex(out, "color_scale", colorScale);
            break;
        }
        case 3:
        {
            float ttl = 0.0f;
            if (!cur.ReadF32(ttl))
            {
                return;
            }
            float timeDelta = ttl * 0.05;
            PushF32Hex(out, "prec", floatMax(0.1, timeDelta));
            break;
        }
        case 4:
        {
            float normalY = 0.0f;
            int32_t v0 = 0, v1 = 0, v2 = 0, v3 = 0;
            if (!cur.ReadF32(normalY) || !cur.ReadI32(v0) || !cur.ReadI32(v1) || !cur.ReadI32(v2) ||
                !cur.ReadI32(v3))
            {
                return;
            }
            int32_t flipped = 0;
            if (normalY > 0)
            {
                int32_t t0 = v0, t1 = v1, t2 = v2, t3 = v3;
                v0 = t1;
                v1 = t0;
                v2 = t3;
                v3 = t2;
                flipped = 1;
            }
            out.Int("flipped", flipped);
            out.Int("v0", v0);
            out.Int("v1", v1);
            out.Int("v2", v2);
            out.Int("v3", v3);
            break;
        }
        case 5:
        {
            uint8_t isDestroyed = 0;
            int32_t destrType = 0;
            if (!cur.ReadU8(isDestroyed) || !cur.ReadI32(destrType))
            {
                return;
            }
            bool hasGeom = !isDestroyed ? true : (destrType != 3 && destrType != 4);
            out.Int("has_geom", hasGeom ? 1 : 0);
            break;
        }
        case 6:
        {
            float current = 0.0f, val = 0.0f;
            if (!cur.ReadF32(current) || !cur.ReadF32(val))
            {
                return;
            }
            int32_t action = 0;
            if (std::fabs(val - current) < 1e-6)
            {
                action = 0;
            }
            else if (val > 0)
            {
                action = 1;
            }
            else
            {
                action = 2;
            }
            out.Int("action", action);
            break;
        }
    }
}
