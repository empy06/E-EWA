#include "Oracle.hpp"

#include <Poseidon/AI/LicensePlateTextTuning.hpp>
#include <Poseidon/AI/UnitNumberList.hpp>
#include <Poseidon/Game/Mission/MissionPathLoader.hpp>

#include <cstdio>
#include <cstdint>
#include <cstring>
#include <string>
#include <string_view>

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
        if (_pos + 4 > _size)
        {
            return false;
        }
        std::memcpy(&out, _data + _pos, 4);
        _pos += 4;
        return true;
    }

    const char* ReadBytes(size_t len)
    {
        if (_pos + len > _size)
        {
            return nullptr;
        }
        const char* p = _data + _pos;
        _pos += len;
        return p;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

std::string HexF32(float v)
{
    uint32_t bits = 0;
    std::memcpy(&bits, &v, 4);
    char buf[16];
    std::snprintf(buf, sizeof(buf), "%08x", bits);
    return std::string(buf);
}

void DumpVec3Hex(Oracle::Dump& out, const std::string& prefix, const Vector3& v)
{
    out.Text(prefix + ".x", HexF32(v.X()));
    out.Text(prefix + ".y", HexF32(v.Y()));
    out.Text(prefix + ".z", HexF32(v.Z()));
}
} // namespace

ORACLE_OP(ai_game_r6)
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
            int32_t nCases = 0;
            if (!cur.ReadI32(nCases) || nCases < 0 || nCases > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nCases; i++)
            {
                float cx = 0, cy = 0, cz = 0;
                float nx = 0, ny = 0, nz = 0;
                float ux = 0, uy = 0, uz = 0;
                float size = 0;
                LicensePlateTextTuning tuning;
                if (!cur.ReadF32(cx) || !cur.ReadF32(cy) || !cur.ReadF32(cz) || !cur.ReadF32(nx) || !cur.ReadF32(ny) ||
                    !cur.ReadF32(nz) || !cur.ReadF32(ux) || !cur.ReadF32(uy) || !cur.ReadF32(uz) ||
                    !cur.ReadF32(size) || !cur.ReadF32(tuning.widthScale) || !cur.ReadF32(tuning.horizontalOffset) ||
                    !cur.ReadF32(tuning.verticalOffset) || !cur.ReadF32(tuning.surfaceOffset) ||
                    !cur.ReadF32(tuning.softness))
                {
                    return;
                }
                const LicensePlateTextFrame frame = BuildLicensePlateTextFrame(Vector3(cx, cy, cz), Vector3(nx, ny, nz),
                                                                               Vector3(ux, uy, uz), size, tuning);
                const std::string k = "f" + std::to_string(i);
                DumpVec3Hex(out, k + ".o", frame.origin);
                DumpVec3Hex(out, k + ".u", frame.up);
                DumpVec3Hex(out, k + ".r", frame.right);
            }
            break;
        }
        case 1:
        {
            int32_t nCases = 0;
            if (!cur.ReadI32(nCases) || nCases < 0 || nCases > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nCases; i++)
            {
                int32_t count = 0;
                int32_t len = 0;
                if (!cur.ReadI32(count) || !cur.ReadI32(len) || len < 0 || len > 64)
                {
                    return;
                }
                const char* bits = cur.ReadBytes(static_cast<size_t>(len));
                if (!bits)
                {
                    return;
                }
                PackedBoolArray arr;
                const int32_t safeLen = len < PackedBoolArray::NBools ? len : PackedBoolArray::NBools;
                for (int32_t b = 0; b < safeLen; b++)
                {
                    arr.Set(b, static_cast<uint8_t>(bits[b]) != 0);
                }
                const int32_t safeCount = count < safeLen ? count : safeLen;
                const RString joined = safeCount > 0 ? JoinUnitNumbers(arr, safeCount) : RString();
                out.Text("u" + std::to_string(i),
                         std::string_view(static_cast<const char*>(joined), static_cast<size_t>(joined.GetLength())));
            }
            break;
        }
        case 2:
        {
            int32_t nCases = 0;
            if (!cur.ReadI32(nCases) || nCases < 0 || nCases > 64)
            {
                return;
            }
            for (int32_t i = 0; i < nCases; i++)
            {
                int32_t len = 0;
                if (!cur.ReadI32(len) || len < 0 || len > 256)
                {
                    return;
                }
                const char* bytes = cur.ReadBytes(static_cast<size_t>(len));
                if (!bytes)
                {
                    return;
                }
                const auto sel =
                    MissionPathLoader::Loader::DescribeMissionFile(std::string_view(bytes, static_cast<size_t>(len)));
                const std::string k = "m" + std::to_string(i);
                if (sel.has_value())
                {
                    out.Int(k + ".ok", 1);
                    out.Text(k + ".fp", sel->missionFilePath);
                    out.Text(k + ".pd", sel->missionParentDirectory);
                    out.Text(k + ".mn", sel->missionName);
                    out.Text(k + ".wn", sel->worldName);
                }
                else
                {
                    out.Int(k + ".ok", 0);
                }
            }
            break;
        }
    }
}
