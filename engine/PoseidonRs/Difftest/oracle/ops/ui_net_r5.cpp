#include "Oracle.hpp"

#include <Poseidon/Foundation/Strings/Mbcs.hpp>
#include <Poseidon/Foundation/Strings/RString.hpp>
#include <Poseidon/Input/InputDeviceConstants.hpp>
#include <Poseidon/Network/NetTransport.hpp>
#include <Poseidon/UI/Controls/HtmlTextWrap.hpp>

#include <algorithm>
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

void RunWrap(Cursor& cur, Oracle::Dump& out)
{
    float lineWidth = 0.0f;
    std::string text;
    if (!cur.ReadF32(lineWidth) || !cur.ReadString(text))
    {
        return;
    }
    const RString r(text.c_str(), static_cast<int>(text.size()));
    const auto breaks = HtmlTextWrap::ComputeWrapBreaks(
        r, lineWidth, [](RString ch) { return HtmlTextWrap::IsWrapWhitespace(ch, ch.GetLength()) ? 0.5f : 1.0f; });
    out.Int("count", static_cast<int64_t>(breaks.size()));
    for (size_t i = 0; i < breaks.size(); ++i)
    {
        out.Int("b" + std::to_string(i), static_cast<int64_t>(breaks[i]));
    }
}

void RunScroll(Cursor& cur, Oracle::Dump& out)
{
    int32_t idc = 0, kind = 0, inner = 0, offset = 0, outszI = 0;
    uint8_t disabledU = 0, marqueeU = 0;
    uint32_t elapsed = 0;
    std::string text;
    if (!cur.ReadI32(idc) || !cur.ReadI32(kind) || !cur.ReadU8(disabledU) || !cur.ReadI32(inner) ||
        !cur.ReadU8(marqueeU) || !cur.ReadU32(elapsed) || !cur.ReadI32(offset) || !cur.ReadI32(outszI) ||
        !cur.ReadString(text))
    {
        return;
    }
    const bool disabled = disabledU != 0;
    const bool marquee = marqueeU != 0;
    const size_t outsz = static_cast<size_t>(std::clamp(outszI, 1, 256));
    inner = std::clamp(inner, 0, 128);

    const int kVisibleSlots = 9;
    const uint32_t kPauseMs = 1000;
    const uint32_t kScrollPeriodMs = 100;
    const int kMarqueeSepLen = 1;

    const int slot = (idc < 500 || idc >= 500 + kVisibleSlots * 10) ? -1 : (idc - 500) / 10;
    const bool focus = kind != 4;
    const bool adjust = !disabled && (kind == 0 || kind == 1 || kind == 2);
    const bool action = (kind == 5) && !disabled;
    const bool binding = (kind == 6) && !disabled;
    const int len = CountUtf8Codepoints(text.c_str());

    int mOff = 0;
    if (len > 0)
    {
        const int wrapLen = len + kMarqueeSepLen;
        const uint32_t scrollMs = static_cast<uint32_t>(wrapLen) * kScrollPeriodMs;
        const uint32_t cycleMs = kPauseMs + scrollMs;
        const uint32_t t = elapsed % cycleMs;
        mOff = (t < kPauseMs) ? 0 : static_cast<int>((t - kPauseMs) / kScrollPeriodMs);
    }

    out.Int("slot", slot);
    out.Int("focus", focus ? 1 : 0);
    out.Int("adjust", adjust ? 1 : 0);
    out.Int("action", action ? 1 : 0);
    out.Int("binding", binding ? 1 : 0);
    out.Int("utf8_len", len);
    out.Int("marquee_off", mOff);

    auto fmtTrunc = [&](const char* val, char* dst, size_t dstSz)
    {
        if (CountUtf8Codepoints(val) <= inner)
        {
            snprintf(dst, dstSz, "%s", val);
            return;
        }
        const char* end = Utf8AdvanceCodepoints(val, inner);
        size_t nbytes = static_cast<size_t>(end - val);
        if (nbytes >= dstSz)
            nbytes = dstSz - 1;
        std::memcpy(dst, val, nbytes);
        dst[nbytes] = '\0';
    };

    auto fmtMarquee = [&](const char* val, int off, char* dst, size_t dstSz)
    {
        const int valCpCount = CountUtf8Codepoints(val);
        int wrapLen = valCpCount + kMarqueeSepLen;
        if (wrapLen <= 0)
            wrapLen = 1;
        off = ((off % wrapLen) + wrapLen) % wrapLen;

        char* o = dst;
        const char* oend = dst + dstSz - 1;
        for (int i = 0; i < inner && o < oend; ++i)
        {
            const int srcCp = (off + i) % wrapLen;
            if (srcCp < valCpCount)
            {
                const char* src = Utf8AdvanceCodepoints(val, srcCp);
                const int cpLen = Utf8CodepointBytes(src);
                if (o + cpLen > oend)
                    break;
                for (int b = 0; b < cpLen; ++b)
                    *o++ = *src++;
            }
            else
            {
                *o++ = ' ';
            }
        }
        *o = '\0';
    };

    std::vector<char> buf(outsz, 0);
    fmtTrunc(text.c_str(), buf.data(), buf.size());
    out.Text("trunc", buf.data());
    fmtMarquee(text.c_str(), offset, buf.data(), buf.size());
    out.Text("marquee", buf.data());
    if (marquee && len > inner)
    {
        fmtMarquee(text.c_str(), mOff, buf.data(), buf.size());
    }
    else
    {
        fmtTrunc(text.c_str(), buf.data(), buf.size());
    }
    out.Text("cell", buf.data());
}

void RunConfig(Cursor& cur, Oracle::Dump& out)
{
    int32_t code = 0, m = 0, e = 0, s = 0;
    float ds = 0.0f, dt = 0.0f, ls = 0.0f;
    if (!cur.ReadI32(code) || !cur.ReadF32(ds) || !cur.ReadF32(dt) || !cur.ReadF32(ls) || !cur.ReadI32(m) ||
        !cur.ReadI32(e) || !cur.ReadI32(s))
    {
        return;
    }

    bool isGamepad = false;
    if (code >= 0)
    {
        const int dev = code & INPUT_DEVICE_MASK;
        isGamepad = dev == INPUT_DEVICE_STICK || dev == INPUT_DEVICE_STICK_AXIS || dev == INPUT_DEVICE_STICK_POV;
    }
    out.Int("is_gamepad", isGamepad ? 1 : 0);

    bool gpChanged = false;
    auto clampF = [&](float& v, float lo, float hi)
    {
        const float c = std::clamp(v, lo, hi);
        if (c != v)
        {
            v = c;
            gpChanged = true;
        }
    };
    clampF(ds, 0.0f, 0.5f);
    clampF(dt, 0.0f, 0.5f);
    clampF(ls, 0.1f, 5.0f);
    const float gpVals[3] = {ds, dt, ls};
    out.Int("gp_changed", gpChanged ? 1 : 0);
    out.Floats("gp", gpVals, 3);

    bool auChanged = false;
    auto clampVol = [&](int32_t& v)
    {
        const int32_t c = std::clamp(v, 0, 100);
        if (c != v)
        {
            v = c;
            auChanged = true;
        }
    };
    clampVol(m);
    clampVol(e);
    clampVol(s);
    out.Int("au_changed", auChanged ? 1 : 0);
    out.Int("music", m);
    out.Int("effects", e);
    out.Int("speech", s);
}

void RunMsgAge(Cursor& cur, Oracle::Dump& out)
{
    uint64_t now = 0, last = 0;
    if (!cur.ReadU64(now) || !cur.ReadU64(last))
    {
        return;
    }
    if (now < last)
    {
        out.Float("age_sec", 0.0f);
        out.Int("is_negative", 1);
        out.Int("is_overflow", 0);
        return;
    }
    const uint64_t delta = now - last;
    out.Float("age_sec", 1.e-6f * static_cast<unsigned>(delta));
    out.Int("is_negative", 0);
    out.Int("is_overflow", delta > 200000000 ? 1 : 0);
}

void RunPlayerVal(Cursor& cur, Oracle::Dump& out)
{
    int32_t sr = 0, sa = 0, eqm = 0, rr = 0, ra = 0, capI = 0;
    std::string sm, st, sp, rm, rt, rp;
    if (!cur.ReadI32(sr) || !cur.ReadI32(sa) || !cur.ReadI32(eqm) || !cur.ReadString(sm) || !cur.ReadString(st) ||
        !cur.ReadString(sp) || !cur.ReadI32(rr) || !cur.ReadI32(ra) || !cur.ReadString(rm) || !cur.ReadString(rt) ||
        !cur.ReadString(rp) || !cur.ReadI32(capI))
    {
        return;
    }
    const size_t cap = static_cast<size_t>(std::clamp(capI, 0, 256));
    const bool mismatch = ra < sr || sa < rr || ((eqm & 1) != 0 && stricmp(sm.c_str(), rm.c_str()) != 0) ||
                          stricmp(st.c_str(), rt.c_str()) != 0;
    int32_t res = CROK;
    if (mismatch)
    {
        res = CRVersion;
    }
    else if (std::strncmp(rp.c_str(), sp.c_str(), cap) != 0)
    {
        res = CRPassword;
    }
    out.Int("result", res);
}

void RunSessionPolicy(Cursor& cur, Oracle::Dump& out)
{
    int32_t maxPlayers = 0, outszI = 0;
    uint32_t userCount = 0;
    std::string initName, hostName;
    if (!cur.ReadI32(maxPlayers) || !cur.ReadU32(userCount) || !cur.ReadString(initName) || !cur.ReadString(hostName) ||
        !cur.ReadI32(outszI))
    {
        return;
    }
    const bool full = maxPlayers > 0 && userCount + 2 > static_cast<unsigned>(maxPlayers);
    out.Int("full", full ? 1 : 0);
    const size_t outsz = static_cast<size_t>(std::clamp(outszI, 1, 512));
    std::vector<char> buf(outsz, 0);
    const char* src = (!hostName.empty() && hostName[0] != 0) ? hostName.c_str() : initName.c_str();
    std::strncpy(buf.data(), src, outsz);
    buf[outsz - 1] = 0;
    out.Text("name", buf.data());
}
} // namespace

ORACLE_OP(ui_net_r5)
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
            RunWrap(cur, out);
            break;
        case 1:
            RunScroll(cur, out);
            break;
        case 2:
            RunConfig(cur, out);
            break;
        case 3:
            RunMsgAge(cur, out);
            break;
        case 4:
            RunPlayerVal(cur, out);
            break;
        case 5:
            RunSessionPolicy(cur, out);
            break;
    }
}
