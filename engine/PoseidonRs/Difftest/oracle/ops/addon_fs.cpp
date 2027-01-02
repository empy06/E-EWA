#include "Oracle.hpp"

#include <Poseidon/Foundation/Containers/Array.hpp>
#include <Poseidon/Foundation/Containers/HashMap.hpp>

#include <cctype>
#include <cstdint>
#include <cstring>
#include <string>
#include <vector>

namespace
{
constexpr int kOperItemRange = 16;
constexpr uint8_t kSoldierLockMask = 0x0f;
constexpr uint8_t kVehicleLockMask = 0xf0;
constexpr int kFileCacheItemMemSize = 64 * 1024;

std::string UntilNul(const std::string& s)
{
    size_t n = s.find('\0');
    return n == std::string::npos ? s : s.substr(0, n);
}

std::string ToLowerAscii(const std::string& s)
{
    std::string out = UntilNul(s);
    for (char& c : out)
    {
        unsigned char u = static_cast<unsigned char>(c);
        if (u >= 'A' && u <= 'Z')
            c = static_cast<char>(u + ('a' - 'A'));
    }
    return out;
}

class Cursor
{
  public:
    Cursor(const char* data, size_t size) : _data(data), _size(size) {}

    bool ReadU8(uint8_t& out)
    {
        if (_pos + 1 > _size)
            return false;
        out = static_cast<uint8_t>(_data[_pos++]);
        return true;
    }

    bool ReadU16(uint16_t& out)
    {
        if (_pos + 2 > _size)
            return false;
        memcpy(&out, _data + _pos, 2);
        _pos += 2;
        return true;
    }

    bool ReadI32(int32_t& out)
    {
        if (_pos + 4 > _size)
            return false;
        uint32_t v = 0;
        memcpy(&v, _data + _pos, 4);
        _pos += 4;
        out = static_cast<int32_t>(v);
        return true;
    }

    bool ReadBytes(std::string& out)
    {
        uint8_t len = 0;
        if (!ReadU8(len) || _pos + len > _size)
            return false;
        out.assign(_data + _pos, len);
        _pos += len;
        return true;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

struct OracleAddonInfo
{
    std::string name;
    std::string prefix;
    std::string keyLower;

    const char* GetKey() const { return keyLower.c_str(); }
};

struct OracleCacheEntry
{
    std::string name;
    int32_t size;
};

bool LockFieldIsLocked(const uint8_t locks[kOperItemRange][kOperItemRange], int x, int z, bool soldier)
{
    return soldier ? (locks[z][x] & kVehicleLockMask) > 0 : locks[z][x] > 0;
}

void LockFieldLock(uint8_t locks[kOperItemRange][kOperItemRange], int x, int z, bool soldier, bool lock)
{
    if (soldier)
    {
        if (lock)
        {
            if ((locks[z][x] & kSoldierLockMask) < 0x0f)
                locks[z][x]++;
        }
        else
        {
            if ((locks[z][x] & kSoldierLockMask) > 0)
                locks[z][x]--;
        }
    }
    else
    {
        if (lock)
        {
            if ((locks[z][x] & kVehicleLockMask) < 0xf0)
                locks[z][x] += 0x10;
        }
        else
        {
            if ((locks[z][x] & kVehicleLockMask) > 0)
                locks[z][x] -= 0x10;
        }
    }
}

float FileCachePriority()
{
    const float itemTime = 300000 * 0.1;
    return itemTime / kFileCacheItemMemSize;
}

bool FileCacheShouldEvict(int32_t size, int32_t maxSize, size_t count, size_t maxFiles)
{
    return (size > maxSize || count > maxFiles) && count > 1;
}
} // namespace

ORACLE_OP(addon_fs)
{
    Cursor cur(in.data.data(), in.data.size());
    int32_t maxSize = 100;
    int32_t maxFiles = 4;
    cur.ReadI32(maxSize);
    cur.ReadI32(maxFiles);

    uint8_t locks[kOperItemRange][kOperItemRange];
    memset(locks, 0, sizeof(locks));

    std::vector<OracleCacheEntry> cache;
    int32_t cacheSize = 0;

    MapStringToClass<OracleAddonInfo, AutoArray<OracleAddonInfo>> addons;

    int32_t step = 0;
    uint8_t op = 0;
    while (cur.ReadU8(op) && step < 256)
    {
        const std::string key = "op" + std::to_string(step++);
        switch (op % 9)
        {
            case 0:
            {
                uint8_t x = 0, z = 0, s = 0;
                if (!cur.ReadU8(x) || !cur.ReadU8(z) || !cur.ReadU8(s))
                    return;
                out.Int(key + ".locked",
                        LockFieldIsLocked(locks, x % kOperItemRange, z % kOperItemRange, s != 0) ? 1 : 0);
                break;
            }
            case 1:
            {
                uint8_t x = 0, z = 0, s = 0, l = 0;
                if (!cur.ReadU8(x) || !cur.ReadU8(z) || !cur.ReadU8(s) || !cur.ReadU8(l))
                    return;
                int xi = x % kOperItemRange;
                int zi = z % kOperItemRange;
                LockFieldLock(locks, xi, zi, s != 0, l != 0);
                out.Int(key + ".cell", locks[zi][xi]);
                break;
            }
            case 2:
            {
                out.Float(key + ".prio", FileCachePriority());
                break;
            }
            case 3:
            {
                int32_t sz = 0, maxSz = 0;
                uint16_t cnt = 0, maxF = 0;
                if (!cur.ReadI32(sz) || !cur.ReadI32(maxSz) || !cur.ReadU16(cnt) || !cur.ReadU16(maxF))
                    return;
                out.Int(key + ".evict", FileCacheShouldEvict(sz, maxSz, cnt, maxF) ? 1 : 0);
                break;
            }
            case 4:
            {
                std::string name;
                int32_t sz = 0;
                if (!cur.ReadBytes(name) || !cur.ReadI32(sz))
                    return;
                std::string needle = UntilNul(name);
                int found = -1;
                for (size_t i = 0; i < cache.size(); i++)
                {
                    if (cache[i].name == needle)
                    {
                        found = static_cast<int>(i);
                        break;
                    }
                }
                if (found >= 0)
                {
                    if (found != 0)
                    {
                        OracleCacheEntry tmp = cache[found];
                        cache.erase(cache.begin() + found);
                        cache.insert(cache.begin(), tmp);
                    }
                    out.Int(key + ".hit", 1);
                }
                else
                {
                    cache.insert(cache.begin(), OracleCacheEntry{needle, sz});
                    cacheSize += sz;
                    size_t maxF = maxFiles < 0 ? 0u : static_cast<size_t>(maxFiles);
                    while (FileCacheShouldEvict(cacheSize, maxSize, cache.size(), maxF))
                    {
                        cacheSize -= cache.back().size;
                        cache.pop_back();
                    }
                    out.Int(key + ".hit", 0);
                }
                out.Int(key + ".size", cacheSize);
                out.Int(key + ".count", static_cast<int32_t>(cache.size()));
                break;
            }
            case 5:
            {
                std::string name;
                if (!cur.ReadBytes(name))
                    return;
                std::string needle = UntilNul(name);
                int found = -1;
                for (size_t i = 0; i < cache.size(); i++)
                {
                    if (cache[i].name == needle)
                    {
                        found = static_cast<int>(i);
                        break;
                    }
                }
                out.Int(key + ".find", found);
                break;
            }
            case 6:
            {
                std::string name, prefix;
                if (!cur.ReadBytes(name) || !cur.ReadBytes(prefix))
                    return;
                OracleAddonInfo info;
                info.name = UntilNul(name);
                info.prefix = UntilNul(prefix);
                info.keyLower = ToLowerAscii(name);
                addons.Add(info);
                out.Int(key + ".reg_len", addons.NItems());
                break;
            }
            case 7:
            {
                std::string name;
                if (!cur.ReadBytes(name))
                    return;
                std::string keyLower = ToLowerAscii(name);
                const OracleAddonInfo& info = addons[keyLower.c_str()];
                if (addons.IsNull(info))
                {
                    out.Int(key + ".found", 0);
                }
                else
                {
                    out.Int(key + ".found", 1);
                    out.Text(key + ".name", info.name);
                    out.Text(key + ".prefix", info.prefix);
                }
                break;
            }
            case 8:
            {
                addons.Clear();
                out.Int(key + ".clear_len", addons.NItems());
                break;
            }
        }
    }
}
