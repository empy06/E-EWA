#include "Oracle.hpp"

#include <Random/randomGen.hpp>

#include <cstdint>
#include <cstring>

namespace
{
class Cursor
{
  public:
    Cursor(const char* data, size_t size) : _data(data), _size(size) {}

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

    bool ReadU8(uint8_t& out)
    {
        if (_pos + 1 > _size)
        {
            return false;
        }
        out = static_cast<uint8_t>(_data[_pos++]);
        return true;
    }

    bool ReadFiniteF32(float& out)
    {
        int32_t bits = 0;
        if (!ReadI32(bits))
        {
            return false;
        }
        float v = 0.0f;
        memcpy(&v, &bits, 4);
        // Keep inputs finite so NaN payload differences are not reported.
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
} // namespace

// Input: i32 seed1, i32 seed2, then a sequence of (u8 op, args...).
ORACLE_OP(random)
{
    Cursor cur(in.data.data(), in.data.size());
    int32_t seed1 = 0;
    int32_t seed2 = 0;
    cur.ReadI32(seed1);
    cur.ReadI32(seed2);

    RandomTable table(seed1);
    RandomGenerator gen(seed1, seed2);

    int32_t step = 0;
    uint8_t op = 0;
    while (cur.ReadU8(op) && step < 256)
    {
        const std::string key = "op" + std::to_string(step++);
        switch (op % 9)
        {
            case 0:
            {
                int32_t i = 0;
                if (!cur.ReadI32(i))
                    return;
                out.Int(key + ".tbl", table(i));
                break;
            }
            case 1:
            {
                int32_t x = 0, z = 0;
                if (!cur.ReadI32(x) || !cur.ReadI32(z))
                    return;
                out.Int(key + ".seed2", table.Seed(x, z));
                break;
            }
            case 2:
            {
                int32_t x = 0, z = 0;
                if (!cur.ReadI32(x) || !cur.ReadI32(z))
                    return;
                out.Int(key + ".seed2_ref", table.SeedRef(x, z));
                break;
            }
            case 3:
            {
                int32_t x = 0, z = 0, y = 0;
                if (!cur.ReadI32(x) || !cur.ReadI32(z) || !cur.ReadI32(y))
                    return;
                out.Int(key + ".seed3", table.Seed(x, z, y));
                break;
            }
            case 4:
            {
                int32_t s = 0;
                if (!cur.ReadI32(s))
                    return;
                out.Float(key + ".val_s", gen.RandomValue(s));
                break;
            }
            case 5:
            {
                out.Float(key + ".next", gen.RandomValue());
                break;
            }
            case 6:
            {
                int32_t s = 0;
                if (!cur.ReadI32(s))
                    return;
                gen.SetSeed(s);
                out.Int(key + ".set_seed", s);
                break;
            }
            case 7:
            {
                float a = 0, b = 0, c = 0;
                if (!cur.ReadFiniteF32(a) || !cur.ReadFiniteF32(b) || !cur.ReadFiniteF32(c))
                    return;
                out.Float(key + ".gauss", gen.Gauss(a, b, c));
                break;
            }
            case 8:
            {
                float a = 0, b = 0;
                if (!cur.ReadFiniteF32(a) || !cur.ReadFiniteF32(b))
                    return;
                out.Float(key + ".pm", gen.PlusMinus(a, b));
                break;
            }
        }
    }
}
