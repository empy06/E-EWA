#include "Oracle.hpp"

#include <Poseidon/Foundation/platform.hpp>
#include <Poseidon/Game/Mission/MissionTemplateCatalog.hpp>

#include <cstdint>
#include <cstring>
#include <string>
#include <string_view>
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

struct RefDoor
{
    int32_t x;
    int32_t z;
    uint64_t house;
    int32_t exit;
};

int RefFindDoor(const std::vector<RefDoor>& doors, int32_t x, int32_t z)
{
    for (int d = 0; d < static_cast<int>(doors.size()); d++)
    {
        const RefDoor& door = doors[static_cast<size_t>(d)];
        if (door.x == x && door.z == z && door.house != 0)
        {
            return d;
        }
    }
    return -1;
}

int RefFindDoorHouse(const std::vector<RefDoor>& doors, int32_t x, int32_t z, uint64_t house)
{
    for (int d = 0; d < static_cast<int>(doors.size()); d++)
    {
        const RefDoor& door = doors[static_cast<size_t>(d)];
        if (door.x == x && door.z == z && door.house == house)
        {
            return d;
        }
    }
    return -1;
}

bool RefFindDoorPair(const std::vector<RefDoor>& doors, int32_t xs, int32_t zs, int32_t xe, int32_t ze, int& outD1,
                     int& outD2)
{
    for (int d = 0; d < static_cast<int>(doors.size()); d++)
    {
        const RefDoor& door1 = doors[static_cast<size_t>(d)];
        if (door1.x != xs || door1.z != zs || door1.house == 0)
        {
            continue;
        }
        const int d2 = RefFindDoorHouse(doors, xe, ze, door1.house);
        if (d2 < 0)
        {
            continue;
        }
        outD1 = d;
        outD2 = d2;
        return true;
    }
    return false;
}

struct RefPathStep
{
    uint64_t house;
    int32_t from;
    size_t origIdx;
};

bool RefEndsWithIgnoreCase(const char* value, const char* suffix)
{
    const size_t valueLen = strlen(value);
    const size_t suffixLen = strlen(suffix);
    return valueLen >= suffixLen && stricmp(value + valueLen - suffixLen, suffix) == 0;
}

std::string ReadCString(Cursor& cur, bool& ok)
{
    int32_t len = 0;
    if (!cur.ReadI32(len) || len < 0 || len > 128)
    {
        ok = false;
        return {};
    }
    const char* p = cur.ReadBytes(static_cast<size_t>(len));
    if (!p)
    {
        ok = false;
        return {};
    }
    const size_t cLen = strnlen(p, static_cast<size_t>(len));
    ok = true;
    return std::string(p, cLen);
}
} // namespace

ORACLE_OP(game_r5)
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
            int32_t nDoors = 0;
            if (!cur.ReadI32(nDoors) || nDoors < 0 || nDoors > 64)
            {
                return;
            }
            std::vector<RefDoor> doors(static_cast<size_t>(nDoors));
            for (int32_t i = 0; i < nDoors; i++)
            {
                RefDoor& d = doors[static_cast<size_t>(i)];
                if (!cur.ReadI32(d.x) || !cur.ReadI32(d.z) || !cur.ReadU64(d.house) || !cur.ReadI32(d.exit))
                {
                    return;
                }
            }
            int32_t nQueries = 0;
            if (!cur.ReadI32(nQueries) || nQueries < 0 || nQueries > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nQueries; i++)
            {
                int32_t x = 0, z = 0, xe = 0, ze = 0;
                uint64_t h = 0;
                if (!cur.ReadI32(x) || !cur.ReadI32(z) || !cur.ReadU64(h) || !cur.ReadI32(xe) || !cur.ReadI32(ze))
                {
                    return;
                }
                int p1 = -1, p2 = -1;
                RefFindDoorPair(doors, x, z, xe, ze, p1, p2);
                const std::string k = "q" + std::to_string(i);
                out.Int(k + ".d", RefFindDoor(doors, x, z));
                out.Int(k + ".dh", RefFindDoorHouse(doors, x, z, h));
                out.Int(k + ".p1", p1);
                out.Int(k + ".p2", p2);
            }
            break;
        }
        case 1:
        {
            int32_t nCases = 0;
            if (!cur.ReadI32(nCases) || nCases < 0 || nCases > 32)
            {
                return;
            }
            for (int32_t c = 0; c < nCases; c++)
            {
                int32_t len = 0;
                if (!cur.ReadI32(len) || len < 0 || len > 64)
                {
                    return;
                }
                std::vector<RefPathStep> path(static_cast<size_t>(len));
                for (int32_t i = 0; i < len; i++)
                {
                    if (!cur.ReadU64(path[static_cast<size_t>(i)].house) ||
                        !cur.ReadI32(path[static_cast<size_t>(i)].from))
                    {
                        return;
                    }
                    path[static_cast<size_t>(i)].origIdx = static_cast<size_t>(i);
                }
                int n = static_cast<int>(path.size());
                for (int i = 1; i < n; i++)
                {
                    RefPathStep& last = path[static_cast<size_t>(i - 1)];
                    RefPathStep& curStep = path[static_cast<size_t>(i)];
                    if (last.house != 0 && curStep.house != 0 && last.house == curStep.house)
                    {
                        curStep.from = last.from;
                        i--;
                        n--;
                        path.erase(path.begin() + i);
                    }
                }
                const std::string k = "c" + std::to_string(c);
                out.Int(k + ".n", n);
                for (int i = 0; i < n; i++)
                {
                    out.Int(k + "." + std::to_string(i) + ".h",
                            static_cast<int64_t>(path[static_cast<size_t>(i)].house));
                    out.Int(k + "." + std::to_string(i) + ".f", path[static_cast<size_t>(i)].from);
                    out.Int(k + "." + std::to_string(i) + ".k",
                            static_cast<int64_t>(path[static_cast<size_t>(i)].origIdx));
                }
            }
            break;
        }
        case 2:
        {
            int32_t nCases = 0;
            if (!cur.ReadI32(nCases) || nCases < 0 || nCases > 32)
            {
                return;
            }
            for (int32_t c = 0; c < nCases; c++)
            {
                uint8_t mp = 0;
                if (!cur.ReadU8(mp))
                {
                    return;
                }
                bool ok = false;
                const std::string value = ReadCString(cur, ok);
                if (!ok)
                {
                    return;
                }
                const std::string suffix = ReadCString(cur, ok);
                if (!ok)
                {
                    return;
                }
                const std::string templ = ReadCString(cur, ok);
                if (!ok)
                {
                    return;
                }
                const std::string world = ReadCString(cur, ok);
                if (!ok)
                {
                    return;
                }
                const bool multiplayer = (mp & 1) != 0;
                const size_t stripLen = value.size() >= suffix.size() ? value.size() - suffix.size() : 0;
                const RString root = GetMissionTemplateRoot(multiplayer);
                const RString base =
                    GetMissionTemplateBasePath(multiplayer, RString(templ.c_str()), RString(world.c_str()));

                const std::string k = "m" + std::to_string(c);
                out.Int(k + ".ew", RefEndsWithIgnoreCase(value.c_str(), suffix.c_str()) ? 1 : 0);
                out.Int(k + ".sl", static_cast<int64_t>(stripLen));
                out.Text(k + ".rt",
                         std::string_view(static_cast<const char*>(root), static_cast<size_t>(root.GetLength())));
                out.Text(k + ".bp",
                         std::string_view(static_cast<const char*>(base), static_cast<size_t>(base.GetLength())));
            }
            break;
        }
    }
}
