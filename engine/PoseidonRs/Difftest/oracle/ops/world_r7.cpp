#include "Oracle.hpp"

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>

namespace
{
constexpr int LandSegmentSizeLod = 8;
constexpr float LandDataScale = 0.03f * 1.5f;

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

    bool ReadI16(int16_t& out)
    {
        if (_pos + 2 > _size)
        {
            return false;
        }
        uint16_t bits = 0;
        std::memcpy(&bits, _data + _pos, 2);
        _pos += 2;
        std::memcpy(&out, &bits, 2);
        return true;
    }

    bool ReadI32(int32_t& out)
    {
        if (_pos + 4 > _size)
        {
            return false;
        }
        uint32_t bits = 0;
        std::memcpy(&bits, _data + _pos, 4);
        _pos += 4;
        std::memcpy(&out, &bits, 4);
        return true;
    }

    bool ReadF32(float& out)
    {
        if (_pos + 4 > _size)
        {
            return false;
        }
        uint32_t bits = 0;
        std::memcpy(&bits, _data + _pos, 4);
        _pos += 4;
        std::memcpy(&out, &bits, 4);
        return true;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

void PushF32Hex(Oracle::Dump& out, const char* key, float v)
{
    uint32_t bits = 0;
    if (std::isnan(v))
    {
        bits = 0x7fc00000u;
    }
    else
    {
        std::memcpy(&bits, &v, 4);
    }
    char buf[16];
    std::snprintf(buf, sizeof(buf), "0x%08x", bits);
    out.Text(key, buf);
}

int32_t ToInt(float fval)
{
    float r = std::rint(fval);
    if (std::isnan(r) || r < -2147483648.0f)
    {
        return INT32_MIN;
    }
    if (r >= 2147483648.0f)
    {
        return INT32_MAX;
    }
    return static_cast<int32_t>(r);
}

int32_t ToIntFloor(float x)
{
    return ToInt(x - 0.5f);
}

float FloatMin(float a, float b)
{
    return a < b ? a : b;
}

float FloatMax(float a, float b)
{
    return a > b ? a : b;
}

int32_t ClampObjRange(int32_t v, int32_t objRange)
{
    if (v < 0)
    {
        v = 0;
    }
    if (v > objRange - 1)
    {
        v = objRange - 1;
    }
    return v;
}
} // namespace

ORACLE_OP(world_r7)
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
            int32_t segXBeg = 0, segZBeg = 0, maxN = 0;
            float camX = 0.0f, camZ = 0.0f, landGrid = 0.0f;
            if (!cur.ReadI32(segXBeg) || !cur.ReadI32(segZBeg) || !cur.ReadF32(camX) || !cur.ReadF32(camZ) ||
                !cur.ReadF32(landGrid) || !cur.ReadI32(maxN))
            {
                return;
            }
            const float segWorldSize = LandSegmentSizeLod * landGrid;
            const float cacheRadius = std::sqrt(static_cast<float>(maxN) / 3.14159f) * segWorldSize;
            const float nearDist = cacheRadius * 0.33f;
            const float midDist = cacheRadius * 0.66f;
            float segCX = (segXBeg + LandSegmentSizeLod * 0.5f) * landGrid;
            float segCZ = (segZBeg + LandSegmentSizeLod * 0.5f) * landGrid;
            float dx = segCX - camX, dz = segCZ - camZ;
            float dist = std::sqrt(dx * dx + dz * dz);
            int32_t lod = 0;
            if (dist > midDist)
            {
                lod = 2;
            }
            else if (dist > nearDist)
            {
                lod = 1;
            }
            out.Int("lod", lod);
            break;
        }
        case 1:
        {
            float landGrid = 0.0f;
            int32_t maxN = 0;
            if (!cur.ReadF32(landGrid) || !cur.ReadI32(maxN))
            {
                return;
            }
            const float segWorldSize = LandSegmentSizeLod * landGrid;
            const float cacheRadius = std::sqrt(static_cast<float>(maxN) / 3.14159f) * segWorldSize;
            PushF32Hex(out, "near", cacheRadius * 0.33f);
            PushF32Hex(out, "mid", cacheRadius * 0.66f);
            break;
        }
        case 2:
        {
            int32_t segSize = 0, subdiv = 0, lod = 0;
            if (!cur.ReadI32(segSize) || !cur.ReadI32(subdiv) || !cur.ReadI32(lod))
            {
                return;
            }
            if (subdiv < 0 || subdiv > 30 || lod < 0 || lod > 30)
            {
                return;
            }
            int32_t stride = 1 << (lod < subdiv ? lod : subdiv);
            int32_t subdivCount = 1 << subdiv;
            int32_t eff = subdivCount / stride;
            int32_t countPerAxis =
                static_cast<int32_t>(static_cast<uint32_t>(segSize) * static_cast<uint32_t>(eff) + 1u);
            int32_t verts =
                static_cast<int32_t>(static_cast<uint32_t>(countPerAxis) * static_cast<uint32_t>(countPerAxis));
            out.Int("stride", stride);
            out.Int("eff", eff);
            out.Int("verts", verts);
            break;
        }
        case 3:
        {
            int32_t coord = 0;
            if (!cur.ReadI32(coord))
            {
                return;
            }
            int32_t beg = coord & ~(LandSegmentSizeLod - 1);
            int32_t end =
                static_cast<int32_t>(static_cast<uint32_t>(coord) + static_cast<uint32_t>(LandSegmentSizeLod - 1)) &
                ~(LandSegmentSizeLod - 1);
            out.Int("beg", beg);
            out.Int("end", end);
            break;
        }
        case 4:
        {
            float horizontZ = 0.0f, landGrid = 0.0f;
            if (!cur.ReadF32(horizontZ) || !cur.ReadF32(landGrid))
            {
                return;
            }
            if (!std::isfinite(horizontZ) || !std::isfinite(landGrid) || landGrid == 0.0f)
            {
                return;
            }
            const float invLandGrid = 1.0f / landGrid;
            const float invSegSize = 1.0f / LandSegmentSizeLod;
            float term = (horizontZ * invLandGrid) * invSegSize;
            float cacheSize = (term * term) * 10.0f;
            float ceiled = std::ceil(cacheSize);
            int32_t base = 0;
            if (std::isnan(ceiled) || ceiled <= -2147483648.0f)
            {
                base = std::isnan(ceiled) ? 0 : INT32_MIN;
            }
            else if (ceiled >= 2147483648.0f)
            {
                base = INT32_MAX;
            }
            else
            {
                base = static_cast<int32_t>(ceiled);
            }
            int32_t maxN = static_cast<int32_t>(static_cast<uint32_t>(base) + 8u);
            if (maxN < 16)
            {
                maxN = 16;
            }
            const int32_t maxReasonable = 512 * 512 / (LandSegmentSizeLod * LandSegmentSizeLod);
            if (maxN > maxReasonable)
            {
                maxN = maxReasonable;
            }
            out.Int("max_n", maxN);
            break;
        }
        case 5:
        {
            float xDelta = 0.0f, zDelta = 0.0f, terrainGrid = 0.0f;
            int32_t lodStride = 0;
            if (!cur.ReadF32(xDelta) || !cur.ReadF32(zDelta) || !cur.ReadF32(terrainGrid) || !cur.ReadI32(lodStride))
            {
                return;
            }
            float step = terrainGrid * lodStride;
            float nx = xDelta * step - 0.0f * zDelta;
            float ny = 0.0f * 0.0f - step * step;
            float nz = step * zDelta - xDelta * 0.0f;
            float len = std::sqrt((nx * nx + ny * ny) + nz * nz);
            if (len > 0.0f)
            {
                nx /= len;
                ny /= len;
                nz /= len;
            }
            PushF32Hex(out, "nx", nx);
            PushF32Hex(out, "ny", ny);
            PushF32Hex(out, "nz", nz);
            break;
        }
        case 6:
        {
            int16_t s = 0;
            float h = 0.0f;
            if (!cur.ReadI16(s) || !cur.ReadF32(h))
            {
                return;
            }
            PushF32Hex(out, "height", s * LandDataScale);
            if (std::isfinite(h) && h >= -1400.0f && h <= 1400.0f)
            {
                out.Int("short", static_cast<int16_t>(std::floor(h * (1.0f / LandDataScale))));
            }
            break;
        }
        case 7:
        {
            float xIn = 0.0f, zIn = 0.0f, y00 = 0.0f, y01 = 0.0f, y10 = 0.0f, y11 = 0.0f, invGrid = 0.0f;
            if (!cur.ReadF32(xIn) || !cur.ReadF32(zIn) || !cur.ReadF32(y00) || !cur.ReadF32(y01) || !cur.ReadF32(y10) ||
                !cur.ReadF32(y11) || !cur.ReadF32(invGrid))
            {
                return;
            }
            float y = 0.0f, dx = 0.0f, dz = 0.0f;
            if (xIn <= 1.0f - zIn)
            {
                float d1000 = y10 - y00;
                float d0100 = y01 - y00;
                y = (y00 + d1000 * zIn) + d0100 * xIn;
                dx = d0100 * invGrid;
                dz = d1000 * invGrid;
            }
            else
            {
                float d1011 = y10 - y11;
                float d0111 = y01 - y11;
                y = ((y10 + d0111) - d1011 * xIn) - d0111 * zIn;
                dx = d1011 * -invGrid;
                dz = d0111 * -invGrid;
            }
            PushF32Hex(out, "y", y);
            PushF32Hex(out, "dx", dx);
            PushF32Hex(out, "dz", dz);
            break;
        }
        case 8:
        {
            float ox = 0.0f, oz = 0.0f, nx = 0.0f, nz = 0.0f, radius = 0.0f, invGrid = 0.0f;
            int32_t objRange = 0;
            if (!cur.ReadF32(ox) || !cur.ReadF32(oz) || !cur.ReadF32(nx) || !cur.ReadF32(nz) || !cur.ReadF32(radius) ||
                !cur.ReadF32(invGrid) || !cur.ReadI32(objRange) || objRange <= 0)
            {
                return;
            }
            const float maxObjRadius = 25.0f;
            radius += maxObjRadius;
            float xMinF = FloatMin(nx, ox) - radius;
            float xMaxF = FloatMax(nx, ox) + radius;
            float zMinF = FloatMin(nz, oz) - radius;
            float zMaxF = FloatMax(nz, oz) + radius;
            out.Int("x_min", ClampObjRange(ToIntFloor(xMinF * invGrid), objRange));
            out.Int("x_max", ClampObjRange(ToIntFloor(xMaxF * invGrid), objRange));
            out.Int("z_min", ClampObjRange(ToIntFloor(zMinF * invGrid), objRange));
            out.Int("z_max", ClampObjRange(ToIntFloor(zMaxF * invGrid), objRange));
            break;
        }
        case 9:
        {
            float ox = 0.0f, oz = 0.0f, radius = 0.0f, invGrid = 0.0f;
            int32_t objRange = 0;
            if (!cur.ReadF32(ox) || !cur.ReadF32(oz) || !cur.ReadF32(radius) || !cur.ReadF32(invGrid) ||
                !cur.ReadI32(objRange) || objRange <= 0)
            {
                return;
            }
            float xMinF = ox - radius;
            float xMaxF = ox + radius;
            float zMinF = oz - radius;
            float zMaxF = oz + radius;
            out.Int("x_min", ClampObjRange(ToIntFloor(xMinF * invGrid), objRange));
            out.Int("x_max", ClampObjRange(ToIntFloor(xMaxF * invGrid), objRange));
            out.Int("z_min", ClampObjRange(ToIntFloor(zMinF * invGrid), objRange));
            out.Int("z_max", ClampObjRange(ToIntFloor(zMaxF * invGrid), objRange));
            break;
        }
    }
}
