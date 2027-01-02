#include "Oracle.hpp"

#include <Poseidon/Input/InputContext.hpp>
#include <Poseidon/Input/InputDeviceConstants.hpp>
#include <Poseidon/Network/NetTransportAddress.hpp>
#include <Poseidon/Network/NetTransportClientSession.hpp>
#include <Poseidon/Network/NetTransportPlayerQueuePolicy.hpp>

#include <cstdint>
#include <cstdio>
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

bool OracleIsKbmCode(int packedCode)
{
    if (packedCode < 0)
        return false;
    int dev = packedCode & INPUT_DEVICE_MASK;
    return dev == INPUT_DEVICE_KEYBOARD || dev == INPUT_DEVICE_MOUSE;
}

bool OracleHasAnyModifier(const std::vector<int32_t>& mods)
{
    for (int32_t m : mods)
        if (m >= 0)
            return true;
    return false;
}

const char* OracleContextPrefix(int32_t ctx)
{
    if (ctx < 0 || ctx >= static_cast<int32_t>(InputContext::Count))
        return "ctxUnknown";
    switch (static_cast<InputContext>(ctx))
    {
        case InputContext::Menu:
            return "ctxMenu";
        case InputContext::Infantry:
            return "ctxInfantry";
        case InputContext::CarDriver:
            return "ctxCarDriver";
        case InputContext::TankDriver:
            return "ctxTankDriver";
        case InputContext::TankGunner:
            return "ctxTankGunner";
        case InputContext::HeliPilot:
            return "ctxHeliPilot";
        case InputContext::PlanePilot:
            return "ctxPlanePilot";
        case InputContext::ShipDriver:
            return "ctxShipDriver";
        case InputContext::Gunner:
            return "ctxGunner";
        case InputContext::Spectator:
            return "ctxSpectator";
        case InputContext::Map:
            return "ctxMap";
        case InputContext::Chat:
            return "ctxChat";
        case InputContext::Editor:
            return "ctxEditor";
        default:
            return "ctxUnknown";
    }
}

void RunControlsConfig(Cursor& cur, Oracle::Dump& out)
{
    int32_t code = 0, count = 0;
    if (!cur.ReadI32(code) || !cur.ReadI32(count) || count < 0 || count > 64)
    {
        return;
    }
    std::vector<int32_t> mods;
    mods.reserve(static_cast<size_t>(count));
    for (int32_t i = 0; i < count; ++i)
    {
        int32_t m = 0;
        if (!cur.ReadI32(m))
        {
            return;
        }
        mods.push_back(m);
    }
    int32_t targetLen = 0;
    if (!cur.ReadI32(targetLen) || targetLen < 0 || targetLen > 64)
    {
        return;
    }

    out.Int("is_kbm", OracleIsKbmCode(code) ? 1 : 0);
    out.Int("has_any_before", OracleHasAnyModifier(mods) ? 1 : 0);
    while (static_cast<int32_t>(mods.size()) < targetLen)
        mods.push_back(-1);
    if (static_cast<int32_t>(mods.size()) > targetLen)
        mods.resize(static_cast<size_t>(targetLen));
    out.Int("norm_len", static_cast<int64_t>(mods.size()));
    for (size_t i = 0; i < mods.size(); ++i)
    {
        out.Int("mod_" + std::to_string(i), mods[i]);
    }
    out.Int("has_any_after", OracleHasAnyModifier(mods) ? 1 : 0);
}

void RunContextControlsConfig(Cursor& cur, Oracle::Dump& out)
{
    int32_t ctx = 0, ver = 0;
    if (!cur.ReadI32(ctx) || !cur.ReadI32(ver))
    {
        return;
    }
    out.Text("prefix", OracleContextPrefix(ctx));
    out.Int("seed_defaults", ver < 3 ? 1 : 0);
}

void RunNetTransportAddress(Cursor& cur, Oracle::Dump& out)
{
    std::string addr;
    int32_t defaultPort = 0, fmtPort = 0;
    if (!cur.ReadString(addr) || !cur.ReadI32(defaultPort) || !cur.ReadI32(fmtPort))
    {
        return;
    }
    RString ip;
    int port = defaultPort;
    DecodeNetTransportUrlAddress(RString(addr.c_str()), ip, port);
    out.Text("ip", static_cast<const char*>(ip));
    out.Int("port", port);

    char buf[64];
    std::snprintf(buf, sizeof(buf), "127.0.0.1:%d", fmtPort);
    out.Text("loopback", buf);
}

void RunNetTransportClientSession(Cursor& cur, Oracle::Dump& out)
{
    uint64_t now = 0, lastRep = 0;
    uint8_t hasCh = 0, amBot = 0, dropped = 0, initTerm = 0;
    int32_t initWhy = 0;
    if (!cur.ReadU64(now) || !cur.ReadU64(lastRep) || !cur.ReadU8(hasCh) || !cur.ReadU8(amBot) ||
        !cur.ReadU8(dropped) || !cur.ReadU8(initTerm) || !cur.ReadI32(initWhy))
    {
        return;
    }

    out.Float("age_reported", ReadNetTransportClientLastMsgAgeReported(now, lastRep));

    bool t1 = (initTerm != 0);
    auto w1 = static_cast<NetTerminationReason>(initWhy);
    bool r1 = UpdateNetTransportClientDroppedState(amBot != 0, dropped != 0, t1, w1);
    out.Int("drop_ret", r1 ? 1 : 0);
    out.Int("drop_term", t1 ? 1 : 0);
    out.Int("drop_why", static_cast<int64_t>(static_cast<int32_t>(w1)));

    bool t2 = (initTerm != 0);
    auto w2 = static_cast<NetTerminationReason>(initWhy);
    bool r2 = ReadNetTransportClientSessionTerminated(hasCh != 0, amBot != 0, dropped != 0, t2, w2);
    out.Int("term_ret", r2 ? 1 : 0);
    out.Int("term_state", t2 ? 1 : 0);
    out.Int("term_why", static_cast<int64_t>(static_cast<int32_t>(w2)));
}

void RunNetTransportPlayerQueuePolicy(Cursor& cur, Oracle::Dump& out)
{
    int32_t count = 0;
    if (!cur.ReadI32(count) || count < 0 || count > 64)
    {
        return;
    }
    AutoArray<CreatePlayerInfo> list;
    for (int32_t i = 0; i < count; ++i)
    {
        int32_t id = 0;
        if (!cur.ReadI32(id))
        {
            return;
        }
        CreatePlayerInfo info{};
        info.player = id;
        list.Add(info);
    }
    int32_t target = 0;
    if (!cur.ReadI32(target))
    {
        return;
    }
    out.Int("found_idx", FindNetTransportPendingCreatePlayer(list, target));
}
} // namespace

ORACLE_OP(ui_net_r10)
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
            RunControlsConfig(cur, out);
            break;
        case 1:
            RunContextControlsConfig(cur, out);
            break;
        case 2:
            RunNetTransportAddress(cur, out);
            break;
        case 3:
            RunNetTransportClientSession(cur, out);
            break;
        case 4:
            RunNetTransportPlayerQueuePolicy(cur, out);
            break;
    }
}