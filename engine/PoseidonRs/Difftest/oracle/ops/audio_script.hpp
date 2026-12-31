#pragma once

// What the comparisons of poseidon-audio have in common: reading an input as a script, and
// reaching private members of the engine's classes.

#include "../Oracle.hpp"

#include <cstdio>
#include <cstring>
#include <string>

// Reads steps and their numbers from the bytes of an input. Gives zeros when they run out.
class Script
{
  public:
    explicit Script(const std::string& data) : _data(data) {}

    bool Done() const { return _pos >= _data.size(); }
    int Byte() { return Done() ? 0 : static_cast<uint8_t>(_data[_pos++]); }
    bool Flag() { return Byte() % 2 != 0; }
    int Below(int limit) { return Byte() % limit; }
    uint32_t Bits()
    {
        uint32_t bits = 0;
        for (int i = 0; i < 4; i++)
        {
            bits |= static_cast<uint32_t>(Byte()) << (8 * i);
        }
        return bits;
    }
    // Mostly plain numbers that are often equal, sometimes anything at all.
    float Float()
    {
        static const float odd[] = {0.0f,   -0.0f, 1.0f, -1.0f, 1e-9f, 1e-8f, 1e-20f, 1e30f,
                                    100.0f, 0.01f, 2.5f, 10.0f, 1e6f,  3e9f,  0.1f,   -100.0f};
        const int kind = Byte();
        if (kind < 16)
        {
            return odd[kind];
        }
        if (kind < 24)
        {
            const uint32_t bits = Bits();
            float value;
            memcpy(&value, &bits, sizeof(value));
            // Which NaN comes out of a calculation is up to the compiler.
            return value == value ? value : 0.5f;
        }
        return static_cast<float>(kind - 24) / 64.0f;
    }

  private:
    const std::string& _data;
    size_t _pos = 0;
};

inline std::string Hex(float value)
{
    uint32_t bits;
    memcpy(&bits, &value, sizeof(bits));
    char text[16];
    snprintf(text, sizeof(text), "%08x", value == value ? bits : 0x7fc00000u);
    return text;
}

// Makes Name()(object) refer to a private member.
template <class Tag, typename Tag::Type Member>
struct PrivateMember
{
    friend typename Tag::Type Reach(Tag) { return Member; }
};
#define PRIVATE_MEMBER(Name, Class, Member, ...)               \
    struct Name                                                \
    {                                                          \
        using Type = __VA_ARGS__;                              \
        friend Type Reach(Name);                               \
    };                                                         \
    template struct PrivateMember<Name, &Class::Member>;
