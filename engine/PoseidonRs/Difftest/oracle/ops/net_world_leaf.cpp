#include "Oracle.hpp"

#include <Poseidon/Network/NetworkFileTransfer.hpp>
#include <Poseidon/Network/NetworkImplServer.hpp>
#include <Poseidon/Network/NetworkObject.hpp>
#include <Poseidon/Network/NetworkScriptValueCodec.hpp>

#include <cmath>
#include <cstdint>
#include <cstring>

using namespace Poseidon;

namespace
{
void DumpFloat(Oracle::Dump& out, const char* key, float value)
{
    if (std::isnan(value))
    {
        uint32_t bits = 0x7fc00000u;
        std::memcpy(&value, &bits, sizeof(value));
    }
    out.Float(key, value);
}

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

    const char* RestData() const { return _data + _pos; }
    size_t RestSize() const { return _size - _pos; }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};
} // namespace

ORACLE_OP(net_world_leaf)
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
        {
            Vector3 pos, cam;
            if (!cur.ReadVec3(pos) || !cur.ReadVec3(cam))
            {
                return;
            }
            const float coef = NetworkObject::CalculateErrorCoef(pos, cam);
            DumpFloat(out, "coef", coef);
            break;
        }
        case 1:
        {
            int32_t count = 0;
            if (!cur.ReadI32(count) || count < 0 || count > 64)
            {
                return;
            }
            CalculateMinMaxAvg mma;
            for (int32_t i = 0; i < count; ++i)
            {
                float v = 0.0f, w = 0.0f;
                if (!cur.ReadF32(v) || !cur.ReadF32(w))
                {
                    return;
                }
                mma.Sample(v, w);
            }
            DumpFloat(out, "min", mma.GetMin());
            DumpFloat(out, "max", mma.GetMax());
            DumpFloat(out, "avg", mma.GetAvg());
            break;
        }
        case 2:
        {
            int32_t totalSize = 0, maxSeg = 0, nEvents = 0;
            if (!cur.ReadI32(totalSize) || !cur.ReadI32(maxSeg) || !cur.ReadI32(nEvents))
            {
                return;
            }
            if (maxSeg <= 0 || nEvents < 0 || nEvents > 32)
            {
                return;
            }
            const int segCount = GetNetworkFileTransferSegmentCount(totalSize, maxSeg);
            out.Int("seg_count", segCount);
            bool flags[8] = {};
            int receivedBytes = 0;
            int remaining = segCount;
            bool lastDone = remaining <= 0;
            for (int32_t i = 0; i < nEvents; ++i)
            {
                uint8_t idx = 0;
                int32_t sz = 0;
                if (!cur.ReadU8(idx) || !cur.ReadI32(sz))
                {
                    return;
                }
                if (idx < 8)
                {
                    lastDone = ApplyReceivedNetworkFileTransferSegment(flags[idx], sz, receivedBytes, remaining);
                }
            }
            out.Int("received_bytes", receivedBytes);
            out.Int("remaining", remaining);
            out.Int("done", lastDone ? 1 : 0);
            break;
        }
        case 3:
        {
            AutoArray<char> raw;
            const size_t restSize = cur.RestSize();
            raw.Resize(static_cast<int>(restSize));
            if (restSize > 0)
            {
                std::memcpy(raw.Data(), cur.RestData(), restSize);
            }
            RemoteExecTargetSelector sel;
            if (DecodeRemoteExecTargetSelector(sel, raw))
            {
                out.Int("ok", 1);
                AutoArray<char> encoded;
                if (EncodeRemoteExecTargetSelector(encoded, sel))
                {
                    out.Blob("encoded", encoded.Data(), static_cast<size_t>(encoded.Size()));
                }
                else
                {
                    out.Int("reencode_ok", 0);
                }
            }
            else
            {
                out.Int("ok", 0);
            }
            break;
        }
    }
}
