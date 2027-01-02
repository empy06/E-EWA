#include "Oracle.hpp"

#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Foundation/Math/MathDefs.hpp>
#include <Poseidon/Foundation/Math/MathOpt.hpp>

#include <cfloat>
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

    bool ReadVec3(Vector3& out)
    {
        float x = 0, y = 0, z = 0;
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

float RefHeuristic(float dx, float dz)
{
    dx = fabs(dx);
    dz = fabs(dz);
    float minD = (dx + dz - fabs(dx - dz)) * 0.5;
    float maxD = (dx + dz + fabs(dx - dz)) * 0.5;
    return ((maxD - minD) + H_SQRT2 * minD);
}

float RefSegmentDist2(Vector3Par beg, Vector3Par end, Vector3Par pos)
{
    Vector3 e = end - beg;
    Vector3 p = pos - beg;
    float tNext = (e * p) / e.SquareSizeXZ();
    saturate(tNext, 0, 1);
    Vector3 nearest = beg + tNext * e;
    float dist2Next = (nearest - pos).SquareSizeXZ();
    return dist2Next;
}

int32_t RefFindBestIndex(const std::vector<Vector3>& positions, Vector3Par pos)
{
    int n = static_cast<int>(positions.size());
    if (n == 0)
    {
        return -1;
    }

    int planIndex = -1;
    float dist2Min = FLT_MAX;
    for (int i = 0; i < n - 1; i++)
    {
        float dist2 = RefSegmentDist2(positions[static_cast<size_t>(i)], positions[static_cast<size_t>(i + 1)], pos);
        if (dist2 < dist2Min)
        {
            dist2Min = dist2;
            planIndex = i;
        }
    }
    planIndex += 2;
    saturate(planIndex, 0, n - 1);
    return planIndex;
}

int32_t RefAsoTurnDirDelta(int32_t dirFrom, int32_t dirTo)
{
    int dirD = dirTo - dirFrom;
    if (dirD >= 8)
    {
        dirD -= 16;
    }
    else if (dirD < -8)
    {
        dirD += 16;
    }
    return dirD;
}

float RefAsoStepCost(int32_t dx, int32_t dz, float cFrom, float cTo, float cMid1, float cMid2, float turnCost)
{
    const float H_SQRT5 = 2.2360679775;
    const float H_SQRT5_4 = 0.25 * H_SQRT5;
    const float H_SQRT2_2 = 0.5 * H_SQRT2;

    float result = cFrom + cTo;
    switch (dx)
    {
        case -2:
            switch (dz)
            {
                case -1:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
                case 0:
                    result *= 0.5;
                    result += cMid1;
                    break;
                case 1:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
            }
            break;
        case -1:
            switch (dz)
            {
                case -2:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
                case -1:
                    result *= H_SQRT2_2;
                    break;
                case 0:
                    result *= 0.5;
                    break;
                case 1:
                    result *= H_SQRT2_2;
                    break;
                case 2:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
            }
            break;
        case 0:
            switch (dz)
            {
                case -2:
                    result *= 0.5;
                    result += cMid1;
                    break;
                case -1:
                    result *= 0.5;
                    break;
                case 1:
                    result *= 0.5;
                    break;
                case 2:
                    result *= 0.5;
                    result += cMid1;
                    break;
            }
            break;
        case 1:
            switch (dz)
            {
                case -2:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
                case -1:
                    result *= H_SQRT2_2;
                    break;
                case 0:
                    result *= 0.5;
                    break;
                case 1:
                    result *= H_SQRT2_2;
                    break;
                case 2:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
            }
            break;
        case 2:
            switch (dz)
            {
                case -1:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
                case 0:
                    result *= 0.5;
                    result += cMid1;
                    break;
                case 1:
                    result += cMid1;
                    result += cMid2;
                    result *= H_SQRT5_4;
                    break;
            }
            break;
    }
    if (turnCost != 0.0F)
    {
        result += turnCost;
    }
    return result;
}

float RefAsoDoorStepCost(int32_t dx, int32_t dz, float coef, float operItemGrid, float minCost)
{
    return coef * operItemGrid * sqrt(Square(dx) + Square(dz)) * minCost;
}
} // namespace

ORACLE_OP(ai_game_r8)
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
            for (int32_t i = 0; i < n; i++)
            {
                float dx = 0, dz = 0;
                if (!cur.ReadF32(dx) || !cur.ReadF32(dz))
                {
                    return;
                }
                out.Text("h" + std::to_string(i), HexF32(RefHeuristic(dx, dz)));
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
            for (int32_t i = 0; i < n; i++)
            {
                Vector3 beg, end, pos;
                if (!cur.ReadVec3(beg) || !cur.ReadVec3(end) || !cur.ReadVec3(pos))
                {
                    return;
                }
                out.Text("d" + std::to_string(i), HexF32(RefSegmentDist2(beg, end, pos)));
            }
            break;
        }
        case 2:
        {
            int32_t np = 0;
            if (!cur.ReadI32(np) || np < 0 || np > 16)
            {
                return;
            }
            for (int32_t p = 0; p < np; p++)
            {
                int32_t len = 0;
                if (!cur.ReadI32(len) || len < 0 || len > 64)
                {
                    return;
                }
                std::vector<Vector3> positions(static_cast<size_t>(len));
                for (int32_t i = 0; i < len; i++)
                {
                    if (!cur.ReadVec3(positions[static_cast<size_t>(i)]))
                    {
                        return;
                    }
                }
                int32_t nq = 0;
                if (!cur.ReadI32(nq) || nq < 0 || nq > 32)
                {
                    return;
                }
                for (int32_t q = 0; q < nq; q++)
                {
                    Vector3 pos;
                    if (!cur.ReadVec3(pos))
                    {
                        return;
                    }
                    out.Int("p" + std::to_string(p) + ".q" + std::to_string(q), RefFindBestIndex(positions, pos));
                }
            }
            break;
        }
        case 3:
        {
            int32_t nd = 0;
            if (!cur.ReadI32(nd) || nd < 0 || nd > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nd; i++)
            {
                int32_t df = 0, dt = 0;
                if (!cur.ReadI32(df) || !cur.ReadI32(dt))
                {
                    return;
                }
                out.Int("td" + std::to_string(i), RefAsoTurnDirDelta(df, dt));
            }
            int32_t ns = 0;
            if (!cur.ReadI32(ns) || ns < 0 || ns > 64)
            {
                return;
            }
            for (int32_t i = 0; i < ns; i++)
            {
                int32_t dx = 0, dz = 0;
                float cf = 0, ct = 0, m1 = 0, m2 = 0, tc = 0;
                if (!cur.ReadI32(dx) || !cur.ReadI32(dz) || !cur.ReadF32(cf) || !cur.ReadF32(ct) || !cur.ReadF32(m1) ||
                    !cur.ReadF32(m2) || !cur.ReadF32(tc))
                {
                    return;
                }
                out.Text("sc" + std::to_string(i), HexF32(RefAsoStepCost(dx, dz, cf, ct, m1, m2, tc)));
            }
            break;
        }
        case 4:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 64)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                int32_t dx = 0, dz = 0;
                float coef = 0, grid = 0, minCost = 0;
                if (!cur.ReadI32(dx) || !cur.ReadI32(dz) || !cur.ReadF32(coef) || !cur.ReadF32(grid) ||
                    !cur.ReadF32(minCost))
                {
                    return;
                }
                out.Text("dc" + std::to_string(i), HexF32(RefAsoDoorStepCost(dx, dz, coef, grid, minCost)));
            }
            break;
        }
        default:
            break;
    }
}
