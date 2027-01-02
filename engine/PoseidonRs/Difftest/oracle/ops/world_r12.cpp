#include "Oracle.hpp"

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

const float MassCorrect = 1.0;
const float SpeedCorrect = 1 / 7.5;
const float InvSpeedCorrect = 1.0 / SpeedCorrect;

static Vector3 ParachuteBodyFriction(Vector3Val speed, float open)
{
    float openFactor = open * open * 0.75 + open * 0.25;
    Vector3 friction;
    friction.Init();
    float linCoef = openFactor * 0.95 + 0.05;
    float quadCoef = openFactor * 0.95 + 0.05;
    friction[0] = speed[0] * fabs(speed[0]) * 10 * quadCoef + speed[0] * 30 * linCoef;
    friction[1] = speed[1] * fabs(speed[1]) * 30 * quadCoef + speed[1] * 100 * linCoef;
    friction[2] = speed[2] * fabs(speed[2]) * 10 * quadCoef + speed[2] * 30 * linCoef;
    return friction;
}

static Vector3 SeaGullBodyFriction(Vector3Val oSpeed)
{
    Vector3 friction;
    friction.Init();
    Vector3 speed = oSpeed * InvSpeedCorrect;
    friction[0] = speed[0] * fabs(speed[0]) * 25 + speed[0] * 1500 + fSign(speed[0]) * 40;
    friction[1] = speed[1] * fabs(speed[1]) * 12 + speed[1] * 700 + fSign(speed[1]) * 20;
    friction[2] = speed[2] * fabs(speed[2]) * 2.5 + speed[2] * 100 + fSign(speed[2]) * 6;
    return friction * MassCorrect;
}

static Vector3 SeaGullWingUpForce(Vector3Val oSpeed, float coef, float wingDive)
{
    float angle = -wingDive;
    float s = angle, c = 1 - angle * angle * 0.5;
    Matrix3 wingRot;
    wingRot.SetIdentity();
    wingRot(1, 1) = +c, wingRot(1, 2) = -s;
    wingRot(2, 1) = +s, wingRot(2, 2) = +c;

    Matrix3 wingRotInv;
    wingRotInv.SetIdentity();
    wingRotInv(1, 1) = +c, wingRotInv(1, 2) = +s;
    wingRotInv(2, 1) = -s, wingRotInv(2, 2) = +c;

    Vector3 speed = wingRotInv * (0.04 * oSpeed);
    float forceUp = 0;

    float zSpeed = fabs(oSpeed[2]) - 2;
    float spd1 = speed[1] + 6 - 36 * coef;
    forceUp += spd1 * fabs(spd1) * -50 + spd1 * -5000;
    forceUp += zSpeed * 20000;
    Vector3 ret = wingRot.DirectionUp() * (forceUp * MassCorrect * 1.2);

    return ret;
}
} // namespace

ORACLE_OP(world_r12)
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
            float sx = 0.0f, sy = 0.0f, sz = 0.0f, open = 0.0f;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz) || !cur.ReadF32(open))
            {
                return;
            }
            Vector3 res = ParachuteBodyFriction(Vector3(sx, sy, sz), open);
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
        case 1:
        {
            float sx = 0.0f, sy = 0.0f, sz = 0.0f;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz))
            {
                return;
            }
            Vector3 res = SeaGullBodyFriction(Vector3(sx, sy, sz));
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
        case 2:
        {
            float sx = 0.0f, sy = 0.0f, sz = 0.0f, coef = 0.0f, wingDive = 0.0f;
            if (!cur.ReadF32(sx) || !cur.ReadF32(sy) || !cur.ReadF32(sz) || !cur.ReadF32(coef) ||
                !cur.ReadF32(wingDive))
            {
                return;
            }
            Vector3 res = SeaGullWingUpForce(Vector3(sx, sy, sz), coef, wingDive);
            PushF32Hex(out, "x", res[0]);
            PushF32Hex(out, "y", res[1]);
            PushF32Hex(out, "z", res[2]);
            break;
        }
    }
}
