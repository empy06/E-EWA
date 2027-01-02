#include "Oracle.hpp"
#include "render_scene.hpp"

#include <Poseidon/Core/Application.hpp>
#include <Poseidon/Core/Config/EngineConfig.hpp>
#include <Poseidon/IO/ParamFile/ParamFile.hpp>
#include <Poseidon/World/Entities/Vehicles/Vehicle.hpp>
#include <Poseidon/World/Simulation/Cloth/ClothObject.h>
#include <Poseidon/World/Simulation/RemoteInterp.hpp>

#include <cstdint>
#include <cstring>
#include <memory>

using namespace Poseidon;

namespace Oracle
{
ORACLE_EXPOSE(SimAppConfig, &Application::m_configSystem)
} // namespace Oracle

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
} // namespace

ORACLE_OP(remote_interp)
{
    Cursor cur(in.data.data(), in.data.size());
    RemoteInterpParams p;
    if (!cur.ReadF32(p.easeSpeedAbs) || !cur.ReadF32(p.easeSpeedRel) || !cur.ReadF32(p.snapDistAbs) ||
        !cur.ReadF32(p.snapDistRel) || !cur.ReadF32(p.maxSpeedChange) || !cur.ReadF32(p.maxAngVel) ||
        !cur.ReadF32(p.convergePos))
    {
        return;
    }

    RemoteInterp interp;
    int32_t step = 0;
    uint8_t op = 0;
    while (cur.ReadU8(op) && step < 64)
    {
        const std::string key = "op" + std::to_string(step++);
        switch (op % 3)
        {
            case 0:
            {
                Vector3 pos, speed;
                Matrix3 orient;
                if (!cur.ReadVec3(pos) || !cur.ReadVec3(speed) || !cur.ReadMat3(orient))
                    return;
                interp.SetTarget(pos, speed, orient);
                out.Int(key + ".has", interp.HasTarget() ? 1 : 0);
                break;
            }
            case 1:
            {
                interp.Clear();
                out.Int(key + ".has", interp.HasTarget() ? 1 : 0);
                break;
            }
            case 2:
            {
                float dt = 0.0f;
                Vector3 pos, speed;
                Matrix3 orient;
                if (!cur.ReadF32(dt) || !cur.ReadVec3(pos) || !cur.ReadVec3(speed) || !cur.ReadMat3(orient))
                    return;
                RemoteInterpResult r = interp.Step(dt, pos, speed, orient, p);
                const float pArr[3] = {r.position.X(), r.position.Y(), r.position.Z()};
                const float sArr[3] = {r.speed.X(), r.speed.Y(), r.speed.Z()};
                const float oArr[9] = {
                    r.orientation.DirectionAside().X(), r.orientation.DirectionAside().Y(),
                    r.orientation.DirectionAside().Z(), r.orientation.DirectionUp().X(),
                    r.orientation.DirectionUp().Y(),    r.orientation.DirectionUp().Z(),
                    r.orientation.Direction().X(),      r.orientation.Direction().Y(),
                    r.orientation.Direction().Z(),
                };
                out.Floats(key + ".pos", pArr, 3);
                out.Floats(key + ".spd", sArr, 3);
                out.Floats(key + ".ori", oArr, 9);
                out.Int(key + ".active", r.active ? 1 : 0);
                out.Int(key + ".snapped", r.snapped ? 1 : 0);
                out.Int(key + ".has", interp.HasTarget() ? 1 : 0);
                break;
            }
        }
    }
}

ORACLE_OP(cloth_object)
{
    Cursor cur(in.data.data(), in.data.size());
    int32_t w = 0, h = 0;
    if (!cur.ReadI32(w) || !cur.ReadI32(h))
        return;
    if (w < 2 || w > 16 || h < 2 || h > 16)
        return;

    float xMin, yMin, xSize, ySize, maxStep, stretchCoef, fricCoef, windCoef, gravCoef, simT;
    if (!cur.ReadF32(xMin) || !cur.ReadF32(yMin) || !cur.ReadF32(xSize) || !cur.ReadF32(ySize) ||
        !cur.ReadF32(maxStep) || !cur.ReadF32(stretchCoef) || !cur.ReadF32(fricCoef) || !cur.ReadF32(windCoef) ||
        !cur.ReadF32(gravCoef) || !cur.ReadF32(simT))
        return;

    Vector3 wind, origin, vel;
    if (!cur.ReadVec3(wind) || !cur.ReadVec3(origin) || !cur.ReadVec3(vel))
        return;

    if (!((maxStep - maxStep) == 0.0f) || maxStep < 0.005f)
        maxStep = 0.02f;
    if (!((simT - simT) == 0.0f))
        simT = 0.0f;
    else if (simT < -1.0f)
        simT = -1.0f;
    else if (simT > 0.5f)
        simT = 0.5f;

    ParamFile cfg;
    cfg.Add("colPoints", w);
    cfg.Add("rowPoints", h);
    cfg.Add("stepSize", maxStep);
    cfg.Add("stretchCoef", stretchCoef);
    cfg.Add("fricCoef", fricCoef);
    cfg.Add("windCoef", windCoef);
    cfg.Add("gravCoef", gravCoef);

    Matrix4 m(MTranslation, origin);
    ClothObject cloth;
    cloth.Init(cfg, m, xMin, yMin, xSize, ySize);
    cloth.InitPos(m, vel);

    out.Int("c00", cloth.IsConstraint(0, 0) ? 1 : 0);
    out.Int("c10", cloth.IsConstraint(1, 0) ? 1 : 0);

    if (!GApp)
    {
        GApp = &Oracle::Memory<Application>();
        GApp->*Get(Oracle::SimAppConfig{}) = std::make_unique<ConfigurationSystem>();
    }
    Scene& fakeScene = Oracle::Memory<Scene>();
    Camera& fakeCam = Oracle::Memory<Camera>();
    static_cast<Matrix4&>(fakeCam) = m;
    fakeScene.*Get(Oracle::SceneCamera{}) = &fakeCam;
    Scene* sceneBefore = GScene;
    GScene = &fakeScene;
    const float objectsZBefore = ENGINE_CONFIG.objectsZ;
    ENGINE_CONFIG.objectsZ = 1000.0f;

    cloth.Simulate(m, vel, simT, wind, VZero, SimulateVisibleNear);

    ENGINE_CONFIG.objectsZ = objectsZBefore;
    GScene = sceneBefore;

    const float qs[4][2] = {{0.0f, 0.0f}, {0.5f, 0.5f}, {1.0f, 0.0f}, {1.0f, 1.0f}};
    const char* names[4] = {"0_0", "0.5_0.5", "1_0", "1_1"};
    for (int i = 0; i < 4; i++)
    {
        Vector3Val p = cloth.GetPosition(qs[i][0], qs[i][1]);
        Vector3Val n = cloth.GetNormal(qs[i][0], qs[i][1]);
        const float pArr[3] = {p.X(), p.Y(), p.Z()};
        const float nArr[3] = {n.X(), n.Y(), n.Z()};
        out.Floats(std::string("p_") + names[i], pArr, 3);
        out.Floats(std::string("n_") + names[i], nArr, 3);
    }
}
