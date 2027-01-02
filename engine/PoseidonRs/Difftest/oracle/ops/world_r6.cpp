#include "Oracle.hpp"

#include <cmath>
#include <cstdint>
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

uint32_t FloatBits(float v)
{
    uint32_t bits = 0;
    std::memcpy(&bits, &v, 4);
    return bits;
}

void RunBump(Cursor& cur, Oracle::Dump& out)
{
    float bump00 = 0.0f, bump01 = 0.0f, bump10 = 0.0f, bump11 = 0.0f;
    float bumpX = 0.0f, bumpZ = 0.0f, tr = 0.0f, bumpy = 0.0f;
    if (!cur.ReadF32(bump00) || !cur.ReadF32(bump01) || !cur.ReadF32(bump10) || !cur.ReadF32(bump11) ||
        !cur.ReadF32(bumpX) || !cur.ReadF32(bumpZ) || !cur.ReadF32(tr) || !cur.ReadF32(bumpy))
    {
        return;
    }
    float bump0 = bump00 + (bump01 - bump00) * bumpX;
    float bump1 = bump10 + (bump11 - bump10) * bumpX;
    float bump = bump0 + (bump1 - bump0) * bumpZ;
    bump -= 0.5;
    float res = bump * tr * bumpy;
    out.Int("bump_bits", static_cast<int64_t>(FloatBits(res)));
}

void RunSurfaceY(Cursor& cur, Oracle::Dump& out)
{
    float y00 = 0.0f, y01 = 0.0f, y10 = 0.0f, y11 = 0.0f;
    float xIn = 0.0f, zIn = 0.0f, invTerrainGrid = 0.0f;
    if (!cur.ReadF32(y00) || !cur.ReadF32(y01) || !cur.ReadF32(y10) || !cur.ReadF32(y11) || !cur.ReadF32(xIn) ||
        !cur.ReadF32(zIn) || !cur.ReadF32(invTerrainGrid))
    {
        return;
    }
    float y = 0.0f, dx = 0.0f, dy = 0.0f;
    if (xIn <= 1 - zIn)
    {
        float d1000 = y10 - y00;
        float d0100 = y01 - y00;
        dx = d0100 * invTerrainGrid;
        dy = d1000 * invTerrainGrid;
        y = y00 + d1000 * zIn + d0100 * xIn;
    }
    else
    {
        float d1011 = y10 - y11;
        float d0111 = y01 - y11;
        dx = d1011 * -invTerrainGrid;
        dy = d0111 * -invTerrainGrid;
        y = y10 + d0111 - d1011 * xIn - d0111 * zIn;
    }
    out.Int("y_bits", static_cast<int64_t>(FloatBits(y)));
    out.Int("dx_bits", static_cast<int64_t>(FloatBits(dx)));
    out.Int("dy_bits", static_cast<int64_t>(FloatBits(dy)));
}

void RunFriction(Cursor& cur, Oracle::Dump& out)
{
    float accel[3] = {}, friction[3] = {};
    for (int i = 0; i < 3; i++)
    {
        if (!cur.ReadF32(accel[i]))
        {
            return;
        }
    }
    for (int i = 0; i < 3; i++)
    {
        if (!cur.ReadF32(friction[i]))
        {
            return;
        }
    }
    float res[3] = {accel[0] + friction[0], accel[1] + friction[1], accel[2] + friction[2]};
    if (res[0] * accel[0] < 0)
    {
        res[0] = 0;
    }
    if (res[1] * accel[1] < 0)
    {
        res[1] = 0;
    }
    if (res[2] * accel[2] < 0)
    {
        res[2] = 0;
    }
    out.Int("rx_bits", static_cast<int64_t>(FloatBits(res[0])));
    out.Int("ry_bits", static_cast<int64_t>(FloatBits(res[1])));
    out.Int("rz_bits", static_cast<int64_t>(FloatBits(res[2])));
}

void RunAnimPhase(Cursor& cur, Oracle::Dump& out)
{
    float phase = 0.0f, deltaT = 0.0f, animSpeed = 0.0f;
    if (!cur.ReadF32(phase) || !cur.ReadF32(deltaT) || !cur.ReadF32(animSpeed))
    {
        return;
    }
    // Guard against huge/non-finite inputs spinning in the `while phase >= 1.0f` loop.
    const float next = phase + deltaT * animSpeed;
    if (!std::isfinite(next) || next > 50.0f || next < -1.0e6f)
    {
        return;
    }
    phase += deltaT * animSpeed;
    while (phase >= 1.0f)
    {
        phase -= 1.0f;
    }
    out.Int("phase_bits", static_cast<int64_t>(FloatBits(phase)));
}
} // namespace

ORACLE_OP(world_r6)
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
            RunBump(cur, out);
            break;
        case 1:
            RunSurfaceY(cur, out);
            break;
        case 2:
            RunFriction(cur, out);
            break;
        case 3:
            RunAnimPhase(cur, out);
            break;
    }
}
