#include "Oracle.hpp"

#include <Poseidon/Network/NetTransportSessionPacketState.hpp>
#include <Poseidon/Network/NetTransportTermination.hpp>
#include <Poseidon/UI/Settings/AspectRatio.hpp>
#include <Poseidon/UI/Settings/ViewDistance.hpp>

namespace Poseidon::AspectRatio
{
void ApplyCenteredUiBand(Settings& settings, float targetRatio, int viewportWidth, int viewportHeight);
}

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <optional>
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

void SettingsToArray(const AspectRatio::Settings& s, float out[10])
{
    out[0] = s.leftFOV;
    out[1] = s.topFOV;
    out[2] = s.uiTopLeftX;
    out[3] = s.uiTopLeftY;
    out[4] = s.uiBottomRightX;
    out[5] = s.uiBottomRightY;
    out[6] = s.worldLeft;
    out[7] = s.worldTop;
    out[8] = s.worldRight;
    out[9] = s.worldBottom;
}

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

void RunAspectBasic(Cursor& cur, Oracle::Dump& out)
{
    float ratio = 0.0f, targetRatio = 0.0f, tol = 0.0f;
    int32_t w = 0, h = 0, clampI = 0, presetI = 0;
    if (!cur.ReadF32(ratio) || !cur.ReadI32(w) || !cur.ReadI32(h) || !cur.ReadI32(clampI) ||
        !cur.ReadF32(targetRatio) || !cur.ReadI32(presetI) || !cur.ReadF32(tol))
    {
        return;
    }

    const auto clamp =
        (clampI >= 0 && clampI <= 2) ? static_cast<AspectRatio::UltrawideClamp>(clampI) : AspectRatio::ClampOff;
    const auto preset =
        (presetI >= 0 && presetI < AspectRatio::Count) ? static_cast<AspectRatio::Preset>(presetI) : AspectRatio::Auto;

    out.Float("sanitized", AspectRatio::SanitizeRatio(ratio));
    out.Float("dim_ratio", AspectRatio::RatioFromDimensions(w, h));
    out.Float("clamp_ratio", AspectRatio::RatioForClamp(clamp));
    int sw = 0, sh = 0;
    AspectRatio::SuggestDimensions(ratio, sw, sh);
    out.Int("sug_w", sw);
    out.Int("sug_h", sh);
    AspectRatio::Settings built = AspectRatio::BuildSettingsForRatio(ratio);
    float vals[10];
    SettingsToArray(built, vals);
    out.Floats("built", vals, 10);
    AspectRatio::ApplyCenteredUiBand(built, targetRatio, w, h);
    SettingsToArray(built, vals);
    out.Floats("band", vals, 10);
    out.Int("matches", AspectRatio::MatchesPreset(ratio, preset, tol) ? 1 : 0);
    out.Float("pillar_w", AspectRatio::LateralPillarboxWidth(w, h));
}

void RunAspectPolicy(Cursor& cur, Oracle::Dump& out)
{
    int32_t w = 0, h = 0, styleI = 0, clampI = 0, presetI = 0;
    float customRatio = 0.0f;
    if (!cur.ReadI32(w) || !cur.ReadI32(h) || !cur.ReadI32(styleI) || !cur.ReadI32(clampI) || !cur.ReadI32(presetI) ||
        !cur.ReadF32(customRatio))
    {
        return;
    }

    AspectRatio::PolicyInput pin{};
    pin.viewportWidth = w;
    pin.viewportHeight = h;
    pin.style = (styleI == 1) ? AspectRatio::Legacy : AspectRatio::Modern;
    pin.ultrawideClamp =
        (clampI >= 0 && clampI <= 2) ? static_cast<AspectRatio::UltrawideClamp>(clampI) : AspectRatio::ClampOff;
    const auto preset =
        (presetI >= 0 && presetI < AspectRatio::Count) ? static_cast<AspectRatio::Preset>(presetI) : AspectRatio::Auto;

    const AspectRatio::PolicyResult p = AspectRatio::ResolvePolicy(pin);
    out.Float("vp_ratio", p.viewportRatio);
    out.Float("eff_ratio", p.effectiveRatio);
    float vals[10];
    SettingsToArray(p.settings, vals);
    out.Floats("policy", vals, 10);

    AspectRatio::Settings legacy{};
    const AspectRatio::Settings rs = AspectRatio::ResolveSettings(preset, w, h, legacy, customRatio);
    SettingsToArray(rs, vals);
    out.Floats("resolved", vals, 10);
    out.Int("inferred", static_cast<int64_t>(AspectRatio::InferPresetFromSettings(rs)));
}

void RunAspectLive(Cursor& cur, Oracle::Dump& out)
{
    int32_t w = 0, h = 0, styleI = 0, clampI = 0;
    uint8_t ov = 0, pillar = 0, hud = 0, manual = 0;
    float rl = 0.0f, rt = 0.0f, rr = 0.0f, rb = 0.0f;
    if (!cur.ReadI32(w) || !cur.ReadI32(h) || !cur.ReadU8(ov) || !cur.ReadI32(styleI) || !cur.ReadI32(clampI) ||
        !cur.ReadU8(pillar) || !cur.ReadU8(hud) || !cur.ReadU8(manual) || !cur.ReadF32(rl) || !cur.ReadF32(rt) ||
        !cur.ReadF32(rr) || !cur.ReadF32(rb))
    {
        return;
    }

    AspectRatio::LiveControls c{};
    c.overrideEnabled = ov != 0;
    c.style = (styleI == 1) ? AspectRatio::Legacy : AspectRatio::Modern;
    c.clamp = (clampI >= 0 && clampI <= 2) ? static_cast<AspectRatio::UltrawideClamp>(clampI) : AspectRatio::ClampOff;
    c.pillarbox = pillar != 0;
    c.hudClamp = hud != 0;
    c.manualRect = manual != 0;
    c.rectL = rl;
    c.rectT = rt;
    c.rectR = rr;
    c.rectB = rb;

    const AspectRatio::Settings s = AspectRatio::ResolveLive(c, w, h);
    float vals[10];
    SettingsToArray(s, vals);
    out.Floats("live", vals, 10);
}

void RunViewDistance(Cursor& cur, Oracle::Dump& out)
{
    float pref = 0.0f, mView = 0.0f, deriveIn = 0.0f;
    uint8_t respectU = 0, hasMU = 0;
    ViewDistanceLimits limits{};
    if (!cur.ReadF32(pref) || !cur.ReadU8(respectU) || !cur.ReadU8(hasMU) || !cur.ReadF32(mView) ||
        !cur.ReadF32(limits.minView) || !cur.ReadF32(limits.maxView) || !cur.ReadF32(limits.minObject) ||
        !cur.ReadF32(limits.objectCap) || !cur.ReadF32(limits.minShadow) || !cur.ReadF32(limits.shadowCap) ||
        !cur.ReadF32(limits.objectRatio) || !cur.ReadF32(limits.shadowRatio) || !cur.ReadF32(deriveIn))
    {
        return;
    }

    const bool respect = respectU != 0;
    const std::optional<float> mission = (hasMU != 0) ? std::optional<float>(mView) : std::nullopt;

    out.Float("eff", ViewDistanceResolver::EffectiveView(pref, respect, mission, limits));
    const ViewDistances der = ViewDistanceResolver::Derive(deriveIn, limits);
    const float derVals[3] = {der.view, der.objects, der.shadows};
    out.Floats("derived", derVals, 3);
    const ViewDistances res = ViewDistanceResolver::Resolve(pref, respect, mission, limits);
    const float resVals[3] = {res.view, res.objects, res.shadows};
    out.Floats("resolved", resVals, 3);
}

void RunSessionPacketState(Cursor& cur, Oracle::Dump& out)
{
    int32_t va = 0, vr = 0, maxp = 0, state = 0, d1 = 0, d2 = 0;
    uint8_t eqU = 0, pwU = 0;
    uint16_t port = 0;
    std::string sessionName, modStr, verTag, missionStr;
    if (!cur.ReadI32(va) || !cur.ReadI32(vr) || !cur.ReadU8(eqU) || !cur.ReadI32(maxp) || !cur.ReadU8(pwU) ||
        !cur.ReadU16(port) || !cur.ReadString(sessionName) || !cur.ReadString(modStr) || !cur.ReadString(verTag) ||
        !cur.ReadI32(state) || !cur.ReadString(missionStr) || !cur.ReadI32(d1) || !cur.ReadI32(d2))
    {
        return;
    }

    SessionPacket pkt{};
    pkt.actualVersion = 10;
    pkt.requiredVersion = 9;
    pkt.gameState = 3;
    pkt.maxPlayers = 16;
    pkt.numPlayers = 5;
    pkt.password = 1;
    pkt.port = 2302;
    pkt.equalModRequired = 1;
    std::memset(pkt.name, 0xAA, sizeof(pkt.name));
    std::memset(pkt.mission, 0xBB, sizeof(pkt.mission));
    std::memset(pkt.mod, 0xCC, sizeof(pkt.mod));
    std::memset(pkt.versionTag, 0xDD, sizeof(pkt.versionTag));

    ResetNetTransportSessionPacket(pkt);
    out.Int("rst_av", pkt.actualVersion);
    out.Int("rst_rv", pkt.requiredVersion);
    out.Int("rst_gs", pkt.gameState);
    out.Int("rst_mp", pkt.maxPlayers);
    out.Int("rst_np", pkt.numPlayers);
    out.Int("rst_pw", pkt.password);
    out.Int("rst_port", pkt.port);
    out.Int("rst_eq", pkt.equalModRequired);
    out.Int("rst_b0", static_cast<uint8_t>(pkt.name[0]));
    out.Int("rst_m0", static_cast<uint8_t>(pkt.mission[0]));
    out.Int("rst_d0", static_cast<uint8_t>(pkt.mod[0]));
    out.Int("rst_v0", static_cast<uint8_t>(pkt.versionTag[0]));

    std::memset(pkt.name, 0x11, sizeof(pkt.name));
    std::memset(pkt.mission, 0x22, sizeof(pkt.mission));
    std::memset(pkt.mod, 0x33, sizeof(pkt.mod));
    std::memset(pkt.versionTag, 0x44, sizeof(pkt.versionTag));

    MPVersionInfo ver{};
    ver.versionActual = va;
    ver.versionRequired = vr;
    std::strncpy(ver.mod, modStr.c_str(), sizeof(ver.mod) - 1);
    std::strncpy(ver.versionTag, verTag.c_str(), sizeof(ver.versionTag) - 1);

    InitializeNetTransportSessionPacket(pkt, ver, eqU != 0, maxp, pwU != 0, port, sessionName.c_str());
    out.Int("ini_av", pkt.actualVersion);
    out.Int("ini_rv", pkt.requiredVersion);
    out.Int("ini_gs", pkt.gameState);
    out.Int("ini_mp", pkt.maxPlayers);
    out.Int("ini_np", pkt.numPlayers);
    out.Int("ini_pw", pkt.password);
    out.Int("ini_port", pkt.port);
    out.Int("ini_eq", pkt.equalModRequired);
    out.Text("ini_name_hex", HexString(pkt.name, sizeof(pkt.name)));
    out.Int("ini_mission0", static_cast<uint8_t>(pkt.mission[0]));
    out.Text("ini_mod_hex", HexString(pkt.mod, sizeof(pkt.mod)));
    out.Text("ini_vtag_hex", HexString(pkt.versionTag, sizeof(pkt.versionTag)));

    std::memset(pkt.mission, 0x55, sizeof(pkt.mission));
    UpdateNetTransportSessionPacketDescription(pkt, state, missionStr.c_str());
    out.Int("upd_gs", pkt.gameState);
    out.Text("upd_mission_hex", HexString(pkt.mission, sizeof(pkt.mission)));

    ApplyNetTransportSessionPlayerDelta(pkt, d1);
    out.Int("d1_np", pkt.numPlayers);
    ApplyNetTransportSessionPlayerDelta(pkt, d2);
    out.Int("d2_np", pkt.numPlayers);
}

void RunTermination(Cursor& cur, Oracle::Dump& out)
{
    uint32_t reason = 0;
    std::string raw;
    if (!cur.ReadU32(reason) || !cur.ReadString(raw))
    {
        return;
    }
    const TerminateSessionPacket pkt =
        BuildNetTransportTerminateSessionPacket(static_cast<NetTerminationReason>(reason));
    uint8_t bytes[8]{};
    std::memcpy(bytes, &pkt, sizeof(bytes));
    out.Text("pkt_hex", HexString(bytes, sizeof(bytes)));
    out.Int("parsed_built", static_cast<int64_t>(ParseNetTransportTerminateReason(bytes, sizeof(bytes))));
    out.Int("parsed_raw", static_cast<int64_t>(ParseNetTransportTerminateReason(raw.data(), raw.size())));
}
} // namespace

ORACLE_OP(ui_net_r6)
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
            RunAspectBasic(cur, out);
            break;
        case 1:
            RunAspectPolicy(cur, out);
            break;
        case 2:
            RunAspectLive(cur, out);
            break;
        case 3:
            RunViewDistance(cur, out);
            break;
        case 4:
            RunSessionPacketState(cur, out);
            break;
        case 5:
            RunTermination(cur, out);
            break;
    }
}
