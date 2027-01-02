#include "Oracle.hpp"

#include <Poseidon/AI/AI.hpp>
#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/MathDefs.hpp>
#include <Poseidon/Game/Mission/MissionInfo.hpp>
#include <Poseidon/Game/TitEffects.hpp>

#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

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

    bool ReadI16(int16_t& out)
    {
        if (_pos + 2 > _size)
        {
            return false;
        }
        uint16_t v = 0;
        std::memcpy(&v, _data + _pos, 2);
        _pos += 2;
        out = static_cast<int16_t>(v);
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

    const char* ReadBytes(size_t len)
    {
        if (_pos + len > _size)
        {
            return nullptr;
        }
        const char* p = _data + _pos;
        _pos += len;
        return p;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

// Verbatim copies of TU-local definitions in OperMap.cpp and TitEffects.cpp.
inline float RefOperHeuristic(float dx, float dz)
{
    dx = fabs(dx);
    dz = fabs(dz);
    float sum = dx + dz;
    float adif = fabs(dx - dz);
    float minD2 = (sum - adif);
    float maxD2 = (sum + adif);
    return (maxD2 - minD2) * 0.5 + (H_SQRT2 * 0.5) * minD2;
}

float RefAsoHeuristic(int xs, int zs, int dir, int xe, int ze, float coef, float turnCost1)
{
    if (xs == xe && zs == ze)
    {
        return 0;
    }
    int dx = abs(xs - xe);
    int dz = abs(zs - ze);
    float dif = fabs(dx - dz);
    float result = coef * (dif + (0.5f * H_SQRT2) * (dx + dz - dif));

    if (dir != 0xee)
    {
        int dirD = AI::CalcDirection(Vector3(xe - xs, 0, ze - zs)) - dir;
        if (dirD >= 8)
        {
            dirD -= 16;
        }
        else if (dirD < -8)
        {
            dirD += 16;
        }
        if (dirD != 0)
        {
            result += turnCost1 * abs(dirD);
        }
    }
    return result;
}

struct RefTitleEffectTimed
{
    float _speed = 1;
    float _timeToLive = 0;
    float _fadeInTime = 0;
    float _fadeInTotal = 0;
    float _fadeOutTime = 0;
    float _fadeOutTotal = 0;
    float _alpha = 0;

    void SetTimes(float fadeIn, float live, float fadeOut)
    {
        _fadeInTime = _fadeInTotal = fadeIn;
        _fadeOutTime = _fadeOutTotal = fadeOut;
        _timeToLive = live;
        _alpha = 0;
    }

    bool IsTerminated() const
    {
        if (_fadeInTime > 0)
        {
            return false;
        }
        if (_timeToLive > 0)
        {
            return false;
        }
        if (_fadeOutTime > 0)
        {
            return false;
        }
        return true;
    }

    void Terminate() { _timeToLive = 0; }

    void Prolong(float time)
    {
        if (_timeToLive > time)
        {
            return;
        }
        if (_fadeOutTime >= _fadeOutTotal)
        {
            _timeToLive = time;
        }
        else if (_fadeOutTime < time)
        {
            _fadeOutTime = time;
            saturateMax(_alpha, 0.2);
            _fadeOutTotal = _fadeOutTime / _alpha;
        }
    }

    void Simulate(float deltaT)
    {
        deltaT /= _speed;
        if (_fadeInTime > 0)
        {
            _fadeInTime -= deltaT;
            _alpha = 1 - _fadeInTime / _fadeInTotal;
        }
        else if (_timeToLive > 0)
        {
            _timeToLive -= deltaT;
            _alpha = 1;
        }
        else
        {
            _fadeOutTime -= deltaT;
            _alpha = _fadeOutTime / _fadeOutTotal;
        }
        saturate(_alpha, 0, 1);
    }
};
} // namespace

ORACLE_OP(game_leaf)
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
            if (!cur.ReadI32(n) || n < 0 || n > 128)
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
                out.Float("h" + std::to_string(i), RefOperHeuristic(dx, dz));
            }
            break;
        }
        case 1:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 128)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                float x = 0, y = 0, z = 0;
                if (!cur.ReadF32(x) || !cur.ReadF32(y) || !cur.ReadF32(z))
                {
                    return;
                }
                out.Int("d" + std::to_string(i), AI::CalcDirection(Vector3(x, y, z)));
            }
            break;
        }
        case 2:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 128)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                int16_t xs = 0, zs = 0, xe = 0, ze = 0;
                uint8_t dir = 0;
                float coef = 0, turnCost = 0;
                if (!cur.ReadI16(xs) || !cur.ReadI16(zs) || !cur.ReadU8(dir) || !cur.ReadI16(xe) || !cur.ReadI16(ze) ||
                    !cur.ReadF32(coef) || !cur.ReadF32(turnCost))
                {
                    return;
                }
                out.Float("a" + std::to_string(i), RefAsoHeuristic(xs, zs, dir, xe, ze, coef, turnCost));
            }
            break;
        }
        case 3:
        {
            float speed = 0, fadeIn = 0, live = 0, fadeOut = 0;
            int32_t steps = 0;
            if (!cur.ReadF32(speed) || !cur.ReadF32(fadeIn) || !cur.ReadF32(live) || !cur.ReadF32(fadeOut) ||
                !cur.ReadI32(steps))
            {
                return;
            }
            if (speed <= 0.0f || steps < 0 || steps > 64)
            {
                return;
            }
            RefTitleEffectTimed eff;
            eff._speed = speed;
            eff.SetTimes(fadeIn, live, fadeOut);
            for (int32_t i = 0; i < steps; i++)
            {
                uint8_t op = 0;
                float val = 0;
                if (!cur.ReadU8(op) || !cur.ReadF32(val))
                {
                    return;
                }
                switch (op % 3)
                {
                    case 0:
                        eff.Simulate(val < 0.0f ? 0.0f : val);
                        break;
                    case 1:
                        eff.Prolong(val);
                        break;
                    case 2:
                        eff.Terminate();
                        break;
                }
                const std::string k = "t" + std::to_string(i);
                out.Float(k + ".alpha", eff._alpha);
                out.Int(k + ".term", eff.IsTerminated() ? 1 : 0);
            }
            break;
        }
        case 4:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 128)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                int32_t w = 0, h = 0;
                if (!cur.ReadI32(w) || !cur.ReadI32(h))
                {
                    return;
                }
                const TitleShadowOffset off = SubtitleShadowOffset(w, h);
                const float arr[2] = {off.x, off.y};
                out.Floats("s" + std::to_string(i), arr, 2);
            }
            break;
        }
        case 5:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 32)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                int32_t len = 0;
                if (!cur.ReadI32(len) || len < 0 || len > 256)
                {
                    return;
                }
                const char* p = cur.ReadBytes(static_cast<size_t>(len));
                if (!p)
                {
                    return;
                }
                std::string buf(p, static_cast<size_t>(len));
                AutoArray<RString> lines;
                SplitTitleLines(RString(buf.c_str()), lines);
                out.Int("l" + std::to_string(i) + ".n", lines.Size());
                for (int j = 0; j < lines.Size(); j++)
                {
                    const char* s = lines[j];
                    out.Text("l" + std::to_string(i) + "." + std::to_string(j),
                             std::string_view(s, static_cast<size_t>(lines[j].GetLength())));
                }
            }
            break;
        }
        case 6:
        {
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 128)
            {
                return;
            }
            for (int32_t i = 0; i < n; i++)
            {
                uint8_t bits = 0;
                if (!cur.ReadU8(bits))
                {
                    return;
                }
                const bool hasLoose = (bits & 0x40) != 0;
                const bool hasEnd[6] = {
                    (bits & 0x01) != 0, (bits & 0x02) != 0, (bits & 0x04) != 0,
                    (bits & 0x08) != 0, (bits & 0x10) != 0, (bits & 0x20) != 0,
                };
                const std::vector<std::string> endings = MissionInfo::EndingsFromSensorFlags(hasLoose, hasEnd);
                uint8_t mask = 0;
                for (const std::string& e : endings)
                {
                    if (e.size() == 4 && e[3] >= '1' && e[3] <= '6')
                    {
                        mask |= static_cast<uint8_t>(1u << (e[3] - '1'));
                    }
                }
                out.Int("e" + std::to_string(i), mask);
            }
            break;
        }
    }
}
