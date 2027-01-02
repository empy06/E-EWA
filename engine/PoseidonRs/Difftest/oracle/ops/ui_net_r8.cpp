#include "Oracle.hpp"

#include <Poseidon/Network/NetTransportPlayerHandshake.hpp>
#include <Poseidon/Network/NetTransportPlayerQueue.hpp>
#include <Poseidon/UI/Settings/DisplayConfig.hpp>

#include <cstdint>
#include <cstring>
#include <string>
#include <utility>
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

std::string HexString(const void* data, size_t len)
{
    static constexpr char kHex[] = "0123456789abcdef";
    const auto* bytes = static_cast<const uint8_t*>(data);
    std::string s;
    s.reserve(len * 2);
    for (size_t i = 0; i < len; ++i)
    {
        s.push_back(kHex[(bytes[i] >> 4) & 0x0f]);
        s.push_back(kHex[bytes[i] & 0x0f]);
    }
    return s;
}

struct TrackingDisplayEnv final : DisplayConfig::Environment
{
    int monitorCount = 0;
    std::vector<std::pair<int, int>> resolutions;
    std::vector<int> rates;
    mutable int resCalls = 0;
    mutable int rateCalls = 0;

    int GetMonitorCount() const override { return monitorCount; }

    std::vector<std::pair<int, int>> ListResolutions(int) const override
    {
        ++resCalls;
        return resolutions;
    }

    std::vector<int> ListRefreshRates(int, int, int) const override
    {
        ++rateCalls;
        return rates;
    }
};

void RunDisplayConfig(Cursor& cur, Oracle::Dump& out)
{
    int32_t mc = 0, mon = 0, wm = 0, rw = 0, rh = 0, rr = 0, ds = 0, uw = 0, resCount = 0;
    if (!cur.ReadI32(mc) || !cur.ReadI32(mon) || !cur.ReadI32(wm) || !cur.ReadI32(rw) || !cur.ReadI32(rh) ||
        !cur.ReadI32(rr) || !cur.ReadI32(ds) || !cur.ReadI32(uw) || !cur.ReadI32(resCount))
    {
        return;
    }
    if (resCount < 0 || resCount > 64)
    {
        return;
    }
    TrackingDisplayEnv env;
    env.monitorCount = mc;
    env.resolutions.reserve(static_cast<size_t>(resCount));
    for (int32_t i = 0; i < resCount; ++i)
    {
        int32_t w = 0, h = 0;
        if (!cur.ReadI32(w) || !cur.ReadI32(h))
        {
            return;
        }
        env.resolutions.emplace_back(w, h);
    }
    int32_t rateCount = 0;
    if (!cur.ReadI32(rateCount) || rateCount < 0 || rateCount > 64)
    {
        return;
    }
    env.rates.reserve(static_cast<size_t>(rateCount));
    for (int32_t i = 0; i < rateCount; ++i)
    {
        int32_t r = 0;
        if (!cur.ReadI32(r))
        {
            return;
        }
        env.rates.push_back(r);
    }

    out.Int("is_win", DisplayConfig::IsWindowedSize(rw, rh) ? 1 : 0);

    DisplayConfig cfg{};
    cfg.monitor = mon;
    cfg.windowMode = static_cast<DisplayConfig::WindowMode>(wm);
    cfg.resolutionWidth = rw;
    cfg.resolutionHeight = rh;
    cfg.refreshRate = rr;
    cfg.displayStyle = static_cast<AspectRatio::DisplayStyle>(ds);
    cfg.ultrawideClamp = static_cast<AspectRatio::UltrawideClamp>(uw);

    out.Int("changed", cfg.Normalize(env) ? 1 : 0);
    out.Int("mon", cfg.monitor);
    out.Int("wm", static_cast<int32_t>(cfg.windowMode));
    out.Int("rw", cfg.resolutionWidth);
    out.Int("rh", cfg.resolutionHeight);
    out.Int("rr", cfg.refreshRate);
    out.Int("ds", static_cast<int32_t>(cfg.displayStyle));
    out.Int("uw", static_cast<int32_t>(cfg.ultrawideClamp));
    out.Int("res_calls", env.resCalls);
    out.Int("rate_calls", env.rateCalls);
}

void RunPlayerHandshake(Cursor& cur, Oracle::Dump& out)
{
    int32_t res = 0, pno = 0, magicApp = 0, va = 0, vr = 0, uid = 0;
    uint8_t bot = 0;
    std::string name, pass, modStr, vtag;
    if (!cur.ReadI32(res) || !cur.ReadI32(pno) || !cur.ReadI32(magicApp) || !cur.ReadString(name) ||
        !cur.ReadString(pass) || !cur.ReadString(modStr) || !cur.ReadString(vtag) || !cur.ReadI32(va) ||
        !cur.ReadI32(vr) || !cur.ReadU8(bot) || !cur.ReadI32(uid))
    {
        return;
    }

    const AckPlayerPacket ack = BuildAckPlayerPacket(static_cast<ConnectResult>(res), pno);
    out.Text("ack_hex", HexString(&ack, sizeof(ack)));
    const ReconnectPlayerPacket recon = BuildReconnectPlayerPacket(pno);
    out.Text("recon_hex", HexString(&recon, sizeof(recon)));

    MPVersionInfo ver{};
    ver.versionActual = va;
    ver.versionRequired = vr;
    strncpy(ver.mod, modStr.c_str(), MOD_LENGTH);
    ver.mod[MOD_LENGTH - 1] = 0;
    strncpy(ver.versionTag, vtag.c_str(), VERSION_TAG_LENGTH);
    ver.versionTag[VERSION_TAG_LENGTH - 1] = 0;

    const CreatePlayerPacket create = BuildCreatePlayerPacket(magicApp, name.c_str(), pass.c_str(), ver, bot != 0, uid);
    out.Text("create_hex", HexString(&create, sizeof(create)));
}

void RunPlayerQueue(Cursor& cur, Oracle::Dump& out)
{
    int32_t player = 0;
    uint8_t bot = 0;
    std::string name, modStr, vtag, altInfoName;
    if (!cur.ReadI32(player) || !cur.ReadString(name) || !cur.ReadString(modStr) || !cur.ReadString(vtag) ||
        !cur.ReadU8(bot) || !cur.ReadString(altInfoName))
    {
        return;
    }

    MPVersionInfo ver{};
    strncpy(ver.mod, modStr.c_str(), MOD_LENGTH);
    ver.mod[MOD_LENGTH - 1] = 0;
    strncpy(ver.versionTag, vtag.c_str(), VERSION_TAG_LENGTH);
    ver.versionTag[VERSION_TAG_LENGTH - 1] = 0;

    const CreatePlayerPacket req = BuildCreatePlayerPacket(0, name.c_str(), "", ver, bot != 0, 0);
    const CreatePlayerInfo info = BuildNetTransportCreatePlayerInfo(player, req);
    out.Int("player", info.player);
    out.Int("bot", info.botClient ? 1 : 0);
    out.Text("name_hex", HexString(info.name, sizeof(info.name)));
    out.Text("mod_hex", HexString(info.mod, sizeof(info.mod)));
    out.Text("vtag_hex", HexString(info.versionTag, sizeof(info.versionTag)));

    CreatePlayerPacket rawNameReq = req;
    memset(rawNameReq.name, 0, sizeof(rawNameReq.name));
    strncpy(rawNameReq.name, name.c_str(), sizeof(rawNameReq.name));
    rawNameReq.name[sizeof(rawNameReq.name) - 1] = 0;
    out.Int("trunc_same", WasNetTransportCreatePlayerNameTruncated(rawNameReq, info) ? 1 : 0);

    CreatePlayerInfo altInfo{};
    strncpy(altInfo.name, altInfoName.c_str(), sizeof(altInfo.name));
    altInfo.name[sizeof(altInfo.name) - 1] = 0;
    out.Int("trunc_alt", WasNetTransportCreatePlayerNameTruncated(rawNameReq, altInfo) ? 1 : 0);

    const DeletePlayerInfo del = BuildNetTransportDeletePlayerInfo(player);
    out.Int("del_player", del.player);
}
} // namespace

ORACLE_OP(ui_net_r8)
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
            RunDisplayConfig(cur, out);
            break;
        case 1:
            RunPlayerHandshake(cur, out);
            break;
        case 2:
            RunPlayerQueue(cur, out);
            break;
    }
}
