#include "Oracle.hpp"

#include <Poseidon/AI/Path/PathPlanner.hpp>
#include <Poseidon/AI/Path/PathSteer.hpp>
#include <Poseidon/Foundation/Common/FltOpts.hpp>

#include <cstdint>
#include <cstring>

using namespace Poseidon;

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
        float v = 0.0f;
        std::memcpy(&v, &bits, 4);
        if (!((v - v) == 0.0f))
        {
            v = 0.0f;
        }
        out = v;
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

int FindNearestRef(const Path& path, Vector3Par pos)
{
    int minI = -1;
    float minDist2 = 1e10;
    for (int i = 0; i < path.Size(); i++)
    {
        float dist2 = path.Get(i)._pos.Distance2(pos);
        if (minDist2 > dist2)
        {
            minDist2 = dist2;
            minI = i;
        }
    }
    return minI;
}

float DistanceRef(const Path& path, int index, Vector3Par pos)
{
    const OperInfoResult& curr = path.Get(index);
    const OperInfoResult& next = path.Get(index + 1);
    Vector3 b = curr._pos;
    Vector3 e = next._pos - curr._pos;
    Vector3 p = pos - curr._pos;
    float t = (e * p) / e.SquareSize();
    saturate(t, 0, 1);
    Vector3 nearest = b + t * e;
    return nearest.Distance2(pos);
}

int FindNextRef(const Path& path, Vector3Par pos)
{
    int index = 0;
    float minDist = 1e10;
    for (int i = 0; i < path.Size() - 1; i++)
    {
        float dist = DistanceRef(path, i, pos);
        if (minDist >= dist)
        {
            minDist = dist;
            index = i;
        }
    }
    return index + 1;
}

bool InHouseAtCostRef(const Path& path, const bool* inHouse, float cost)
{
    int size = path.Size();
    if (size <= 0)
    {
        return false;
    }
    int next;
    for (next = 1; next < size; next++)
    {
        if (path.Get(next)._cost >= cost)
        {
            break;
        }
    }
    if (next >= size)
    {
        return inHouse[size - 1];
    }
    return inHouse[next - 1] && inHouse[next];
}

void DumpVec3(Oracle::Dump& out, const char* key, Vector3Par v)
{
    const float arr[3] = {v.X(), v.Y(), v.Z()};
    out.Floats(key, arr, 3);
}

void RunPath(Cursor& cur, Oracle::Dump& out)
{
    int32_t count = 0;
    if (!cur.ReadI32(count) || count < 1 || count > 32)
    {
        return;
    }
    Path path;
    bool inHouseFlags[32] = {};
    for (int32_t i = 0; i < count; i++)
    {
        Vector3 p;
        float cost = 0.0f;
        uint8_t inHouse = 0;
        if (!cur.ReadVec3(p) || !cur.ReadF32(cost) || !cur.ReadU8(inHouse))
        {
            return;
        }
        inHouseFlags[i] = inHouse != 0;
        OperInfoResult info;
        info._pos = p;
        info._cost = cost;
        info._house = nullptr;
        info._index = i;
        path.Add(info);
    }
    Vector3 pos;
    float cost = 0.0f;
    if (!cur.ReadVec3(pos) || !cur.ReadF32(cost))
    {
        return;
    }

    out.Int("find_nearest", FindNearestRef(path, pos));
    out.Int("find_next", FindNextRef(path, pos));
    if (path.Size() >= 2)
    {
        out.Float("dist0", DistanceRef(path, 0, pos));
    }
    out.Float("cost_at_pos", path.CostAtPos(pos));
    DumpVec3(out, "nearest_pos", path.NearestPos(pos));
    DumpVec3(out, "pos_at_cost", path.PosAtCost(cost));
    out.Int("in_house", InHouseAtCostRef(path, inHouseFlags, cost) ? 1 : 0);
    DumpVec3(out, "pos_at_cost_pt", path.PosAtCost(cost, pos));
    out.Float("speed_at_cost", path.SpeedAtCost(cost));
}

void RunScore(Cursor& cur, Oracle::Dump& out)
{
    float score = 0.0f;
    float minScore = 0.0f;
    float avgScore = 0.0f;
    float maxScore = 0.0f;
    if (!cur.ReadF32(score) || !cur.ReadF32(minScore) || !cur.ReadF32(avgScore) || !cur.ReadF32(maxScore))
    {
        return;
    }
    int points = 0;
    if (score >= avgScore)
    {
        points = toInt(4 * (score - avgScore) / (maxScore - avgScore));
        saturateMin(points, 4);
    }
    else
    {
        points = toInt(3 * (score - avgScore) / (avgScore - minScore));
        saturateMax(points, -3);
    }
    out.Int("points", points);
}
} // namespace

ORACLE_OP(ai_leaf)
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
            RunPath(cur, out);
            break;
        case 1:
            RunScore(cur, out);
            break;
    }
}
