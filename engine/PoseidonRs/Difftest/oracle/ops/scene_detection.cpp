#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Foundation/Math/MathDefs.hpp>
#include <Poseidon/Foundation/Math/MathOpt.hpp>
#include <Poseidon/Foundation/Time/Time.hpp>
#include <Poseidon/World/Scene/AlphaSortOrder.hpp>
#include <Poseidon/World/Scene/Object2DMapping.hpp>
#include <Poseidon/World/Scene/SurfaceDrawOrder.hpp>

#include <cmath>
#include <cstdint>
#include <cstring>
#include <utility>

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

    bool ReadBool(bool& out)
    {
        uint8_t b = 0;
        if (!ReadU8(b))
        {
            return false;
        }
        out = (b & 1) != 0;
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
        uint64_t v = 0;
        std::memcpy(&v, _data + _pos, 8);
        _pos += 8;
        out = v;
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

static constexpr float kValidTime = 5.0f;
} // namespace

ORACLE_OP(scene_detection)
{
    Cursor cur(in.data.data(), in.data.size());
    int32_t step = 0;
    uint8_t op = 0;

    while (cur.ReadU8(op) && step < 128)
    {
        const std::string key = "op" + std::to_string(step++);
        switch (op % 12)
        {
            case 0:
            {
                float cz = 0.0f, r = 0.0f;
                if (!cur.ReadF32(cz) || !cur.ReadF32(r))
                    return;
                out.Float(key, AlphaSort::AlphaObjectDepth(cz, r));
                break;
            }
            case 1:
            {
                float za = 0.0f, zb = 0.0f;
                if (!cur.ReadF32(za) || !cur.ReadF32(zb))
                    return;
                out.Int(key, AlphaSort::CompareAlphaDepth(za, zb));
                break;
            }
            case 2:
            {
                bool isDecal = false;
                if (!cur.ReadBool(isDecal))
                    return;
                out.Int(key, SurfaceDraw::SurfacePassOrder(isDecal));
                break;
            }
            case 3:
            {
                int32_t pa = 0, pb = 0;
                uint64_t sa = 0, sb = 0;
                float da = 0.0f, db = 0.0f;
                if (!cur.ReadI32(pa) || !cur.ReadU64(sa) || !cur.ReadF32(da) || !cur.ReadI32(pb) || !cur.ReadU64(sb) ||
                    !cur.ReadF32(db))
                    return;
                SurfaceDraw::SurfaceDrawKey a = {pa, reinterpret_cast<const void*>(static_cast<uintptr_t>(sa)), da};
                SurfaceDraw::SurfaceDrawKey b = {pb, reinterpret_cast<const void*>(static_cast<uintptr_t>(sb)), db};
                out.Int(key, SurfaceDraw::CompareSurfaceDraw(a, b));
                break;
            }
            case 4:
            {
                Vector3 pos[4];
                for (int i = 0; i < 4; ++i)
                {
                    if (!cur.ReadVec3(pos[i]))
                        return;
                }
                const int verts[4] = {0, 1, 2, 3};
                Object2DQuadCorners c = SelectObject2DQuadCorners(pos, verts);
                out.Int(key + ".bl", c.bottomLeft);
                out.Int(key + ".br", c.bottomRight);
                out.Int(key + ".tl", c.topLeft);
                out.Int(key + ".tr", c.topRight);
                break;
            }
            case 5:
            {
                float val = 0.0f, minV = 0.0f, invR = 0.0f, full = 0.0f;
                if (!cur.ReadF32(val) || !cur.ReadF32(minV) || !cur.ReadF32(invR) || !cur.ReadF32(full))
                    return;
                float coef = (val - minV) * invR;
                saturate(coef, 0, 1);
                float angle = coef * full;
                out.Float(key, angle);
                break;
            }
            case 6:
            {
                float timeOfDay = 0.0f;
                bool reversed = false;
                if (!cur.ReadF32(timeOfDay) || !cur.ReadBool(reversed))
                    return;
                if (timeOfDay >= 1.0)
                {
                    timeOfDay--;
                }
                float hour = 4.0 * H_PI * timeOfDay;
                if (reversed)
                {
                    hour = -hour;
                }
                timeOfDay = fmod(24.0 * timeOfDay, 1.0);
                float minute = 2.0 * H_PI * timeOfDay;
                if (reversed)
                {
                    minute = -minute;
                }
                const float arr[2] = {hour, minute};
                out.Floats(key, arr, 2);
                break;
            }
            case 7:
            {
                float a = 0.0f, b = 0.0f, angle = 0.0f;
                bool rectangular = false;
                if (!cur.ReadF32(a) || !cur.ReadF32(b) || !cur.ReadF32(angle) || !cur.ReadBool(rectangular))
                    return;
                float radAngle = HDegree(angle);
                if (a < b)
                {
                    std::swap(a, b);
                    radAngle += 0.5 * H_PI;
                }
                float e = std::sqrt(Square(a) - Square(b));
                float sinAngle = std::sin(radAngle);
                float cosAngle = std::cos(radAngle);
                const float arr[5] = {a, b, e, sinAngle, cosAngle};
                out.Floats(key, arr, 5);
                out.Int(key + ".rect", rectangular ? 1 : 0);
                break;
            }
            case 8:
            {
                Vector3 origin, pos, f1, f2;
                float a = 0.0f;
                bool rectangular = false;
                if (!cur.ReadVec3(origin) || !cur.ReadF32(a) || !cur.ReadBool(rectangular) || !cur.ReadVec3(pos) ||
                    !cur.ReadVec3(f1) || !cur.ReadVec3(f2))
                    return;
                bool inside = false;
                if (rectangular)
                {
                    Vector3 e = f1 - origin;
                    Vector3 p = pos - origin;
                    float t = (e * p) / e.SquareSize();
                    if (!(t < -1.0 || t > 1.0))
                    {
                        e = f2 - origin;
                        t = (e * p) / e.SquareSize();
                        inside = t >= -1.0 && t <= 1.0;
                    }
                }
                else
                {
                    float p = (pos - f1).SizeXZ() + (pos - f2).SizeXZ();
                    inside = p <= 2.0 * a;
                }
                out.Int(key, inside ? 1 : 0);
                break;
            }
            case 9:
            {
                int32_t nowMs = 0, thenMs = 0;
                float spot = 0.0f;
                if (!cur.ReadI32(nowMs) || !cur.ReadI32(thenMs) || !cur.ReadF32(spot))
                    return;
                Time now(nowMs), then(thenMs);
                float old = now - then - kValidTime - 1;
                float ret = spot;
                if (!(old < 0))
                {
                    ret = spot - old * (1.0f / 30);
                    saturate(ret, 0, 4);
                }
                out.Float(key, ret);
                break;
            }
            case 10:
            {
                int32_t nowMs = 0, thenMs = 0;
                float acc = 0.0f;
                if (!cur.ReadI32(nowMs) || !cur.ReadI32(thenMs) || !cur.ReadF32(acc))
                    return;
                Time now(nowMs), then(thenMs);
                float fade = 1 - (now - then - kValidTime - 1) * (1.0f / 240);
                saturate(fade, 0, 1);
                out.Float(key, acc * fade);
                break;
            }
            case 11:
            {
                Vector3 posError;
                float error = 0.0f;
                if (!cur.ReadVec3(posError) || !cur.ReadF32(error))
                    return;
                if (posError.SquareSize() > Square(error))
                {
                    posError = posError.Normalized() * error * 0.999f;
                }
                const float arr[3] = {posError.X(), posError.Y(), posError.Z()};
                out.Floats(key, arr, 3);
                break;
            }
        }
    }
}
