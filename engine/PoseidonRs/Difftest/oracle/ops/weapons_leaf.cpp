#include "Oracle.hpp"

#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Foundation/Math/MathOpt.hpp>
#include <Poseidon/World/Entities/Weapons/Recoil.hpp>
#include <Poseidon/World/Scene/Object.hpp>

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>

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
        float v = 0.0f;
        std::memcpy(&v, &bits, 4);
        if (!((v - v) == 0.0f))
        {
            v = 0.0f;
        }
        out = v;
        return true;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

void DumpMat4(Oracle::Dump& out, const std::string& key, const Matrix4& m)
{
    const float arr[12] = {
        m.DirectionAside().X(), m.DirectionAside().Y(), m.DirectionAside().Z(), m.DirectionUp().X(),
        m.DirectionUp().Y(),    m.DirectionUp().Z(),    m.Direction().X(),      m.Direction().Y(),
        m.Direction().Z(),      m.Position().X(),       m.Position().Y(),       m.Position().Z(),
    };
    out.Floats(key, arr, 12);
}

float RefCalcDammage(float distance2, float valRange2)
{
    if (distance2 <= valRange2)
    {
        return 1;
    }
    else
    {
        return Square(valRange2) / Square(distance2);
    }
}

float RefDirectRange(float val)
{
    float valRange = sqrt(val) * 0.27;
    return valRange;
}

float RefDirectAvgDamage(float val, float valRange, float objRadius)
{
    if (valRange == 0)
    {
        valRange = 2 * val;
        saturateMin(valRange, objRadius);
    }
    else
    {
        valRange = -valRange;
    }
    float avgDammage = val * Square(valRange / objRadius);
    if (avgDammage > 1e-3)
    {
        return avgDammage;
    }
    return 0.0f;
}

float RefIndirectAvgDamage(float val, float valRange, float objRadius, float dist2ToCenter)
{
    float distToCenter = sqrt(dist2ToCenter);
    float minDist = floatMax(distToCenter - objRadius, 0);
    float valRange2 = Square(valRange);

    float minDammage = RefCalcDammage(Square(minDist), valRange2);
    if (minDammage * val <= 1e-3)
    {
        return 0.0f;
    }
    float midDist = distToCenter;
    float maxDist = distToCenter + objRadius;
    float midDammage = RefCalcDammage(Square(midDist), valRange2);
    float maxDammage = RefCalcDammage(Square(maxDist), valRange2);

    float avgDammage = (minDammage + midDammage + maxDammage) * (0.33 * val);
    if (avgDammage > 1e-3)
    {
        return avgDammage;
    }
    return 0.0f;
}
} // namespace

ORACLE_OP(weapons_leaf)
{
    Cursor cur(in.data.data(), in.data.size());
    uint8_t nRaw = 0;
    if (!cur.ReadU8(nRaw))
        return;
    const int n = std::min<int>(nRaw, 16);

    RecoilFunction recoil;
    for (int i = 0; i < n; i++)
    {
        float dt = 0.0f, off = 0.0f, ang = 0.0f;
        if (!cur.ReadF32(dt) || !cur.ReadF32(off) || !cur.ReadF32(ang))
            return;
        const float dtSafe = (dt > 0.001f) ? dt : 0.01f;
        recoil.AddItem(dtSafe, off, ang);
    }

    float qTime = 0.0f, factor = 0.0f;
    if (!cur.ReadF32(qTime) || !cur.ReadF32(factor))
        return;

    float mf[12] = {};
    for (int i = 0; i < 12; i++)
    {
        if (!cur.ReadF32(mf[i]))
            return;
    }
    Matrix4 mat;
    mat.SetDirectionAside(Vector3(mf[0], mf[1], mf[2]));
    mat.SetDirectionUp(Vector3(mf[3], mf[4], mf[5]));
    mat.SetDirection(Vector3(mf[6], mf[7], mf[8]));
    mat.SetPosition(Vector3(mf[9], mf[10], mf[11]));

    int32_t ffIdxRaw = 0;
    if (!cur.ReadI32(ffIdxRaw))
        return;
    const int ffIdx = std::clamp<int>(ffIdxRaw, 0, 32);

    float dist2 = 0, valRange2 = 0, dirVal = 0, dirValRange = 0, objRadiusRaw = 0;
    float indVal = 0, indValRangeRaw = 0, dist2ToCenterRaw = 0, repairTotal = 0, repairAmount = 0;
    if (!cur.ReadF32(dist2) || !cur.ReadF32(valRange2) || !cur.ReadF32(dirVal) || !cur.ReadF32(dirValRange) ||
        !cur.ReadF32(objRadiusRaw) || !cur.ReadF32(indVal) || !cur.ReadF32(indValRangeRaw) ||
        !cur.ReadF32(dist2ToCenterRaw) || !cur.ReadF32(repairTotal) || !cur.ReadF32(repairAmount))
        return;

    const float objRadius = (std::fabs(objRadiusRaw) < 1e-4f) ? 1.0f : std::fabs(objRadiusRaw);
    const float indValRange = std::fabs(indValRangeRaw);
    const float dist2ToCenter = std::fabs(dist2ToCenterRaw);
    const float dirValSafe = std::fabs(dirVal);

    out.Int("q.len", n);
    for (int i = 0; i < n; i++)
    {
        float t = 0.0f, amp = 0.0f;
        recoil.GetFFEdge(i, t, amp);
        out.Float("q" + std::to_string(i) + ".t", t);
        out.Float("q" + std::to_string(i) + ".amp", amp);
    }

    recoil.ApplyRecoil(qTime, mat, factor);
    DumpMat4(out, "apply.mat", mat);
    out.Float("rot_x", recoil.GetRecoilRotX(qTime));
    out.Int("terminated", recoil.GetTerminated(qTime) ? 1 : 0);

    float edgeT = 0.0f, edgeAmp = 0.0f;
    recoil.GetFFEdge(ffIdx, edgeT, edgeAmp);
    const float edgeArr[2] = {edgeT, edgeAmp};
    out.Floats("ff_edge", edgeArr, 2);

    RecoilFFRamp ramp{};
    const bool rampOk = recoil.GetFFRamp(ffIdx, ramp);
    out.Int("ff_ramp.ok", rampOk ? 1 : 0);
    const float rampArr[4] = {ramp._startTime, ramp._duration, ramp._begAmplitude, ramp._endAmplitude};
    out.Floats("ff_ramp", rampArr, 4);

    out.Float("calc_damage", RefCalcDammage(dist2, valRange2));
    out.Float("direct_range", RefDirectRange(dirValSafe));
    out.Float("direct_avg", RefDirectAvgDamage(dirVal, dirValRange, objRadius));
    out.Float("indirect_avg", RefIndirectAvgDamage(indVal, indValRange, objRadius, dist2ToCenter));

    DammageRegions reg;
    reg.SetTotalDammage(repairTotal);
    out.Float("repair", reg.Repair(repairAmount));
}
