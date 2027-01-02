#include "Oracle.hpp"

#include <Poseidon/Network/NetTransportClientHandshake.hpp>
#include <Poseidon/Network/NetTransportEnumRequest.hpp>
#include <Poseidon/Network/NetTransportEnumResponse.hpp>
#include <Poseidon/UI/Settings/GraphicsConfig.hpp>
#include <Poseidon/UI/Settings/MouseConfig.hpp>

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
        uint32_t v = 0;
        std::memcpy(&v, _data + _pos, 4);
        _pos += 4;
        out = static_cast<int32_t>(v);
        return true;
    }

    bool ReadU32(uint32_t& out)
    {
        int32_t v = 0;
        if (!ReadI32(v))
        {
            return false;
        }
        out = static_cast<uint32_t>(v);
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
        uint32_t bits = 0;
        if (!ReadU32(bits))
        {
            return false;
        }
        std::memcpy(&out, &bits, 4);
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

struct DummyGraphicsEnv final : GraphicsConfig::Environment
{
    int GetSystemRamMB() const override { return 0; }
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

std::string U64Hex(uint64_t v)
{
    char buf[17];
    std::snprintf(buf, sizeof(buf), "%016llx", static_cast<unsigned long long>(v));
    return std::string(buf, 16);
}

std::string F64Hex(double v)
{
    uint64_t bits = 0;
    std::memcpy(&bits, &v, sizeof(bits));
    return U64Hex(bits);
}

float CanonF32(float v)
{
    if (v != v)
    {
        uint32_t qnan = 0x7fc00000u;
        float out = 0.0f;
        std::memcpy(&out, &qnan, sizeof(out));
        return out;
    }
    return v;
}

void RunMouseConfig(Cursor& cur, Oracle::Dump& out)
{
    float ls = 0.0f, lbs = 0.0f, nbs = 0.0f;
    float sx = 0.0f, sy = 0.0f, bs = 0.0f, sm = 0.0f, ae = 0.0f, mcs = 0.0f;
    int32_t mdpi = 0, rdpi = 0;
    uint8_t ext = 0;
    if (!cur.ReadF32(ls) || !cur.ReadF32(lbs) || !cur.ReadF32(nbs) || !cur.ReadF32(sx) || !cur.ReadF32(sy) ||
        !cur.ReadF32(bs) || !cur.ReadI32(mdpi) || !cur.ReadI32(rdpi) || !cur.ReadF32(sm) || !cur.ReadF32(ae) ||
        !cur.ReadF32(mcs) || !cur.ReadU8(ext))
    {
        return;
    }

    out.Float("mig", CanonF32(MouseConfig::MigrateSensitivity(ls, lbs, nbs)));
    MouseConfig cfg{};
    cfg.sensitivityX = sx;
    cfg.sensitivityY = sy;
    cfg.baseScale = bs;
    cfg.mouseDpi = mdpi;
    cfg.referenceDpi = rdpi;
    cfg.smoothing = sm;
    cfg.accelExponent = ae;
    cfg.menuCursorScale = mcs;
    cfg.extendedRange = ext != 0;

    out.Int("changed", cfg.Normalize() ? 1 : 0);
    const float floats[6] = {cfg.sensitivityX, cfg.sensitivityY,  cfg.baseScale,
                             cfg.smoothing,    cfg.accelExponent, cfg.menuCursorScale};
    out.Floats("floats", floats, 6);
    out.Int("mdpi", cfg.mouseDpi);
    out.Int("rdpi", cfg.referenceDpi);
}

void RunGraphicsConfig(Cursor& cur, Oracle::Dump& out)
{
    int32_t refreshHz = 0, ver = 0, fpsMig = 0, ramMB = 0, presetApply = 0;
    int32_t qp = 0, td = 0, ol = 0, sq = 0, pq = 0, vsync = 0, fps = 0, msaa = 0;
    float gammaMig = 0.0f, rs = 0.0f, bri = 0.0f, gam = 0.0f;
    if (!cur.ReadI32(refreshHz) || !cur.ReadI32(ver) || !cur.ReadF32(gammaMig) || !cur.ReadI32(fpsMig) ||
        !cur.ReadI32(ramMB) || !cur.ReadI32(presetApply) || !cur.ReadI32(qp) || !cur.ReadI32(td) || !cur.ReadI32(ol) ||
        !cur.ReadI32(sq) || !cur.ReadI32(pq) || !cur.ReadI32(vsync) || !cur.ReadI32(fps) || !cur.ReadF32(rs) ||
        !cur.ReadI32(msaa) || !cur.ReadF32(bri) || !cur.ReadF32(gam))
    {
        return;
    }

    out.Int("cap_for_hz", GraphicsConfig::FpsCapForRefreshRate(refreshHz));

    GraphicsConfig mig{};
    mig.version = ver;
    mig.gamma = gammaMig;
    mig.fpsCap = fpsMig;
    out.Int("mig_ret", mig.Migrate(refreshHz) ? 1 : 0);
    out.Int("mig_ver", mig.version);
    out.Float("mig_gamma", mig.gamma);
    out.Int("mig_fps", mig.fpsCap);

    out.Int("ram_preset", static_cast<int32_t>(GraphicsConfig::PickPresetFromRam(ramMB)));

    GraphicsConfig app{};
    app.terrainDetail = static_cast<GraphicsConfig::Tier>(td);
    app.objectLod = static_cast<GraphicsConfig::Tier>(ol);
    app.shadowQuality = static_cast<GraphicsConfig::Tier>(sq);
    app.particlesQuality = static_cast<GraphicsConfig::Tier>(pq);
    app.ApplyPresetToTiers(static_cast<GraphicsConfig::Preset>(presetApply));
    out.Int("app_t", static_cast<int32_t>(app.terrainDetail));
    out.Int("app_o", static_cast<int32_t>(app.objectLod));
    out.Int("app_s", static_cast<int32_t>(app.shadowQuality));
    out.Int("app_p", static_cast<int32_t>(app.particlesQuality));
    out.Int("derived_app", static_cast<int32_t>(app.DerivePresetFromTiers()));

    GraphicsConfig cfg{};
    cfg.qualityPreset = static_cast<GraphicsConfig::Preset>(qp);
    cfg.terrainDetail = static_cast<GraphicsConfig::Tier>(td);
    cfg.objectLod = static_cast<GraphicsConfig::Tier>(ol);
    cfg.shadowQuality = static_cast<GraphicsConfig::Tier>(sq);
    cfg.particlesQuality = static_cast<GraphicsConfig::Tier>(pq);
    cfg.vsync = static_cast<GraphicsConfig::VsyncMode>(vsync);
    cfg.fpsCap = fps;
    cfg.renderScale = rs;
    cfg.msaaSamples = msaa;
    cfg.brightness = bri;
    cfg.gamma = gam;
    DummyGraphicsEnv env;
    out.Int("norm_ret", cfg.Normalize(env) ? 1 : 0);
    out.Int("n_qp", static_cast<int32_t>(cfg.qualityPreset));
    out.Int("n_td", static_cast<int32_t>(cfg.terrainDetail));
    out.Int("n_ol", static_cast<int32_t>(cfg.objectLod));
    out.Int("n_sq", static_cast<int32_t>(cfg.shadowQuality));
    out.Int("n_pq", static_cast<int32_t>(cfg.particlesQuality));
    out.Int("n_vsync", static_cast<int32_t>(cfg.vsync));
    out.Int("n_fps", cfg.fpsCap);
    out.Int("n_msaa", cfg.msaaSamples);
    const float floats[3] = {cfg.renderScale, cfg.brightness, cfg.gamma};
    out.Floats("n_floats", floats, 3);
}

void RunHandshake(Cursor& cur, Oracle::Dump& out)
{
    uint64_t now = 0, waitNow = 0;
    int32_t ackIn = 0, pktRes = 0, pktPno = 0;
    if (!cur.ReadU64(now) || !cur.ReadU64(waitNow) || !cur.ReadI32(ackIn) || !cur.ReadI32(pktRes) ||
        !cur.ReadI32(pktPno))
    {
        return;
    }

    const unsigned64 timeout = ComputeNetTransportHandshakeTimeout(now);
    out.Text("timeout_hex", U64Hex(timeout));
    const unsigned64 retry = ComputeNetTransportHandshakeNextRetry(now);
    out.Text("retry_hex", U64Hex(retry));
    out.Text("elapsed_hex", F64Hex(ComputeNetTransportHandshakeElapsedSeconds(waitNow, timeout)));
    out.Int("cont_wait", ShouldContinueNetTransportHandshakeWait(ackIn, waitNow, timeout) ? 1 : 0);

    int ack = ackIn;
    int pno = -999;
    AckPlayerPacket pkt{};
    pkt.result = pktRes;
    pkt.playerNo = pktPno;
    out.Int("applied", TryApplyNetTransportAckPlayer(pkt, ack, pno) ? 1 : 0);
    out.Int("ack_after", ack);
    out.Int("pno_after", pno);
    out.Int("resolved", static_cast<int64_t>(ResolveNetTransportHandshakeResult(ack)));
}

void RunEnumRequest(Cursor& cur, Oracle::Dump& out)
{
    uint16_t firstPort = 0;
    int32_t magicApp = 0;
    if (!cur.ReadU16(firstPort) || !cur.ReadI32(magicApp))
    {
        return;
    }
    const NetTransportEnumPortList ports = BuildNetTransportEnumPortList(firstPort);
    uint8_t portBytes[NetTransportEnumPortsToTry * 2]{};
    for (size_t i = 0; i < ports.size(); ++i)
    {
        std::memcpy(portBytes + i * 2, &ports[i], 2);
    }
    out.Text("ports_hex", HexString(portBytes, sizeof(portBytes)));
    const EnumPacket req = BuildNetTransportEnumRequest(magicApp);
    uint8_t reqBytes[sizeof(EnumPacket)]{};
    std::memcpy(reqBytes, &req, sizeof(reqBytes));
    out.Text("req_hex", HexString(reqBytes, sizeof(reqBytes)));
}

void RunEnumResponse(Cursor& cur, Oracle::Dump& out)
{
    uint32_t magic = 0, req = 0;
    int32_t numPlayers = 0, checkLen = 0;
    std::string raw;
    uint64_t recvT = 0, reqT = 0;
    if (!cur.ReadU32(magic) || !cur.ReadU32(req) || !cur.ReadI32(numPlayers) || !cur.ReadI32(checkLen) ||
        !cur.ReadString(raw) || !cur.ReadU64(recvT) || !cur.ReadU64(reqT))
    {
        return;
    }

    const size_t chk = checkLen > 0 ? static_cast<size_t>(checkLen) : 0;
    out.Int("size_ok", IsNetTransportEnumResponseSize(chk) ? 1 : 0);

    SessionPacket base{};
    const size_t copyLen = raw.size() < sizeof(SessionPacket) ? raw.size() : sizeof(SessionPacket);
    if (copyLen > 0)
    {
        std::memcpy(&base, raw.data(), copyLen);
    }
    const SessionPacket built = BuildNetTransportEnumResponse(base, magic, req, numPlayers);
    out.Text("built_hex", HexString(&built, sizeof(built)));

    NetTransportEnumResponseData resp{};
    std::memset(&resp.packet, 0xAA, sizeof(resp.packet));
    std::memset(resp.mod, 0xBB, sizeof(resp.mod));
    std::memset(resp.versionTag, 0xCC, sizeof(resp.versionTag));
    resp.equalModRequired = true;
    const bool parsed = TryParseNetTransportEnumResponse(raw.data(), raw.size(), resp);
    out.Int("parsed", parsed ? 1 : 0);
    if (parsed)
    {
        out.Text("pkt_hex", HexString(&resp.packet, sizeof(resp.packet)));
        out.Text("mod_hex", HexString(resp.mod, sizeof(resp.mod)));
        out.Text("vtag_hex", HexString(resp.versionTag, sizeof(resp.versionTag)));
        out.Int("eq_mod", resp.equalModRequired ? 1 : 0);
    }

    out.Int("ping_ms", static_cast<int64_t>(ComputeNetTransportEnumPingMs(recvT, reqT)));
}
} // namespace

ORACLE_OP(ui_net_r7)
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
            RunMouseConfig(cur, out);
            break;
        case 1:
            RunGraphicsConfig(cur, out);
            break;
        case 2:
            RunHandshake(cur, out);
            break;
        case 3:
            RunEnumRequest(cur, out);
            break;
        case 4:
            RunEnumResponse(cur, out);
            break;
    }
}
