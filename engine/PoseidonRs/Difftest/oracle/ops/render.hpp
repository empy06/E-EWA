#pragma once

// The script that is the input of the render_* ops: bytes read as a list of steps with their
// numbers. The counterpart of Script in src/ops/render/mod.rs, which also makes the scripts.

#include "Oracle.hpp"

#include <array>
#include <cmath>
#include <cstring>
#include <string>
#include <vector>

namespace Oracle
{
class Script
{
  public:
    explicit Script(const std::string& data) : _data(data) {}

    bool More() const { return _pos < _data.size(); }
    int Choice(unsigned limit) { return static_cast<int>((Number(1) & 0xff) % limit); }
    bool Flag() { return Choice(2) == 1; }
    int Int() { return static_cast<int>(Number(4)); }
    uint32_t Bits() { return Number(4); }
    float Float()
    {
        const uint32_t bits = Number(4);
        float value;
        memcpy(&value, &bits, sizeof(value));
        return value;
    }
    template <size_t N>
    std::array<float, N> Floats()
    {
        std::array<float, N> values;
        for (float& value : values)
        {
            value = Float();
        }
        return values;
    }

  private:
    uint32_t Number(size_t size)
    {
        // What is missing at the end counts as 0.
        uint32_t value = 0;
        for (size_t i = 0; i < size && More(); i++)
        {
            value |= static_cast<uint32_t>(static_cast<unsigned char>(_data[_pos++])) << (8 * i);
        }
        return value;
    }

    const std::string& _data;
    size_t _pos = 0;
};

// Dumps results of arithmetic. Which sign and which bits a computed NaN has depends in both languages
// on the order in which the compiler puts the operands of + and *, so all of them are written alike.
// Everything else is compared bit for bit.
inline void Computed(Dump& out, std::string_view key, const float* values, size_t count)
{
    std::vector<float> alike(values, values + count);
    for (float& value : alike)
    {
        if (std::isnan(value))
        {
            const uint32_t bits = 0x7fc00000;
            memcpy(&value, &bits, sizeof(value));
        }
    }
    out.Floats(key, alike.data(), count);
}

inline void Computed(Dump& out, std::string_view key, float value)
{
    Computed(out, key, &value, 1);
}

template <class Step>
void Play(const Input& in, Step step)
{
    Script script(in.data);
    for (int i = 0; i < 64 && script.More(); i++)
    {
        step(script);
    }
}
} // namespace Oracle
