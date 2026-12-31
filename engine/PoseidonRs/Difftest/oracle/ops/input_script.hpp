#pragma once

// The input of the ops in input*.cpp: bytes that are read as a list of steps with their numbers.
// Keep in step with Script in Difftest/src/ops/input.rs. Behind the end, all bytes are 0.

#include <cmath>
#include <cstdint>
#include <cstring>
#include <string>

namespace Oracle
{
class Script
{
  public:
    explicit Script(const std::string& data) : _data(data) {}

    bool Done() const { return _pos >= _data.size(); }
    uint8_t Byte() { return _pos < _data.size() ? static_cast<uint8_t>(_data[_pos++]) : 0; }
    bool Flag() { return (Byte() & 1) != 0; }
    int Below(int count) { return Byte() % count; }
    // Milliseconds, often close to one of the limits that the game has.
    int Passed()
    {
        static const int limits[] = {99, 100, 101, 199, 200, 201, 399, 400, 401, 50, 1, 0};
        const int byte = Byte();
        return byte < 160 ? byte : limits[byte % 12];
    }
    int16_t Short()
    {
        const int low = Byte();
        return static_cast<int16_t>(low | Byte() << 8);
    }
    int32_t Int()
    {
        uint32_t value = 0;
        for (int i = 0; i < 4; i++)
            value |= static_cast<uint32_t>(Byte()) << 8 * i;
        return static_cast<int32_t>(value);
    }
    // From -4 to 4.
    float Unit() { return static_cast<float>(Short()) / 8192.0f; }
    // Mostly like Unit, sometimes any number that is finite.
    float Number()
    {
        if (Below(8) != 0)
            return Unit();
        const int32_t bits = Int();
        float value;
        memcpy(&value, &bits, sizeof(value));
        return std::isfinite(value) ? value : 0.0f;
    }

  private:
    const std::string& _data;
    size_t _pos = 0;
};
} // namespace Oracle
