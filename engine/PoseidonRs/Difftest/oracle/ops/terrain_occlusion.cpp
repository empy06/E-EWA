#include "Oracle.hpp"

#include <Poseidon/World/Terrain/Occlusion.hpp>

#include <algorithm>
#include <cstdint>
#include <cstring>
#include <vector>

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

    bool ReadI8(int8_t& out)
    {
        uint8_t b = 0;
        if (!ReadU8(b))
        {
            return false;
        }
        out = static_cast<int8_t>(b);
        return true;
    }

    bool ReadI32(int32_t& out)
    {
        if (_pos + 4 > _size)
        {
            return false;
        }
        uint32_t v = 0;
        memcpy(&v, _data + _pos, 4);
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

    bool ReadFiniteF32(float& out)
    {
        uint32_t bits = 0;
        if (!ReadU32(bits))
        {
            return false;
        }
        float v = 0.0f;
        memcpy(&v, &bits, 4);
        if (!((v - v) == 0.0f))
        {
            v = 0.0f;
        }
        out = v;
        return true;
    }

    bool ReadVec3(Poseidon::Vector3& out)
    {
        float x = 0.0f, y = 0.0f, z = 0.0f;
        if (!ReadFiniteF32(x) || !ReadFiniteF32(y) || !ReadFiniteF32(z))
        {
            return false;
        }
        out = Poseidon::Vector3(x, y, z);
        return true;
    }

  private:
    const char* _data;
    size_t _size;
    size_t _pos = 0;
};

void DumpPoly(Oracle::Dump& out, const std::string& prefix, const Poseidon::OcclusionPoly& poly)
{
    out.Int(prefix + ".n", poly.N());
    for (int i = 0; i < poly.N(); i++)
    {
        const Poseidon::Vector3 v = poly[i];
        const std::string vi = prefix + ".v" + std::to_string(i);
        out.Float(vi + ".x", v.X());
        out.Float(vi + ".y", v.Y());
        out.Float(vi + ".z", v.Z());
    }
}

void DumpBuffer(Oracle::Dump& out, const std::string& prefix, const std::vector<Poseidon::OccZType>& buf)
{
    out.Blob(prefix, buf.data(), buf.size());
}
} // namespace

ORACLE_OP(terrain_occlusion)
{
    Cursor cur(in.data.data(), in.data.size());
    int32_t w = 8;
    int32_t h = 8;
    cur.ReadI32(w);
    cur.ReadI32(h);
    w = std::clamp(w, 1, 64);
    h = std::clamp(h, 1, 64);

    Poseidon::OcclusionPoly poly;
    Poseidon::Occlusion occ(w, h);
    occ.Clear();

    std::vector<Poseidon::OccZType> shadow(static_cast<size_t>(w) * static_cast<size_t>(h),
                                           static_cast<Poseidon::OccZType>(-128));

    int32_t step = 0;
    uint8_t op = 0;
    while (cur.ReadU8(op) && step < 128)
    {
        const std::string key = "op" + std::to_string(step++);
        switch (op % 15)
        {
            case 0:
            {
                uint8_t n = 0;
                if (!cur.ReadU8(n))
                    return;
                poly.Clear();
                const int count = std::min<int>(n, Poseidon::MaxPoly);
                for (int i = 0; i < count; i++)
                {
                    Poseidon::Vector3 v;
                    if (!cur.ReadVec3(v))
                        return;
                    poly.Add(v);
                }
                DumpPoly(out, key, poly);
                break;
            }
            case 1:
            {
                Poseidon::Vector3 normal;
                float d = 0.0f;
                if (!cur.ReadVec3(normal) || !cur.ReadFiniteF32(d))
                    return;
                Poseidon::OcclusionPoly res;
                const bool changed = poly.Clip(res, normal, d);
                out.Int(key + ".changed", changed ? 1 : 0);
                DumpPoly(out, key, res);
                break;
            }
            case 2:
            {
                float cNear = 0.0f, cFar = 0.0f;
                uint32_t flags = 0;
                if (!cur.ReadFiniteF32(cNear) || !cur.ReadFiniteF32(cFar) || !cur.ReadU32(flags))
                    return;
                poly.Clip(cNear, cFar, flags);
                DumpPoly(out, key, poly);
                break;
            }
            case 3:
            {
                bool safe = true;
                for (int i = 0; i < poly.N(); i++)
                {
                    if (std::fabs(poly[i].Z()) <= 1e-6f)
                    {
                        safe = false;
                        break;
                    }
                }
                if (safe)
                {
                    poly.Perspective();
                }
                DumpPoly(out, key, poly);
                break;
            }
            case 4:
            {
                float m[12] = {};
                for (int i = 0; i < 12; i++)
                {
                    if (!cur.ReadFiniteF32(m[i]))
                        return;
                }
                Poseidon::Matrix4 mat(m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10], m[3], m[7], m[11]);
                poly.Transform(mat);
                DumpPoly(out, key, poly);
                break;
            }
            case 5:
            {
                float vol = 0.0f;
                Poseidon::Vector3 cov(0.0f, 0.0f, 0.0f);
                poly.SumXYVolume(vol, cov);
                out.Float(key + ".vol", vol);
                out.Float(key + ".cov.x", cov.X());
                out.Float(key + ".cov.y", cov.Y());
                out.Float(key + ".cov.z", cov.Z());
                break;
            }
            case 6:
            {
                Poseidon::Vector3 sum(0.0f, 0.0f, 0.0f);
                poly.SumCrossProducts(sum);
                out.Float(key + ".cx", sum.X());
                out.Float(key + ".cy", sum.Y());
                out.Float(key + ".cz", sum.Z());
                break;
            }
            case 7:
            {
                Poseidon::Vector3 sum(0.0f, 0.0f, 0.0f);
                int count = 0;
                poly.SumPositions(sum, count);
                out.Float(key + ".sx", sum.X());
                out.Float(key + ".sy", sum.Y());
                out.Float(key + ".sz", sum.Z());
                out.Int(key + ".count", count);
                break;
            }
            case 8:
            {
                occ.Clear();
                std::fill(shadow.begin(), shadow.end(), static_cast<Poseidon::OccZType>(-128));
                DumpBuffer(out, key + ".buf", shadow);
                break;
            }
            case 9:
            {
                int32_t x = 0, yBeg = 0, height = 0;
                int8_t z = 0;
                if (!cur.ReadI32(x) || !cur.ReadI32(yBeg) || !cur.ReadI32(height) || !cur.ReadI8(z))
                    return;
                if (x >= 0 && x < w && yBeg >= 0 && height >= 0)
                {
                    const int clampedH = std::min(height, h - std::min(yBeg, h));
                    if (yBeg < h && clampedH > 0)
                    {
                        occ.RenderSpan(shadow.data() + x * h, yBeg, clampedH, z);
                    }
                }
                DumpBuffer(out, key + ".buf", shadow);
                break;
            }
            case 10:
            {
                occ.RenderProjectedPoly(poly);
                // Re-read into a separate vector via SampleCoverage so shadow stays dedicated to op 8/9/11.
                std::vector<Poseidon::OccZType> readback(shadow.size());
                for (int x = 0; x < w; x++)
                {
                    for (int y = 0; y < h; y++)
                    {
                        int lo = -128, hi = 127;
                        while (lo < hi)
                        {
                            int mid = lo + (hi - lo) / 2;
                            if (occ.SampleCoverage(x, y, 0, 0, static_cast<Poseidon::OccZType>(mid)) > 0.0f)
                            {
                                hi = mid;
                            }
                            else
                            {
                                lo = mid + 1;
                            }
                        }
                        readback[static_cast<size_t>(x) * static_cast<size_t>(h) + static_cast<size_t>(y)] =
                            static_cast<Poseidon::OccZType>(lo);
                    }
                }
                DumpBuffer(out, key + ".buf", readback);
                break;
            }
            case 11:
            {
                int32_t x = 0, y = 0, rw = 0, rh = 0;
                int8_t maxZ = 0;
                if (!cur.ReadI32(x) || !cur.ReadI32(y) || !cur.ReadI32(rw) || !cur.ReadI32(rh) || !cur.ReadI8(maxZ))
                    return;
                if (x >= 0 && y >= 0 && rw > 0 && rh > 0)
                {
                    const int ux = std::min(x, w - 1);
                    const int uy = std::min(y, h - 1);
                    const int urw = std::min(rw, w - ux);
                    const int urh = std::min(rh, h - uy);
                    out.Int(key + ".rect", occ.TestRect(shadow.data() + ux * h + uy, urw, urh, maxZ) ? 1 : 0);
                }
                break;
            }
            case 12:
            {
                Poseidon::Vector3 minV, maxV;
                if (!cur.ReadVec3(minV) || !cur.ReadVec3(maxV))
                    return;
                out.Int(key + ".bbox", occ.TestProjectedBBox(minV, maxV) ? 1 : 0);
                break;
            }
            case 13:
            {
                Poseidon::Vector3 pos;
                if (!cur.ReadVec3(pos))
                    return;
                out.Int(key + ".pt", occ.TestPoint(pos) ? 1 : 0);
                break;
            }
            case 14:
            {
                int32_t x = 0, y = 0, sx = 0, sy = 0;
                int8_t nz = 0;
                if (!cur.ReadI32(x) || !cur.ReadI32(y) || !cur.ReadI32(sx) || !cur.ReadI32(sy) || !cur.ReadI8(nz))
                    return;
                out.Float(key + ".cov", occ.SampleCoverage(x, y, sx, sy, nz));
                break;
            }
        }
    }
}
