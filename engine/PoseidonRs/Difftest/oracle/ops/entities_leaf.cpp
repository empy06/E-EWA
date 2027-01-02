#include "Oracle.hpp"

#include <Poseidon/Core/Global.hpp>
#include <Poseidon/World/Entities/Infantry/Head.hpp>
#include <Poseidon/World/Entities/Vehicles/GearBox.hpp>
#include <Poseidon/World/Entities/Vehicles/Ground/TankNetworkStabilization.hpp>

#include <cstdint>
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

    bool ReadVec3(Vector3& out)
    {
        float x = 0, y = 0, z = 0;
        if (!ReadF32(x) || !ReadF32(y) || !ReadF32(z))
        {
            return false;
        }
        out = Vector3(x, y, z);
        return true;
    }

    bool ReadMat3(Matrix3& out)
    {
        Vector3 aside, up, dir;
        if (!ReadVec3(aside) || !ReadVec3(up) || !ReadVec3(dir))
        {
            return false;
        }
        out.SetDirectionAside(aside);
        out.SetDirectionUp(up);
        out.SetDirection(dir);
        return true;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

struct TestLipInfo : public ManLipInfo
{
    void Reset(const ManLipInfoItem* items, int count, float freq, int startMs, float frame, float invFrame, int cur)
    {
        _items.Clear();
        for (int i = 0; i < count; i++)
        {
            _items.Add(items[i]);
        }
        _freq = freq;
        _start = Foundation::Time(startMs);
        _frame = frame;
        _invFrame = invFrame;
        _current = cur;
    }
};

void RunGearBox(Cursor& cur, Oracle::Dump& out)
{
    int32_t count = 0;
    if (!cur.ReadI32(count) || count < 2 || count > 16)
    {
        return;
    }
    AutoArray<float> gears;
    gears.Resize(count);
    for (int32_t i = 0; i < count; i++)
    {
        if (!cur.ReadF32(gears[i]))
        {
            return;
        }
    }
    int32_t initGear = 0;
    int32_t steps = 0;
    if (!cur.ReadI32(initGear) || !cur.ReadI32(steps))
    {
        return;
    }
    if (initGear < 0 || initGear >= count || steps < 0 || steps > 32)
    {
        return;
    }

    GearBox gb;
    gb.SetGears(gears);
    // Advance gear via public mode shifts if possible, else stay at 0.
    if (initGear > 0 && gears[initGear] > 0.0f)
    {
        gb.Forward();
    }
    else if (initGear > 0 && gears[initGear] == 0.0f)
    {
        gb.Neutral();
    }

    const Foundation::Time savedTime = Glob.time;
    for (int32_t i = 0; i < steps; i++)
    {
        uint8_t op = 0;
        if (!cur.ReadU8(op))
        {
            break;
        }
        const std::string key = "s" + std::to_string(i);
        switch (op % 4)
        {
            case 0:
            {
                int32_t globMs = 0;
                float speed = 0.0f;
                if (!cur.ReadI32(globMs) || !cur.ReadF32(speed))
                {
                    Glob.time = savedTime;
                    return;
                }
                Glob.time = Foundation::Time(globMs);
                const bool ok = gb.Change(speed);
                out.Int(key + ".ret", ok ? 1 : 0);
                out.Int(key + ".gear", gb.Gear());
                break;
            }
            case 1:
                out.Int(key + ".ret", gb.Neutral() ? 1 : 0);
                out.Int(key + ".gear", gb.Gear());
                break;
            case 2:
                out.Int(key + ".ret", gb.Reverse() ? 1 : 0);
                out.Int(key + ".gear", gb.Gear());
                break;
            case 3:
                out.Int(key + ".ret", gb.Forward() ? 1 : 0);
                out.Int(key + ".gear", gb.Gear());
                break;
        }
    }
    Glob.time = savedTime;
}

void RunLip(Cursor& cur, Oracle::Dump& out)
{
    int32_t count = 0;
    if (!cur.ReadI32(count) || count < 0 || count > 32)
    {
        return;
    }
    ManLipInfoItem items[32];
    for (int32_t i = 0; i < count; i++)
    {
        if (!cur.ReadF32(items[i].time) || !cur.ReadI32(items[i].phase))
        {
            return;
        }
    }
    float freq = 0.0f;
    int32_t startMs = 0;
    float frame = 0.0f;
    float invFrame = 0.0f;
    int32_t initCur = 0;
    int32_t qcount = 0;
    if (!cur.ReadF32(freq) || !cur.ReadI32(startMs) || !cur.ReadF32(frame) || !cur.ReadF32(invFrame) ||
        !cur.ReadI32(initCur) || !cur.ReadI32(qcount))
    {
        return;
    }
    if (initCur < 0 || initCur > count + 2 || qcount < 0 || qcount > 32)
    {
        return;
    }

    TestLipInfo lip;
    lip.Reset(items, count, freq, startMs, frame, invFrame, initCur);
    const Foundation::Time savedTime = Glob.time;
    for (int32_t i = 0; i < qcount; i++)
    {
        uint8_t kind = 0;
        int32_t nowMs = 0;
        if (!cur.ReadU8(kind) || !cur.ReadI32(nowMs))
        {
            break;
        }
        Glob.time = Foundation::Time(nowMs);
        const std::string key = "q" + std::to_string(i);
        if (kind % 2 == 0)
        {
            int phase = -999;
            const bool ok = lip.GetPhase(phase);
            out.Int(key + ".ok", ok ? 1 : 0);
            out.Int(key + ".phase", ok ? phase : -999);
            out.Int(key + ".cur", lip.CurrentCursor());
        }
        else
        {
            const float v = lip.GetPhase();
            out.Float(key + ".val", v);
            out.Int(key + ".cur", lip.CurrentCursor());
        }
    }
    Glob.time = savedTime;
}

void RunTank(Cursor& cur, Oracle::Dump& out)
{
    uint8_t sending = 0;
    uint8_t localCrew = 0;
    uint8_t onMain = 0;
    if (!cur.ReadU8(sending) || !cur.ReadU8(localCrew) || !cur.ReadU8(onMain))
    {
        return;
    }
    Matrix3 body;
    Matrix3 turretOri;
    Vector3 turretPos;
    if (!cur.ReadMat3(body) || !cur.ReadMat3(turretOri) || !cur.ReadVec3(turretPos))
    {
        return;
    }
    Matrix4 turret;
    turret.SetOrientation(turretOri);
    turret.SetPosition(turretPos);
    const bool transfer = ShouldTransferNetworkTankTurretState(sending != 0, localCrew != 0);
    const Matrix3 frame = BuildCommanderTankTurretStabilizationFrame(onMain != 0, body, turret);
    out.Int("transfer", transfer ? 1 : 0);
    const float arr[9] = {
        frame.DirectionAside().X(), frame.DirectionAside().Y(), frame.DirectionAside().Z(),
        frame.DirectionUp().X(),    frame.DirectionUp().Y(),    frame.DirectionUp().Z(),
        frame.Direction().X(),      frame.Direction().Y(),      frame.Direction().Z(),
    };
    out.Floats("frame", arr, 9);
}
} // namespace

ORACLE_OP(entities_leaf)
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
            RunGearBox(cur, out);
            break;
        case 1:
            RunLip(cur, out);
            break;
        case 2:
            RunTank(cur, out);
            break;
    }
}
