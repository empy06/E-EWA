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

static Vector3 HelicopterBodyFriction(Vector3Val speed, float rotorEff, bool large)
{
    Vector3 friction;
    friction.Init();
    float stabXY = rotorEff * 0.9 + 0.1;
    friction[0] = speed[0] * fabs(speed[0]) * 25 + speed[0] * 1500 + fSign(speed[0]) * 40;
    if (!large)
    {
        friction[1] = speed[1] * fabs(speed[1]) * 3 + speed[1] * 500 + fSign(speed[1]) * 15;
        friction[2] = speed[2] * fabs(speed[2]) * 1 + speed[2] * 100 + fSign(speed[2]) * 6;
    }
    else
    {
        friction[1] = speed[1] * fabs(speed[1]) * 4 + speed[1] * 500 + fSign(speed[1]) * 15;
        friction[2] = (speed[2] * fabs(speed[2]) * 1 + speed[2] * 100 + fSign(speed[2]) * 6 +
                       speed[2] * speed[2] * speed[2] * 0.05f);
    }
    friction[0] *= stabXY;
    friction[1] *= stabXY;
    return friction;
}

static Vector3 HelicopterRotorUpForce(Vector3Val speed, float coef, float alt)
{
    Vector3 force(VZero);
    float spd1 = speed[1] + 6 - 36 * coef;
    saturateMax(spd1, -5);
    force[1] += speed[0] * speed[0] * -4 + fabs(speed[0]) * 660;
    force[1] += spd1 * fabs(spd1) * -400 + spd1 * -14000;
    force[1] += speed[2] * speed[2] * -4 + fabs(speed[2]) * 660;
    saturateMax(force[1], -7000);

    float fwdCoef = speed[2] * (1.0 / 20);
    saturate(fwdCoef, -1, 1);
    force[2] += force[1] * 0.1 * fwdCoef;
    const float altFullForce = 1000;
    const float altNoForce = 3000;
    if (alt > altFullForce)
    {
        float altCoef = 1 - (alt - altFullForce) * (1 / (altNoForce - altFullForce));
        force *= altCoef;
    }
    return force;
}

static float AirplaneUpForce(float speed, float aoa, float maxSpeed)
{
    const static float maxG[] = {0.0, 0.1, 0.4, 2.2, 3.3, 3.5, 3.2, 2.5, 1.0, 0.0};
    const int maxI = sizeof(maxG) / sizeof(*maxG) - 1;
    const float maxAoa = 16 * H_PI / 180;
    const float minAoa = -3 * H_PI / 180;
    const float neutralAoa = 5 * H_PI / 180;
    aoa += neutralAoa;

    if (aoa > maxAoa)
    {
        aoa = 2 * maxAoa - aoa;
        if (aoa < 0)
        {
            aoa = 0;
        }
    }
    if (aoa < minAoa)
    {
        aoa = minAoa;
    }
    aoa *= 1 / maxAoa;
    float fSpeed = maxI * (speed * 0.7 / maxSpeed);
    int iLow = toIntFloor(fSpeed);
    float frac = fSpeed - iLow;
    if (iLow >= maxI)
    {
        return 0;
    }
    if (iLow < 0)
    {
        return 0;
    }
    float fLow = maxG[iLow];
    float fHigh = maxG[iLow + 1];
    float speedCoef = fLow + (fHigh - fLow) * frac;
    float ret = speedCoef * aoa;
    return ret;
}

static Vector3 CarFriction(Vector3Par speed, float mass)
{
    Vector3 friction;
    friction.Init();
    friction[0] = speed[0] * fabs(speed[0]) * 10 + speed[0] * 20 + fSign(speed[0]) * 10;
    friction[1] = speed[1] * fabs(speed[1]) * 7 + speed[1] * 20 + fSign(speed[1]) * 10;
    friction[2] = speed[2] * fabs(speed[2]) * 5 + speed[2] * 20 + fSign(speed[2]) * 10;
    return friction * mass * (1.0 / 1700);
}

static Vector3 MotorcycleFriction(Vector3Par speed, float mass)
{
    Vector3 friction;
    friction.Init();
    friction[0] = speed[0] * fabs(speed[0]) * 10 + speed[0] * 20 + fSign(speed[0]) * 10;
    friction[1] = speed[1] * fabs(speed[1]) * 7 + speed[1] * 20 + fSign(speed[1]) * 10;
    friction[2] = speed[2] * fabs(speed[2]) * 5 + speed[2] * 20 + fSign(speed[2]) * 10;
    return friction * mass * (1.0 / 4500);
}
} // namespace

ORACLE_OP(world_r13)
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
            float sx = 0.0f, sy = 0.0f, sz = 0.0f, rotorEff = 0.0f;
            uint8_t large = 0;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz) || !cur.ReadF32(rotorEff) ||
                !cur.ReadU8(large))
            {
                return;
            }
            Vector3 res = HelicopterBodyFriction(Vector3(sx, sy, sz), rotorEff, large != 0);
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
        case 1:
        {
            float sx = 0.0f, sy = 0.0f, sz = 0.0f, coef = 0.0f, alt = 0.0f;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz) || !cur.ReadF32(coef) ||
                !cur.ReadF32(alt))
            {
                return;
            }
            Vector3 res = HelicopterRotorUpForce(Vector3(sx, sy, sz), coef, alt);
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
        case 2:
        {
            float speed = 0.0f, aoa = 0.0f, maxSpeed = 0.0f;
            if (!cur.ReadF32(speed) || !cur.ReadF32(aoa) || !cur.ReadF32(maxSpeed))
            {
                return;
            }
            float res = AirplaneUpForce(speed, aoa, maxSpeed);
            PushF32Hex(out, "up", res);
            break;
        }
        case 3:
        {
            float sx = 0.0f, sy = 0.0f, sz = 0.0f, mass = 0.0f;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz) || !cur.ReadF32(mass))
            {
                return;
            }
            Vector3 res = CarFriction(Vector3(sx, sy, sz), mass);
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
            Vector3 res = MotorcycleFriction(Vector3(sx, sy, sz), mass);
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
    }
}
