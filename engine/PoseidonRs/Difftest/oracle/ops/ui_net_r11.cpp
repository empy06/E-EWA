#include "Oracle.hpp"

#include <Poseidon/Network/HttpTestRewrite.hpp>
#include <Poseidon/Network/NetTransportClientControlMessage.hpp>
#include <Poseidon/UI/Settings/GraphicsConfig.hpp>

#include <cctype>
#include <cstdint>
#include <cstring>
#include <string>
#include <string_view>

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

float OracleTerrainGridForTier(GraphicsConfig::Tier tier)
{
    switch (tier)
    {
        case GraphicsConfig::TierLow:
            return 50.0f;
        case GraphicsConfig::TierMedium:
            return 25.0f;
        case GraphicsConfig::TierHigh:
            return 12.5f;
        case GraphicsConfig::TierUltra:
            return 6.25f;
        case GraphicsConfig::TierExtreme:
            return 3.125f;
        default:
            return 6.25f;
    }
}

float OracleObjectLodTierToBias(GraphicsConfig::Tier t)
{
    switch (t)
    {
        case GraphicsConfig::TierLow:
            return 0.5f;
        case GraphicsConfig::TierMedium:
            return 0.75f;
        case GraphicsConfig::TierHigh:
            return 1.0f;
        case GraphicsConfig::TierUltra:
            return 2.0f;
        default:
            return 1.0f;
    }
}

int OracleVsyncToInterval(GraphicsConfig::VsyncMode v)
{
    switch (v)
    {
        case GraphicsConfig::VsyncOff:
            return 0;
        case GraphicsConfig::VsyncOn:
            return 1;
        case GraphicsConfig::VsyncAdaptive:
            return -1;
    }
    return 1;
}

bool OracleIsPartOfWord(uint8_t c)
{
    return std::isalnum(c) != 0 || c == '_' || c == '"';
}

bool OracleWordFilter(uint8_t c)
{
    return std::isalnum(c) != 0 || c == '_';
}

size_t OracleTypedWordStart(const std::string& text, int32_t caret)
{
    if (caret <= 0)
    {
        return 0;
    }
    size_t pos = static_cast<size_t>(caret);
    if (pos > text.size())
    {
        pos = text.size();
    }
    while (pos > 0)
    {
        uint8_t c = static_cast<uint8_t>(text[pos - 1]);
        if (!OracleIsPartOfWord(c))
        {
            break;
        }
        --pos;
    }
    return pos;
}

void RunGraphicsApply(Cursor& cur, Oracle::Dump& out)
{
    int32_t tier = 0, vsync = 0;
    if (!cur.ReadI32(tier) || !cur.ReadI32(vsync))
    {
        return;
    }
    out.Float("terrain_grid", OracleTerrainGridForTier(static_cast<GraphicsConfig::Tier>(tier)));
    out.Float("object_lod_bias", OracleObjectLodTierToBias(static_cast<GraphicsConfig::Tier>(tier)));
    out.Int("vsync_interval", OracleVsyncToInterval(static_cast<GraphicsConfig::VsyncMode>(vsync)));
}

void RunAutoComplete(Cursor& cur, Oracle::Dump& out)
{
    uint8_t c = 0, first = 0;
    std::string text;
    int32_t caret = 0;
    if (!cur.ReadU8(c) || !cur.ReadU8(first) || !cur.ReadString(text) || !cur.ReadI32(caret))
    {
        return;
    }
    out.Int("is_part_of_word", OracleIsPartOfWord(c) ? 1 : 0);
    out.Int("word_filter", OracleWordFilter(first) ? 1 : 0);
    out.Int("word_start", static_cast<int64_t>(OracleTypedWordStart(text, caret)));
}

void RunHttpTestRewrite(Cursor& cur, Oracle::Dump& out)
{
    std::string src, dst;
    if (!cur.ReadString(src) || !cur.ReadString(dst))
    {
        return;
    }
    out.Int("valid", IsHttpTestRewriteValid(std::string_view(src), std::string_view(dst)) ? 1 : 0);
}

void RunClientControlMessage(Cursor& cur, Oracle::Dump& out)
{
    uint32_t magic = 0;
    std::string payload;
    int32_t ack = 0, pno = 0, whyInt = 0;
    uint8_t termU8 = 0;
    if (!cur.ReadU32(magic) || !cur.ReadString(payload) || !cur.ReadI32(ack) || !cur.ReadI32(pno) ||
        !cur.ReadU8(termU8) || !cur.ReadI32(whyInt))
    {
        return;
    }
    int ackPlayer = ack;
    int playerNo = pno;
    bool sessionTerminated = (termU8 != 0);
    auto whySessionTerminated = static_cast<NetTerminationReason>(whyInt);
    bool handled = TryHandleNetTransportClientControlMessage(magic, payload.data(), payload.size(), ackPlayer, playerNo,
                                                             sessionTerminated, whySessionTerminated);
    out.Int("handled", handled ? 1 : 0);
    out.Int("ack_player", ackPlayer);
    out.Int("player_no", playerNo);
    out.Int("terminated", sessionTerminated ? 1 : 0);
    out.Int("why", static_cast<int64_t>(static_cast<int32_t>(whySessionTerminated)));
}
} // namespace

ORACLE_OP(ui_net_r11)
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
            RunGraphicsApply(cur, out);
            break;
        case 1:
            RunAutoComplete(cur, out);
            break;
        case 2:
            RunHttpTestRewrite(cur, out);
            break;
        case 3:
            RunClientControlMessage(cur, out);
            break;
    }
}
