#include "Oracle.hpp"

#include <cstdint>
#include <cstring>
#include <string>

#ifdef _WIN32
#define PRS_STRICMP _stricmp
#else
#include <strings.h>
#define PRS_STRICMP strcasecmp
#endif

namespace
{
constexpr uint32_t kMsgPartFlag = 0x0020;
constexpr uint32_t kMsgClosingFlag = 0x0010;
constexpr uint32_t kMsgUrgentFlag = 0x4000;

constexpr int32_t kConnectResultOk = 0;
constexpr int32_t kConnectResultSessionFull = 4;

enum class OracleFragmentAction : uint8_t
{
    PassThrough = 0,
    UrgentClose = 1,
    UrgentAppend = 2,
    NormalClose = 3,
    NormalAppend = 4,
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

bool OracleSupportedLanguageAliasMatch(const std::string& language, const std::string& alias)
{
    const size_t len = alias.size();
    return len > 0 && language.size() >= len && PRS_STRICMP(language.substr(0, len).c_str(), alias.c_str()) == 0 &&
           (language.size() == len || language[len] == '_' || language[len] == '.' || language[len] == '@' ||
            language[len] == '-');
}

bool OraclePosixLocaleAliasMatch(const std::string& loc, const std::string& alias)
{
    const size_t len = alias.size();
    return len > 0 && loc.size() >= len && loc.compare(0, len, alias) == 0 &&
           (loc.size() == len || loc[len] == '_' || loc[len] == '.' || loc[len] == '@');
}

OracleFragmentAction OracleClassifyFragmentAction(uint32_t flags)
{
    if ((flags & kMsgPartFlag) == 0)
    {
        return OracleFragmentAction::PassThrough;
    }
    const bool closing = (flags & kMsgClosingFlag) != 0;
    if ((flags & kMsgUrgentFlag) != 0)
    {
        return closing ? OracleFragmentAction::UrgentClose : OracleFragmentAction::UrgentAppend;
    }
    return closing ? OracleFragmentAction::NormalClose : OracleFragmentAction::NormalAppend;
}

bool OracleIsSessionFull(int32_t maxPlayers, uint32_t userCount)
{
    return maxPlayers > 0 && static_cast<uint32_t>(userCount + 2u) > static_cast<uint32_t>(maxPlayers);
}

void RunLocaleAlias(Cursor& cur, Oracle::Dump& out)
{
    std::string lang, alias;
    if (!cur.ReadString(lang) || !cur.ReadString(alias))
    {
        return;
    }
    out.Int("supported_match", OracleSupportedLanguageAliasMatch(lang, alias) ? 1 : 0);
    out.Int("posix_match", OraclePosixLocaleAliasMatch(lang, alias) ? 1 : 0);
}

void RunFragmentAction(Cursor& cur, Oracle::Dump& out)
{
    uint32_t flags = 0;
    if (!cur.ReadU32(flags))
    {
        return;
    }
    out.Int("action", static_cast<int64_t>(OracleClassifyFragmentAction(flags)));
}

void RunPlayerAllocation(Cursor& cur, Oracle::Dump& out)
{
    int32_t uniqueId = 0, uniqueToTry = 0, player = 0, maxPlayers = 0;
    uint32_t userCount = 0;
    if (!cur.ReadI32(uniqueId) || !cur.ReadI32(uniqueToTry) || !cur.ReadI32(player) || !cur.ReadI32(maxPlayers) ||
        !cur.ReadU32(userCount))
    {
        return;
    }
    const int32_t playerEnd =
        static_cast<int32_t>(static_cast<uint32_t>(uniqueId) + static_cast<uint32_t>(uniqueToTry));
    out.Int("player_end", playerEnd);
    out.Int("result", (player == playerEnd || OracleIsSessionFull(maxPlayers, userCount)) ? kConnectResultSessionFull
                                                                                          : kConnectResultOk);
}

void RunPlayerMonitor(Cursor& cur, Oracle::Dump& out)
{
    int32_t player = 0, botId = 0;
    uint8_t droppedU8 = 0;
    if (!cur.ReadI32(player) || !cur.ReadI32(botId) || !cur.ReadU8(droppedU8))
    {
        return;
    }
    const bool dropped = droppedU8 != 0;
    out.Int("destroy", (player != botId && dropped) ? 1 : 0);
}
} // namespace

ORACLE_OP(ui_net_r14)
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
            RunLocaleAlias(cur, out);
            break;
        case 1:
            RunFragmentAction(cur, out);
            break;
        case 2:
            RunPlayerAllocation(cur, out);
            break;
        case 3:
            RunPlayerMonitor(cur, out);
            break;
    }
}
