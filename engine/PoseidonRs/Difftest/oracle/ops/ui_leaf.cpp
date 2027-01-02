#include "Oracle.hpp"

#include <Poseidon/UI/MainMenuLayout.hpp>
#include <Poseidon/UI/Settings/PresentationRects.hpp>

#include <algorithm>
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

    bool ReadF32(float& out)
    {
        int32_t bits = 0;
        if (!ReadI32(bits))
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

    bool ReadRect(MainMenuControlRect& out)
    {
        uint8_t vis = 0;
        if (!ReadF32(out.x) || !ReadF32(out.y) || !ReadF32(out.w) || !ReadF32(out.h) || !ReadU8(vis))
        {
            return false;
        }
        out.visible = vis != 0;
        return true;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

void RunMainMenu(Cursor& cur, Oracle::Dump& out)
{
    MainMenuControlRect quit;
    int32_t count = 0;
    if (!cur.ReadRect(quit) || !cur.ReadI32(count) || count < 0 || count > 64)
    {
        return;
    }
    std::vector<MainMenuControlRect> fg;
    fg.reserve(static_cast<size_t>(count));
    for (int32_t i = 0; i < count; i++)
    {
        MainMenuControlRect r;
        if (!cur.ReadRect(r))
        {
            return;
        }
        fg.push_back(r);
    }
    const MainMenuModsPlacement p = CalculateMainMenuModsPlacement(quit, fg);
    const float vals[4] = {p.x, p.y, p.w, p.h};
    out.Floats("placement", vals, 4);
    out.Int("right_align", p.rightAlign ? 1 : 0);
}

void RunPresentation(Cursor& cur, Oracle::Dump& out)
{
    int32_t kindI = 0, vw = 0, vh = 0;
    float ratio = 0.0f, tlx = 0.0f, tly = 0.0f, brx = 0.0f, bry = 0.0f;
    std::string name;
    if (!cur.ReadI32(kindI) || !cur.ReadI32(vw) || !cur.ReadI32(vh) || !cur.ReadF32(ratio) || !cur.ReadF32(tlx) ||
        !cur.ReadF32(tly) || !cur.ReadF32(brx) || !cur.ReadF32(bry) || !cur.ReadString(name))
    {
        return;
    }

    AspectSettings aspect{};
    aspect.uiTopLeftX = tlx;
    aspect.uiTopLeftY = tly;
    aspect.uiBottomRightX = brx;
    aspect.uiBottomRightY = bry;

    const auto kind = static_cast<Presentation::RectKind>(kindI);
    const Presentation::Rect rLog = Presentation::Logical2DRect(aspect);
    const Presentation::Rect rCtr = Presentation::CenterRatioRect(ratio, vw, vh);
    const Presentation::Rect rRes = Presentation::ResolveRect(kind, vw, vh, aspect);

    const float logArr[4] = {rLog.x, rLog.y, rLog.w, rLog.h};
    const float ctrArr[4] = {rCtr.x, rCtr.y, rCtr.w, rCtr.h};
    const float resArr[4] = {rRes.x, rRes.y, rRes.w, rRes.h};
    out.Floats("logical", logArr, 4);
    out.Floats("center", ctrArr, 4);
    out.Floats("resolve", resArr, 4);

    const char* kindName = Presentation::RectKindName(kind);
    out.Text("kind_name", kindName);

    Presentation::RectKind parsed = Presentation::RectKind::PhysicalViewport;
    const bool ok = Presentation::ParseRectKind(name.c_str(), parsed);
    out.Int("parsed_ok", ok ? 1 : 0);
    out.Int("parsed_kind", ok ? static_cast<int>(parsed) : -1);
}

void RunProgress(Cursor& cur, Oracle::Dump& out)
{
    float tx = 0.0f, ty = 0.0f, tw = 0.0f, th = 0.0f, frac = 0.0f;
    if (!cur.ReadF32(tx) || !cur.ReadF32(ty) || !cur.ReadF32(tw) || !cur.ReadF32(th) || !cur.ReadF32(frac))
    {
        return;
    }
    const float f = std::clamp(frac, 0.0f, 1.0f);
    const float fillArr[4] = {tx, ty, tw * f, th};
    const int pct = static_cast<int>(f * 100.0f + 0.5f);
    out.Floats("fill", fillArr, 4);
    out.Int("percent", pct);
}

void RunMeter(Cursor& cur, Oracle::Dump& out)
{
    float tx = 0.0f, tw = 0.0f, pw = 0.0f, t01 = 0.0f, lvl = 0.0f, pk = 0.0f, l01 = 0.0f, p01 = 0.0f;
    if (!cur.ReadF32(tx) || !cur.ReadF32(tw) || !cur.ReadF32(pw) || !cur.ReadF32(t01) || !cur.ReadF32(lvl) ||
        !cur.ReadF32(pk) || !cur.ReadF32(l01) || !cur.ReadF32(p01))
    {
        return;
    }

    if (tx + tw - pw < tx)
    {
        // C++ std::clamp precondition requires lo <= hi.
        return;
    }

    const float target = std::clamp(t01, 0.0f, 1.0f) * 100.0f;
    lvl += (target - lvl) * 0.25f;
    lvl = std::clamp(lvl, 0.0f, 100.0f);
    if (lvl > pk)
    {
        pk = lvl;
    }
    else
    {
        pk = std::max(0.0f, pk - 0.6f);
    }

    const float level = std::clamp(l01, 0.0f, 1.0f);
    const float peak = std::clamp(p01, 0.0f, 1.0f);
    const float fillW = tw * level;
    const float peakX = std::clamp(tx + peak * tw - pw * 0.5f, tx, tx + tw - pw);

    const float advArr[2] = {lvl, pk};
    const float geomArr[2] = {fillW, peakX};
    out.Floats("advance", advArr, 2);
    out.Floats("geom", geomArr, 2);
}
} // namespace

ORACLE_OP(ui_leaf)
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
            RunMainMenu(cur, out);
            break;
        case 1:
            RunPresentation(cur, out);
            break;
        case 2:
            RunProgress(cur, out);
            break;
        case 3:
            RunMeter(cur, out);
            break;
    }
}
