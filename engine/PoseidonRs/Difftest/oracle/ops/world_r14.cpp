#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Foundation/Math/MathDefs.hpp>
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

static Vector3 TankFriction(Vector3Par speed, float mass)
{
    Vector3 friction;
    friction.Init();
    friction[0] = speed[0] * fabs(speed[0]) * 50 + speed[0] * 1500 + fSign(speed[0]) * 300;
    friction[1] = speed[1] * fabs(speed[1]) * 50 + speed[1] * 1100 + fSign(speed[1]) * 60;
    friction[2] = speed[2] * fabs(speed[2]) * 15 + speed[2] * 100 + fSign(speed[2]) * 10;
    return friction * mass * (1.0f / 60000);
}

static Vector3 TankLandFrictionForce(Vector3Par fSpeed, bool brakeFriction)
{
    Vector3 pForce;
    pForce.Init();
    pForce[0] = fSpeed[0] * 2000 + fSign(fSpeed[0]) * 30000;
    pForce[1] = fSpeed[1] * 8000 + fSign(fSpeed[1]) * 5000;
    if (brakeFriction)
    {
        pForce[2] = fSpeed[2] * 200 + fSign(fSpeed[2]) * 40000;
    }
    else
    {
        pForce[2] = fSpeed[2] * 100 + fSign(fSpeed[2]) * 2000;
    }
    return pForce;
}

static Vector3 TankLandMovedFrictionForce(Vector3Par speed, bool hasTexture, float roughness, bool brakeFriction)
{
    float soft = 0;
    if (hasTexture)
    {
        soft = roughness * 0.7f;
        saturateMin(soft, 1);
    }
    float landMoved = 0.01f * soft;
    if (brakeFriction)
    {
        landMoved *= 2;
    }
    Vector3 pForce;
    pForce.Init();
    pForce[0] = speed[0] * 35.0f * landMoved;
    pForce[1] = 0;
    pForce[2] = speed[2] * 6.0f * landMoved;
    return pForce;
}

static Vector3 TankAddFriction(Vector3Val force, Vector3Val friction)
{
    Vector3 res = force + friction;
    if (res[0] * force[0] <= 0)
    {
        res[0] = 0;
    }
    if (res[1] * force[1] <= 0)
    {
        res[1] = 0;
    }
    if (res[2] * force[2] <= 0)
    {
        res[2] = 0;
    }
    return res;
}

static Vector3 ShipDragFriction(Vector3Par speed, float mass)
{
    Vector3 friction;
    friction.Init();
    friction[1] = speed[1] * fabs(speed[1]) * 70 + speed[1] * 1100 + fSign(speed[1]) * 20;
    friction[0] = fSign(speed[0]) * 50;
    friction[2] = fSign(speed[2]) * 5;
    return friction * mass * (1.0 / 60000);
}

static Vector3 ShipDragForce(Vector3Par speed, float mass)
{
    Vector3 friction;
    friction.Init();
    friction[0] = -speed[0] * fabs(speed[0]) * 3000 - speed[0] * 30000;
    friction[1] = 0;
    friction[2] = -speed[2] * fabs(speed[2]) * 70 - speed[2] * 50;
    return friction * mass * (1.0 / 60000);
}
} // namespace

ORACLE_OP(world_r14)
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
            float sx = 0.0f, sy = 0.0f, sz = 0.0f, mass = 0.0f;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz) || !cur.ReadF32(mass))
            {
                return;
            }
            Vector3 res = TankFriction(Vector3(sx, sy, sz), mass);
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
        case 1:
        {
            float sx = 0.0f, sy = 0.0f, sz = 0.0f;
            uint8_t brake = 0;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz) || !cur.ReadU8(brake))
            {
                return;
            }
            Vector3 res = TankLandFrictionForce(Vector3(sx, sy, sz), brake != 0);
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
        case 2:
        {
            float sx = 0.0f, sy = 0.0f, sz = 0.0f, roughness = 0.0f;
            uint8_t hasTexture = 0, brake = 0;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz) || !cur.ReadU8(hasTexture) ||
                !cur.ReadF32(roughness) || !cur.ReadU8(brake))
            {
                return;
            }
            Vector3 res = TankLandMovedFrictionForce(Vector3(sx, sy, sz), hasTexture != 0, roughness, brake != 0);
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
        case 3:
        {
            float fx = 0.0f, fy = 0.0f, fz = 0.0f, rx = 0.0f, ry = 0.0f, rz = 0.0f;
            if (!cur.ReadF32(fx) || !cur.ReadF32(fy) || !cur.ReadF32(fz) || !cur.ReadF32(rx) || !cur.ReadF32(ry) ||
                !cur.ReadF32(rz))
            {
                return;
            }
            Vector3 res = TankAddFriction(Vector3(fx, fy, fz), Vector3(rx, ry, rz));
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
        case 4:
        {
            float sx = 0.0f, sy = 0.0f, sz = 0.0f, mass = 0.0f;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz) || !cur.ReadF32(mass))
            {
                return;
            }
            Vector3 res = ShipDragFriction(Vector3(sx, sy, sz), mass);
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
        case 5:
        {
            float sx = 0.0f, sy = 0.0f, sz = 0.0f, mass = 0.0f;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz) || !cur.ReadF32(mass))
            {
                return;
            }
            Vector3 res = ShipDragForce(Vector3(sx, sy, sz), mass);
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
    }
}
