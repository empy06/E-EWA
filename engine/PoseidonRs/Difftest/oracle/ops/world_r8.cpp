#include "Oracle.hpp"

#include <Poseidon/Foundation/Math/Math3D.hpp>

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>

using Poseidon::Vector3;
using Poseidon::VZero;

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
} // namespace

ORACLE_OP(world_r8)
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
            uint8_t n = 0;
            if (!cur.ReadU8(n))
            {
                return;
            }
            std::vector<Vector3> pts;
            pts.reserve(n);
            for (uint8_t i = 0; i < n; i++)
            {
                Vector3 v;
                if (!cur.ReadVec3(v))
                {
                    return;
                }
                pts.push_back(v);
            }
            Vector3 center = VZero;
            if (n > 0)
            {
                for (uint8_t i = 0; i < n; i++)
                {
                    center += pts[i];
                }
                center *= 1.0 / static_cast<int>(n);
            }
            PushF32Hex(out, "cx", center.X());
            PushF32Hex(out, "cy", center.Y());
            PushF32Hex(out, "cz", center.Z());
            break;
        }
        case 1:
        {
            uint8_t n = 0;
            if (!cur.ReadU8(n))
            {
                return;
            }
            std::vector<Vector3> pts;
            pts.reserve(n);
            for (uint8_t i = 0; i < n; i++)
            {
                Vector3 v;
                if (!cur.ReadVec3(v))
                {
                    return;
                }
                pts.push_back(v);
            }
            Vector3 pos;
            if (!cur.ReadVec3(pos))
            {
                return;
            }
            float dist2Min = 1e10;
            for (uint8_t i = 0; i < n; i++)
            {
                float dist2 = (pts[i] - pos).SquareSizeXZ();
                if (dist2 < dist2Min)
                {
                    dist2Min = dist2;
                }
            }
            PushF32Hex(out, "dist2", dist2Min);
            break;
        }
        case 2:
        {
            Vector3 from, to;
            if (!cur.ReadVec3(from) || !cur.ReadVec3(to))
            {
                return;
            }
            float cost = (to - from).Size();
            float heur = (to - from).Size() * 0.5;
            PushF32Hex(out, "cost", cost);
            PushF32Hex(out, "heur", heur);
            break;
        }
        case 3:
        {
            uint8_t n = 0;
            if (!cur.ReadU8(n))
            {
                return;
            }
            std::vector<float> probs;
            probs.reserve(n);
            for (uint8_t i = 0; i < n; i++)
            {
                float p = 0.0f;
                if (!cur.ReadF32(p))
                {
                    return;
                }
                probs.push_back(p);
            }
            float probab = 0.0f;
            if (!cur.ReadF32(probab))
            {
                return;
            }
            int32_t idx = -1;
            if (n > 0)
            {
                int i;
                for (i = 0; i < static_cast<int>(n) - 1; i++)
                {
                    probab -= probs[i];
                    if (probab <= 0)
                    {
                        idx = i;
                        break;
                    }
                }
                if (idx < 0)
                {
                    idx = i;
                }
            }
            out.Int("idx", idx);
            break;
        }
    }
}
