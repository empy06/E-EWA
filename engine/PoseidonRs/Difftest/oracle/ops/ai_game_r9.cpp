#include "Oracle.hpp"

#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Foundation/Math/MathDefs.hpp>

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

    bool ReadU64(uint64_t& out)
    {
        if (_pos + 8 > _size)
        {
            return false;
        }
        std::memcpy(&out, _data + _pos, 8);
        _pos += 8;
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

float RefRankToSkill(int32_t rank)
{
    const float MinAbility = 0.2; // RankPrivate
    const float MinRank = 0;
    const float MaxAbility = 1;
    const float MaxRank = 6; // RankColonel
    float factor = (MaxAbility - MinAbility) / (MaxRank - MinRank);
    return (rank - MinRank) * factor + MinAbility;
}

void RefRotateArcadeXz(float px, float pz, float angleDeg, float cx, float cz, float alpha, float& outX, float& outZ,
                       float& outAngle)
{
    outAngle = angleDeg + (180.0 / H_PI) * alpha;
    Vector3 center(cx, 0.0F, cz);
    Vector3 position(px, 0.0F, pz);
    Vector3 dir = position - center;
    Matrix3 rot(MRotationY, -alpha);
    dir = rot * dir;
    position = center + dir;
    outX = position[0];
    outZ = position[2];
}

struct RefDoor
{
    uint64_t house;
    int32_t x;
    int32_t z;
};

struct RefAsoField
{
    int32_t x;
    int32_t z;
    int32_t dir;
    bool isDoor;
};

const int32_t kDirections20[20][3] = {{0, -1, 0},  {-1, -2, 1}, {-1, -1, 2}, {-2, -1, 3}, {-1, 0, 4},
                                      {-2, 1, 5},  {-1, 1, 6},  {-1, 2, 7},  {0, 1, 8},   {1, 2, 9},
                                      {1, 1, 10},  {2, 1, 11},  {1, 0, 12},  {2, -1, 13}, {1, -1, 14},
                                      {1, -2, 15}, {0, -2, 0},  {-2, 0, 4},  {0, 2, 8},   {2, 0, 12}};

class RefAsoIterator
{
  public:
    RefAsoIterator(int32_t x, int32_t z, const std::vector<RefDoor>* doors)
        : _x(x), _z(z), _index(0), _doorFrom(0), _doorTo(-1), _doors(doors)
    {
        if (_doors)
        {
            _index = -1;
            ++(*this);
        }
        else
        {
            _index = 0;
        }
    }

    explicit operator bool() const { return _index < 8; }

    void operator++()
    {
        if (_index >= 0)
        {
            _index++;
        }
        else
        {
            int32_t size = static_cast<int32_t>(_doors->size());
            while (_doorFrom < size)
            {
                const RefDoor& doorFrom = (*_doors)[static_cast<size_t>(_doorFrom)];
                if (!doorFrom.house || doorFrom.x != _x || doorFrom.z != _z)
                {
                    _doorFrom++;
                    continue;
                }
                while (++_doorTo < size)
                {
                    if (_doorTo == _doorFrom)
                    {
                        continue;
                    }
                    const RefDoor& doorTo = (*_doors)[static_cast<size_t>(_doorTo)];
                    if (doorTo.house == doorFrom.house)
                    {
                        return;
                    }
                }
                _doorFrom++;
                _doorTo = -1;
            }
            _index = 0;
        }
    }

    RefAsoField Current() const
    {
        if (_index >= 0)
        {
            return RefAsoField{_x + kDirections20[2 * _index][0], _z + kDirections20[2 * _index][1],
                               kDirections20[2 * _index][2], false};
        }
        const RefDoor& doorTo = (*_doors)[static_cast<size_t>(_doorTo)];
        return RefAsoField{doorTo.x, doorTo.z, 0xee, true};
    }

  private:
    int32_t _x;
    int32_t _z;
    int32_t _index;
    int32_t _doorFrom;
    int32_t _doorTo;
    const std::vector<RefDoor>* _doors;
};
} // namespace

ORACLE_OP(ai_game_r9)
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
                int32_t rank = 0;
                if (!cur.ReadI32(rank))
                {
                    return;
                }
                out.Text("s" + std::to_string(i), HexF32(RefRankToSkill(rank)));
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
                float px = 0, pz = 0, ang = 0, cx = 0, cz = 0, alpha = 0;
                if (!cur.ReadF32(px) || !cur.ReadF32(pz) || !cur.ReadF32(ang) || !cur.ReadF32(cx) || !cur.ReadF32(cz) ||
                    !cur.ReadF32(alpha))
                {
                    return;
                }
                float ox = 0, oz = 0, oa = 0;
                RefRotateArcadeXz(px, pz, ang, cx, cz, alpha, ox, oz, oa);
                std::string prefix = "r" + std::to_string(i);
                out.Text(prefix + ".x", HexF32(ox));
                out.Text(prefix + ".z", HexF32(oz));
                out.Text(prefix + ".a", HexF32(oa));
            }
            break;
        }
        case 2:
        {
            int32_t nc = 0;
            if (!cur.ReadI32(nc) || nc < 0 || nc > 16)
            {
                return;
            }
            for (int32_t c = 0; c < nc; c++)
            {
                int32_t x = 0, z = 0, nd = 0;
                uint8_t hm = 0;
                if (!cur.ReadI32(x) || !cur.ReadI32(z) || !cur.ReadU8(hm) || !cur.ReadI32(nd) || nd < 0 || nd > 64)
                {
                    return;
                }
                std::vector<RefDoor> doors(static_cast<size_t>(nd));
                for (int32_t i = 0; i < nd; i++)
                {
                    if (!cur.ReadU64(doors[static_cast<size_t>(i)].house) ||
                        !cur.ReadI32(doors[static_cast<size_t>(i)].x) || !cur.ReadI32(doors[static_cast<size_t>(i)].z))
                    {
                        return;
                    }
                }
                RefAsoIterator it(x, z, hm != 0 ? &doors : nullptr);
                int32_t idx = 0;
                while (it)
                {
                    RefAsoField f = it.Current();
                    std::string p = "c" + std::to_string(c) + ".i" + std::to_string(idx);
                    out.Int(p + ".x", f.x);
                    out.Int(p + ".z", f.z);
                    out.Int(p + ".d", f.dir);
                    out.Int(p + ".o", f.isDoor ? 1 : 0);
                    ++it;
                    idx++;
                }
                out.Int("c" + std::to_string(c) + ".n", idx);
            }
            break;
        }
        default:
            break;
    }
}
