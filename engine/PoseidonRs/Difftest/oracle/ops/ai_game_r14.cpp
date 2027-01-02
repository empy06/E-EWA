#include "Oracle.hpp"

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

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

std::string CanonF32Hex(float v)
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

struct ChangeEntry
{
    uint64_t idExact;
    uint64_t typeId;
    bool erase;
    bool enemy;
};

constexpr int32_t kTEast = 0;
constexpr int32_t kTWest = 1;
constexpr int32_t kTGuerrila = 2;
constexpr int32_t kTCivilian = 3;
constexpr int32_t kTSideUnknown = 4;
constexpr int32_t kTEnemy = 5;
constexpr int32_t kTFriendly = 6;
constexpr int32_t kTLogic = 7;

constexpr int32_t kLangCzech = 0x05;
constexpr int32_t kLangEnglish = 0x09;

constexpr int32_t kOITNormal = 0;
constexpr int32_t kOITWater = 4;
} // namespace

ORACLE_OP(ai_game_r14)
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
            int32_t qlen = 0;
            if (!cur.ReadI32(qlen) || qlen < 0 || qlen > 64)
            {
                return;
            }
            std::vector<ChangeEntry> queue(qlen);
            for (int32_t i = 0; i < qlen; i++)
            {
                uint8_t er = 0, en = 0;
                if (!cur.ReadU64(queue[i].idExact) || !cur.ReadU64(queue[i].typeId) || !cur.ReadU8(er) ||
                    !cur.ReadU8(en))
                {
                    return;
                }
                queue[i].erase = er != 0;
                queue[i].enemy = en != 0;
            }
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 64)
            {
                return;
            }
            for (int32_t c = 0; c < n; c++)
            {
                uint8_t er = 0, en = 0;
                uint64_t id = 0, ty = 0;
                if (!cur.ReadU8(er) || !cur.ReadU8(en) || !cur.ReadU64(id) || !cur.ReadU64(ty))
                {
                    return;
                }
                int32_t match = -1;
                if (er != 0 && id != 0)
                {
                    for (int32_t i = qlen - 1; i >= 0; i--)
                    {
                        if (queue[i].idExact == id)
                        {
                            if (!queue[i].erase && queue[i].enemy == (en != 0) && queue[i].typeId == ty)
                            {
                                match = i;
                            }
                            break;
                        }
                    }
                }
                out.Int("q" + std::to_string(c), match);
            }
            break;
        }
        case 1:
        {
            float friends[4] = {};
            for (int i = 0; i < 4; i++)
            {
                if (!cur.ReadF32(friends[i]))
                {
                    return;
                }
            }
            int32_t n = 0;
            if (!cur.ReadI32(n) || n < 0 || n > 64)
            {
                return;
            }
            for (int32_t c = 0; c < n; c++)
            {
                int32_t side = 0;
                if (!cur.ReadI32(side))
                {
                    return;
                }
                int32_t lang = kLangEnglish;
                switch (side)
                {
                    case kTWest:
                        lang = kLangEnglish;
                        break;
                    case kTEast:
                        lang = kLangCzech;
                        break;
                    case kTGuerrila:
                    case kTCivilian:
                    case kTLogic:
                    default:
                        lang = kLangEnglish;
                        break;
                }
                bool isFriendly = false;
                if (side == kTFriendly)
                {
                    isFriendly = true;
                }
                else if (side == kTEnemy || side < 0 || side >= kTSideUnknown)
                {
                    isFriendly = false;
                }
                else
                {
                    isFriendly = friends[side] >= 0.6;
                }
                bool isEnemy = false;
                if (side == kTFriendly)
                {
                    isEnemy = false;
                }
                else if (side == kTEnemy)
                {
                    isEnemy = true;
                }
                else if (side < 0 || side >= kTSideUnknown)
                {
                    isEnemy = false;
                }
                else
                {
                    isEnemy = friends[side] < 0.6;
                }
                std::string p = "s" + std::to_string(c);
                out.Int(p + ".lang", lang);
                out.Int(p + ".fr", isFriendly ? 1 : 0);
                out.Int(p + ".en", isEnemy ? 1 : 0);
            }
            break;
        }
        case 2:
        {
            int32_t nr = 0;
            if (!cur.ReadI32(nr) || nr < 0 || nr > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nr; i++)
            {
                int32_t xMin = 0, zMin = 0, xMax = 0, zMax = 0, landRange = 0;
                if (!cur.ReadI32(xMin) || !cur.ReadI32(zMin) || !cur.ReadI32(xMax) || !cur.ReadI32(zMax) ||
                    !cur.ReadI32(landRange))
                {
                    return;
                }
                std::string p = "r" + std::to_string(i);
                bool ok = landRange > 0 && xMin <= xMax && zMin <= zMax;
                if (ok)
                {
                    int32_t cxMin = xMin < 0 ? 0 : xMin;
                    int32_t cxMax = xMax > landRange - 1 ? landRange - 1 : xMax;
                    int32_t czMin = zMin < 0 ? 0 : zMin;
                    int32_t czMax = zMax > landRange - 1 ? landRange - 1 : zMax;
                    if (cxMin > cxMax || czMin > czMax)
                    {
                        ok = false;
                    }
                    else
                    {
                        out.Int(p + ".ok", 1);
                        out.Text(p + ".v", std::to_string(cxMin) + "," + std::to_string(czMin) + "," +
                                               std::to_string(cxMax) + "," + std::to_string(czMax));
                    }
                }
                if (!ok)
                {
                    out.Int(p + ".ok", 0);
                }
            }
            int32_t nc = 0;
            if (!cur.ReadI32(nc) || nc < 0 || nc > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nc; i++)
            {
                float ac = 0.0F, ah = 0.0F, bc = 0.0F, bh = 0.0F;
                if (!cur.ReadF32(ac) || !cur.ReadF32(ah) || !cur.ReadF32(bc) || !cur.ReadF32(bh))
                {
                    return;
                }
                std::string p = "c" + std::to_string(i);
                out.Int(p + ".lt", (ac + ah < bc + bh) ? 1 : 0);
                out.Int(p + ".le", (ac + ah <= bc + bh) ? 1 : 0);
            }
            break;
        }
        case 3:
        {
            int32_t nc = 0;
            if (!cur.ReadI32(nc) || nc < 0 || nc > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nc; i++)
            {
                int32_t fx = 0, fz = 0, ix = 0, iz = 0;
                float lg = 0.0F, oig = 0.0F;
                if (!cur.ReadI32(fx) || !cur.ReadI32(fz) || !cur.ReadI32(ix) || !cur.ReadI32(iz) ||
                    !cur.ReadF32(lg) || !cur.ReadF32(oig))
                {
                    return;
                }
                float xt = fx * lg + ix * oig + oig * 0.5F;
                float zt = fz * lg + iz * oig + oig * 0.5F;
                std::string p = "p" + std::to_string(i);
                out.Text(p + ".x", CanonF32Hex(xt));
                out.Text(p + ".z", CanonF32Hex(zt));
            }
            int32_t ny = 0;
            if (!cur.ReadI32(ny) || ny < 0 || ny > 64)
            {
                return;
            }
            const float maxWater = -0.5;
            for (int32_t i = 0; i < ny; i++)
            {
                float y = 0.0F;
                if (!cur.ReadF32(y))
                {
                    return;
                }
                out.Int("w" + std::to_string(i), y < maxWater ? kOITWater : kOITNormal);
            }
            break;
        }
        default:
            break;
    }
}
