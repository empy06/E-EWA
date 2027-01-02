#include "Oracle.hpp"

#include <cctype>
#include <cstdint>
#include <cstring>
#include <string>
#include <vector>

#ifdef _WIN32
#define PRS_STRICMP _stricmp
#else
#include <strings.h>
#define PRS_STRICMP strcasecmp
#endif

namespace
{
constexpr uint16_t kMsgVimFlag = 0x8000;
constexpr uint16_t kMsgUrgentFlag = 0x4000;
constexpr uint16_t kMsgPartFlag = 0x0020;
constexpr uint16_t kMsgClosingFlag = 0x0010;
constexpr int32_t kNetTransportReliableFragmentPayload = 512;

enum class OracleCodepage : int32_t
{
    Utf8 = 0,
    CP1252 = 1,
    CP1250 = 2,
    CP1251 = 3,
};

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

    bool ReadU16(uint16_t& out)
    {
        if (_pos + 2 > _size)
        {
            return false;
        }
        std::memcpy(&out, _data + _pos, 2);
        _pos += 2;
        return true;
    }

    bool ReadI32(int32_t& out)
    {
        if (_pos + 4 > _size)
        {
            return false;
        }
        std::memcpy(&out, _data + _pos, 4);
        _pos += 4;
        return true;
    }

    bool ReadString(std::string& out)
    {
        int32_t len = 0;
        if (!ReadI32(len) || len < 0 || _pos + static_cast<size_t>(len) > _size)
        {
            return false;
        }
        out.assign(_data + _pos, static_cast<size_t>(len));
        _pos += static_cast<size_t>(len);
        return true;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

int32_t OracleParseCodepage(const char* s, int32_t fallback)
{
    if (!s || !*s)
        return fallback;
    if (PRS_STRICMP(s, "CP1250") == 0)
        return static_cast<int32_t>(OracleCodepage::CP1250);
    if (PRS_STRICMP(s, "CP1251") == 0)
        return static_cast<int32_t>(OracleCodepage::CP1251);
    if (PRS_STRICMP(s, "CP1252") == 0)
        return static_cast<int32_t>(OracleCodepage::CP1252);
    if (PRS_STRICMP(s, "UTF8") == 0 || PRS_STRICMP(s, "UTF-8") == 0)
        return static_cast<int32_t>(OracleCodepage::Utf8);
    return fallback;
}

std::string OracleEnsureTrailingSlash(const std::string& root)
{
    if (root.empty())
        return root;
    const char tail = root[root.size() - 1];
    if (tail == '\\' || tail == '/')
        return root;
    return root + "/";
}

bool OracleIsMissionRelativeAssetPath(const std::string& relPath)
{
    const char* path = relPath.c_str();
    return !relPath.empty() && relPath[0] != '\\' && relPath[0] != '/' && !std::strchr(path, '/') &&
           !std::strchr(path, '\\');
}

std::string OracleNormalizeMissionRelativePath(const std::string& path)
{
    std::string normalized;
    normalized.reserve(path.size());
    for (char ch : path)
    {
        if (ch == '\\')
            ch = '/';
        normalized.push_back(static_cast<char>(std::tolower(static_cast<unsigned char>(ch))));
    }
    while (!normalized.empty() && normalized.front() == '/')
        normalized.erase(normalized.begin());
    return normalized;
}

void RunParseCodepage(Cursor& cur, Oracle::Dump& out)
{
    std::string s;
    int32_t fallback = 0;
    if (!cur.ReadString(s) || !cur.ReadI32(fallback))
    {
        return;
    }
    out.Int("codepage", OracleParseCodepage(s.c_str(), fallback));
}

void RunMissionPaths(Cursor& cur, Oracle::Dump& out)
{
    std::string p;
    if (!cur.ReadString(p))
    {
        return;
    }
    const std::string trailing = OracleEnsureTrailingSlash(p);
    const std::string normalized = OracleNormalizeMissionRelativePath(p);
    out.Text("trailing", std::string_view(trailing.data(), trailing.size()));
    out.Int("is_rel_asset", OracleIsMissionRelativeAssetPath(p) ? 1 : 0);
    out.Text("normalized", std::string_view(normalized.data(), normalized.size()));
}

void RunSendFlags(Cursor& cur, Oracle::Dump& out)
{
    uint8_t guaranteedU8 = 0, urgentU8 = 0;
    int32_t maxMsg = 0;
    if (!cur.ReadU8(guaranteedU8) || !cur.ReadU8(urgentU8) || !cur.ReadI32(maxMsg))
    {
        return;
    }
    const bool guaranteed = guaranteedU8 != 0;
    const bool urgent = urgentU8 != 0;
    const uint16_t guaranteedFlags = static_cast<uint16_t>(kMsgVimFlag | (urgent ? kMsgUrgentFlag : 0));
    uint16_t broadcastFlags = guaranteed ? kMsgVimFlag : 0;
    if (urgent)
    {
        broadcastFlags = static_cast<uint16_t>(broadcastFlags | kMsgUrgentFlag);
    }
    const int32_t maxGuaranteedPayload =
        maxMsg > kNetTransportReliableFragmentPayload ? kNetTransportReliableFragmentPayload : maxMsg;
    out.Int("guaranteed_flags", guaranteedFlags);
    out.Int("broadcast_flags", broadcastFlags);
    out.Int("max_guaranteed_payload", maxGuaranteedPayload);
}

void RunSendFragments(Cursor& cur, Oracle::Dump& out)
{
    int32_t bufSize = 0, maxMsg = 0, failAfter = 0;
    uint16_t baseFlags = 0;
    if (!cur.ReadI32(bufSize) || !cur.ReadI32(maxMsg) || !cur.ReadU16(baseFlags) || !cur.ReadI32(failAfter))
    {
        return;
    }
    if (bufSize > 0 && maxMsg > 0 && (static_cast<int64_t>(bufSize) + maxMsg - 1) / maxMsg > 256)
    {
        return;
    }
    std::vector<int32_t> sizes;
    std::vector<uint16_t> flags;
    bool ok = false;
    if (bufSize > 0 && maxMsg > 0)
    {
        ok = true;
        int32_t remaining = bufSize;
        const uint16_t fragmentFlags = static_cast<uint16_t>(baseFlags | kMsgPartFlag);
        int32_t idx = 0;
        do
        {
            const int32_t packetSize = (remaining > maxMsg) ? maxMsg : remaining;
            remaining -= packetSize;
            sizes.push_back(packetSize);
            flags.push_back(static_cast<uint16_t>(fragmentFlags | (remaining ? 0 : kMsgClosingFlag)));
            const bool cont = (failAfter < 0) || (idx + 1 < failAfter);
            ++idx;
            if (!cont)
            {
                ok = false;
                break;
            }
        } while (remaining);
    }
    out.Int("ok", ok ? 1 : 0);
    out.Int("count", static_cast<int64_t>(sizes.size()));
    for (size_t i = 0; i < sizes.size(); ++i)
    {
        out.Int("sz_" + std::to_string(i), sizes[i]);
        out.Int("fl_" + std::to_string(i), flags[i]);
    }
}
} // namespace

ORACLE_OP(ui_net_r13)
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
            RunParseCodepage(cur, out);
            break;
        case 1:
            RunMissionPaths(cur, out);
            break;
        case 2:
            RunSendFlags(cur, out);
            break;
        case 3:
            RunSendFragments(cur, out);
            break;
    }
}
