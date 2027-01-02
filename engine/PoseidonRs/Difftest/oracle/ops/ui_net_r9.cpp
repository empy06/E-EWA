#include "Oracle.hpp"

#include <Poseidon/Network/NetTransportSessionCatalog.hpp>
#include <Poseidon/Network/RateLimit.hpp>
#include <Poseidon/Network/WireBounds.hpp>
#include <Poseidon/UI/Settings/DisplayStartupOverrides.hpp>
#include <Poseidon/UI/Settings/GameSettingsConfig.hpp>

#include <cstdint>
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

    bool ReadI64(int64_t& out)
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
        if (_pos + 4 > _size)
        {
            return false;
        }
        std::memcpy(&out, _data + _pos, 4);
        _pos += 4;
        return true;
    }

    bool ReadF64(double& out)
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

void RunDisplayStartupOverrides(Cursor& cur, Oracle::Dump& out)
{
    uint8_t explicitFlag = 0, hasWm = 0, hasRw = 0, hasRh = 0;
    int32_t wm = 0, rw = 0, rh = 0, dw = 0, dh = 0, cfgWm = 0, cfgRw = 0, cfgRh = 0;
    if (!cur.ReadU8(explicitFlag) || !cur.ReadU8(hasWm) || !cur.ReadI32(wm) || !cur.ReadU8(hasRw) || !cur.ReadI32(rw) ||
        !cur.ReadU8(hasRh) || !cur.ReadI32(rh) || !cur.ReadI32(dw) || !cur.ReadI32(dh) || !cur.ReadI32(cfgWm) ||
        !cur.ReadI32(cfgRw) || !cur.ReadI32(cfgRh))
    {
        return;
    }

    DisplayStartupOverrideRequest req;
    req.windowFlagExplicit = (explicitFlag != 0);
    if (hasWm != 0)
        req.windowMode = static_cast<DisplayConfig::WindowMode>(wm);
    if (hasRw != 0)
        req.resolutionWidth = rw;
    if (hasRh != 0)
        req.resolutionHeight = rh;
    req.defaultWindowWidth = dw;
    req.defaultWindowHeight = dh;

    const DisplayStartupOverrides ov = BuildDisplayStartupOverrides(req);
    out.Int("has_wm", ov.windowMode.has_value() ? 1 : 0);
    out.Int("ov_wm", ov.windowMode ? static_cast<int32_t>(*ov.windowMode) : 0);
    out.Int("has_rw", ov.resolutionWidth.has_value() ? 1 : 0);
    out.Int("ov_rw", ov.resolutionWidth.value_or(0));
    out.Int("has_rh", ov.resolutionHeight.has_value() ? 1 : 0);
    out.Int("ov_rh", ov.resolutionHeight.value_or(0));

    DisplayConfig cfg{};
    cfg.windowMode = static_cast<DisplayConfig::WindowMode>(cfgWm);
    cfg.resolutionWidth = cfgRw;
    cfg.resolutionHeight = cfgRh;
    const bool changed = ApplyDisplayStartupOverrides(cfg, ov);
    out.Int("changed", changed ? 1 : 0);
    out.Int("cfg_wm", static_cast<int32_t>(cfg.windowMode));
    out.Int("cfg_rw", cfg.resolutionWidth);
    out.Int("cfg_rh", cfg.resolutionHeight);
}

void RunClampViewDistance(Cursor& cur, Oracle::Dump& out)
{
    float d = 0.0f;
    if (!cur.ReadF32(d))
    {
        return;
    }
    out.Float("clamped", ClampPreferredViewDistance(d));
}

void RunTokenBucket(Cursor& cur, Oracle::Dump& out)
{
    double rate = 0.0, burst = 0.0;
    int32_t count = 0;
    if (!cur.ReadF64(rate) || !cur.ReadF64(burst) || !cur.ReadI32(count) || count < 0 || count > 64)
    {
        return;
    }
    RateLimit::TokenBucket bucket;
    bucket.configure(rate, burst);
    int64_t mask = 0;
    for (int32_t i = 0; i < count; ++i)
    {
        uint32_t t = 0;
        if (!cur.ReadU32(t))
        {
            return;
        }
        if (bucket.tryConsume(t))
        {
            mask |= (int64_t{1} << i);
        }
    }
    out.Int("mask", mask);
    int64_t tokenBits = 0;
    std::memcpy(&tokenBits, &bucket.tokens, sizeof(tokenBits));
    out.Int("tokens", tokenBits);
    out.Int("last_ms", static_cast<int64_t>(bucket.lastMs));
    out.Int("init", bucket.initialized ? 1 : 0);
}

void RunWireBounds(Cursor& cur, Oracle::Dump& out)
{
    int32_t cnt = 0, cap = 0, a = 0, elem = 0, off = 0, span = 0;
    uint32_t serial = 0, lo = 0, hi = 0;
    int64_t sspan = 0;
    int32_t totSz = 0, totSeg = 0, curSeg = 0, segOff = 0, segSz = 0, maxLen = 0;
    std::string ident;
    if (!cur.ReadI32(cnt) || !cur.ReadI32(cap) || !cur.ReadI32(a) || !cur.ReadI32(elem) || !cur.ReadI32(off) ||
        !cur.ReadI32(span) || !cur.ReadU32(serial) || !cur.ReadU32(lo) || !cur.ReadU32(hi) || !cur.ReadI64(sspan) ||
        !cur.ReadI32(totSz) || !cur.ReadI32(totSeg) || !cur.ReadI32(curSeg) || !cur.ReadI32(segOff) ||
        !cur.ReadI32(segSz) || !cur.ReadString(ident) || !cur.ReadI32(maxLen))
    {
        return;
    }

    out.Int("valid_count", WireBounds::ValidCount(cnt, cap) ? 1 : 0);
    out.Int("valid_len", WireBounds::ValidLength(cnt, cap) ? 1 : 0);
    out.Int("mul_fits", WireBounds::MulFitsInt(a, elem) ? 1 : 0);
    out.Int("range_ok", WireBounds::RangeInBounds(off, span, a) ? 1 : 0);
    out.Int("trailing", WireBounds::TrailingElementCount(a, off, elem));
    out.Int("serial_ok", WireBounds::SerialWithinSpan(serial, lo, hi, sspan) ? 1 : 0);
    out.Int("decode_ok", WireBounds::DecodeCountFits(cnt, a) ? 1 : 0);
    out.Int("seg_ok", WireBounds::SegmentInBounds(totSz, totSeg, curSeg, segOff, segSz) ? 1 : 0);
    out.Int("ident_ok", WireBounds::ValidIdentifier(ident.c_str(), maxLen) ? 1 : 0);
}

void RunSessionCatalog(Cursor& cur, Oracle::Dump& out)
{
    int32_t count = 0;
    if (!cur.ReadI32(count) || count < 0 || count > MaxNetTransportSessions)
    {
        return;
    }
    NetTransportSessionCatalog catalog;
    for (int32_t i = 0; i < count; ++i)
    {
        uint32_t ip = 0, lt = 0;
        uint16_t port = 0;
        if (!cur.ReadU32(ip) || !cur.ReadU16(port) || !cur.ReadU32(lt))
        {
            return;
        }
        const int idx = catalog.Add();
        if (idx >= 0)
        {
            catalog[idx].ip = ip;
            catalog[idx].port = port;
            catalog[idx].lastTime = lt;
        }
    }

    uint32_t qIp = 0, nowS = 0, minRetry = 0, maxAge = 0, oldPing = 0, newPing = 0;
    uint16_t qPort = 0, interval = 0;
    int32_t toTry = 0;
    if (!cur.ReadU32(qIp) || !cur.ReadU16(qPort) || !cur.ReadU16(interval) || !cur.ReadI32(toTry) ||
        !cur.ReadU32(nowS) || !cur.ReadU32(minRetry) || !cur.ReadU32(maxAge) || !cur.ReadU32(oldPing) ||
        !cur.ReadU32(newPing))
    {
        return;
    }

    out.Int("find_idx", catalog.FindByEndpoint(qIp, qPort));
    out.Int("has_recent", catalog.HasRecentPortCandidate(qIp, qPort, interval, toTry, nowS, minRetry) ? 1 : 0);
    int64_t expiredMask = 0;
    for (int i = 0; i < catalog.Size(); ++i)
    {
        if ((nowS - catalog[i].lastTime) > maxAge)
        {
            expiredMask |= (int64_t{1} << i);
        }
    }
    out.Int("expired_mask", expiredMask);
    out.Int("ping_ema", static_cast<int64_t>((3 * oldPing + newPing + 2) >> 2));
}
} // namespace

ORACLE_OP(ui_net_r9)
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
            RunDisplayStartupOverrides(cur, out);
            break;
        case 1:
            RunClampViewDistance(cur, out);
            break;
        case 2:
            RunTokenBucket(cur, out);
            break;
        case 3:
            RunWireBounds(cur, out);
            break;
        case 4:
            RunSessionCatalog(cur, out);
            break;
    }
}
