#include "Oracle.hpp"

#include <Poseidon/UI/InGame/InGameUIGroupUnitLabel.hpp>

#include <cctype>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>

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

    bool ReadU32(uint32_t& out)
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

int OracleCountPrintfConversions(const char* format)
{
    if (!format)
        return 0;

    int count = 0;
    for (const char* p = format; *p != 0; ++p)
    {
        if (*p != '%')
            continue;

        ++p;
        if (*p == 0)
            break;
        if (*p == '%')
            continue;

        while (*p != 0 && std::strchr("-+ #0", *p))
            ++p;
        while (*p != 0 && std::isdigit(static_cast<unsigned char>(*p)))
            ++p;
        if (*p == '.')
        {
            ++p;
            while (*p != 0 && std::isdigit(static_cast<unsigned char>(*p)))
                ++p;
        }
        while (*p != 0 && std::strchr("hljztL", *p))
            ++p;
        if (*p == 0)
            break;

        ++count;
    }

    return count;
}

bool OracleFormatStartsWithPlaceholder(const char* format)
{
    const char* p = format;
    while (*p != 0 && std::isspace(static_cast<unsigned char>(*p)))
        ++p;
    return *p == '%';
}

size_t OracleGetDirectoryPathLen(const char* path)
{
    int lastSep = -1;
    for (int i = 0; path[i] != 0; ++i)
    {
        if (path[i] == '/' || path[i] == '\\')
            lastSep = i;
    }
    return lastSep < 0 ? 0 : static_cast<size_t>(lastSep + 1);
}

uint8_t OracleTrailingSlashByte(const std::string& path)
{
    if (path.empty())
        return 0;

    const char last = path[path.size() - 1];
    if (last == '/' || last == '\\')
        return 0;

    for (size_t i = path.size(); i > 0; --i)
    {
        if (path[i - 1] == '\\')
            return static_cast<uint8_t>('\\');
        if (path[i - 1] == '/')
            return static_cast<uint8_t>('/');
    }
    return static_cast<uint8_t>('/');
}

bool OracleIsStringtableTokenChar(unsigned char ch)
{
    return std::isalnum(ch) || ch == '_';
}

void RunLocalization(Cursor& cur, Oracle::Dump& out)
{
    std::string fmt, filename, path;
    uint8_t ch = 0;
    if (!cur.ReadString(fmt) || !cur.ReadString(filename) || !cur.ReadString(path) || !cur.ReadU8(ch))
    {
        return;
    }
    out.Int("conversions", OracleCountPrintfConversions(fmt.c_str()));
    out.Int("starts_with_placeholder", OracleFormatStartsWithPlaceholder(fmt.c_str()) ? 1 : 0);
    out.Int("dir_len", static_cast<int64_t>(OracleGetDirectoryPathLen(filename.c_str())));
    out.Int("trailing_slash", OracleTrailingSlashByte(path));
    out.Int("is_token_char", OracleIsStringtableTokenChar(ch) ? 1 : 0);
}

void RunGroupUnitLabel(Cursor& cur, Oracle::Dump& out)
{
    int32_t id = 0, leader = 0;
    uint8_t showU8 = 0;
    uint32_t outSize = 0;
    if (!cur.ReadI32(id) || !cur.ReadI32(leader) || !cur.ReadU8(showU8) || !cur.ReadU32(outSize))
    {
        return;
    }
    size_t cap = static_cast<size_t>(outSize);
    if (cap > 256)
    {
        cap = 256;
    }
    if (cap == 0)
    {
        out.Text("label", std::string_view("", 0));
        return;
    }
    char buf[256];
    std::memset(buf, 0, sizeof(buf));
    FormatGroupUnitLabel(buf, cap, id, leader, showU8 != 0);
    out.Text("label", std::string_view(buf, std::strlen(buf)));
}

void RunPlayerAckResponseMeta(Cursor& cur, Oracle::Dump& out)
{
    uint8_t successU8 = 0;
    uint16_t magic = 0, vim = 0, bcast = 0;
    if (!cur.ReadU8(successU8) || !cur.ReadU16(magic) || !cur.ReadU16(vim) || !cur.ReadU16(bcast))
    {
        return;
    }
    const bool success = (successU8 != 0);
    const uint16_t flags = static_cast<uint16_t>(magic | (success ? vim : bcast));
    out.Int("flags", flags);
    out.Int("set_distant", !success ? 1 : 0);
    out.Int("check_connectivity", success ? 1 : 0);
}

void RunChannelMetrics(Cursor& cur, Oracle::Dump& out)
{
    uint32_t avgUs = 0, actUs = 0, minUs = 0, aveAge = 0, maxAge = 0;
    int32_t gm = 0, gmPing = 0, gmLost = 0;
    if (!cur.ReadU32(avgUs) || !cur.ReadU32(actUs) || !cur.ReadU32(minUs) || !cur.ReadI32(gm) || !cur.ReadI32(gmPing) ||
        !cur.ReadI32(gmLost) || !cur.ReadU32(aveAge) || !cur.ReadU32(maxAge))
    {
        return;
    }
    out.Int("latency_avg_ms", static_cast<int>(avgUs / 1000));
    out.Int("latency_act_ms", actUs / 1000);
    out.Int("latency_min_ms", minUs / 1000);
    out.Int("grow_mode", static_cast<uint8_t>(static_cast<uint32_t>(gm) + static_cast<uint32_t>('c')));
    out.Int("ping_mode", static_cast<uint8_t>(static_cast<uint32_t>(gmPing) + static_cast<uint32_t>('c')));
    out.Int("loss_mode", static_cast<uint8_t>(static_cast<uint32_t>(gmLost) + static_cast<uint32_t>('c')));
    out.Float("ack_wait_avg_sec", 1e-6f * aveAge);
    out.Float("ack_wait_max_sec", 1e-6f * maxAge);
}
} // namespace

ORACLE_OP(ui_net_r12)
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
            RunLocalization(cur, out);
            break;
        case 1:
            RunGroupUnitLabel(cur, out);
            break;
        case 2:
            RunPlayerAckResponseMeta(cur, out);
            break;
        case 3:
            RunChannelMetrics(cur, out);
            break;
    }
}
