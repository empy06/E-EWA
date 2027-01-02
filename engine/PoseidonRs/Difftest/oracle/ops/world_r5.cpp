#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/MathDefs.hpp>
#include <Poseidon/Foundation/Math/MathOpt.hpp>
#include <Poseidon/Foundation/Time/Time.hpp>

#include <cmath>
#include <cstdint>
#include <cstring>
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
        int32_t bits = 0;
        if (!ReadI32(bits))
        {
            return false;
        }
        std::memcpy(&out, &bits, 4);
        return true;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

uint32_t FloatBits(float v)
{
    uint32_t bits = 0;
    std::memcpy(&bits, &v, 4);
    return bits;
}

int OracleCalculateGradient(float gradient)
{
    gradient = fabs(gradient);
    if (gradient >= 0.95)
    {
        return 7;
    }
    else if (gradient >= 0.60)
    {
        return 6;
    }
    else if (gradient >= 0.40)
    {
        return 5;
    }
    else if (gradient >= 0.25)
    {
        return 4;
    }
    else if (gradient >= 0.15)
    {
        return 3;
    }
    else if (gradient >= 0.10)
    {
        return 2;
    }
    else if (gradient >= 0.05)
    {
        return 1;
    }
    return 0;
}

float OracleMaxGradient(float gradX, float gradZ)
{
    float gradXZ = ((gradX + gradZ) * 0.5) * H_SQRT2;
    return floatMax(gradXZ, floatMax(gradX, gradZ));
}

void RunTerrain(Cursor& cur, Oracle::Dump& out)
{
    float grad = 0.0f, gx = 0.0f, gz = 0.0f, vis = 0.0f;
    if (!cur.ReadF32(grad) || !cur.ReadF32(gx) || !cur.ReadF32(gz) || !cur.ReadF32(vis))
    {
        return;
    }
    out.Int("grad_class", OracleCalculateGradient(grad));
    const float mg = OracleMaxGradient(gx, gz);
    out.Floats("max_grad", &mg, 1);
    out.Int("max_grad_bits", static_cast<int64_t>(FloatBits(mg)));
    const float scaled = vis * 255.0f;
    if (scaled >= -2147483648.0f && scaled < 2147483648.0f)
    {
        int iVis = (int)(vis * 255);
        saturate(iVis, 0, 255);
        out.Int("vis8", iVis);
    }
}

void RunSim(Cursor& cur, Oracle::Dump& out)
{
    float minObstacle = 0.0f, radius = 0.0f, dist2Track = 0.0f;
    int32_t count = 0;
    if (!cur.ReadF32(minObstacle) || !cur.ReadF32(radius) || !cur.ReadF32(dist2Track) || !cur.ReadI32(count) ||
        count < 0 || count > 64)
    {
        return;
    }
    struct Obs
    {
        float objRadius;
        float dist2;
    };
    std::vector<Obs> obs(static_cast<size_t>(count));
    for (int32_t i = 0; i < count; i++)
    {
        if (!cur.ReadF32(obs[i].objRadius) || !cur.ReadF32(obs[i].dist2))
        {
            return;
        }
    }
    float total = 0.0f;
    const float radius2 = Square(radius);
    for (int32_t i = 0; i < count; i++)
    {
        float objRadius = obs[i].objRadius;
        if (objRadius < minObstacle)
        {
            continue;
        }
        const float dist2 = obs[i].dist2;
        if (dist2 > radius2)
        {
            continue;
        }
        saturateMax(objRadius, minObstacle * 4);
        const float invDist = dist2 > 1 ? InvSqrt(dist2) : 1;
        const float relSize = objRadius * invDist;
        total += relSize * 0.2;
    }
    saturateMin(total, 0.90);
    out.Floats("density", &total, 1);
    out.Int("density_bits", static_cast<int64_t>(FloatBits(total)));
    out.Int("should_update", (dist2Track > Square(radius * 0.1)) ? 1 : 0);
}

void RunEntities(Cursor& cur, Oracle::Dump& out)
{
    float mass = 0.0f;
    int32_t brakeMs = 0, timeMs = 0;
    if (!cur.ReadF32(mass) || !cur.ReadI32(brakeMs) || !cur.ReadI32(timeMs))
    {
        return;
    }
    float exhaustSize = mass * (1.0 / 16000);
    saturate(exhaustSize, 0.3, 3);
    out.Floats("exhaust", &exhaustSize, 1);
    out.Int("exhaust_bits", static_cast<int64_t>(FloatBits(exhaustSize)));
    const Time lastPilotBrake(brakeMs);
    const Time now(timeMs);
    out.Int("brake_on", (lastPilotBrake > now - 0.4) ? 1 : 0);
}
} // namespace

ORACLE_OP(world_r5)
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
            RunTerrain(cur, out);
            break;
        case 1:
            RunSim(cur, out);
            break;
        case 2:
            RunEntities(cur, out);
            break;
    }
}
