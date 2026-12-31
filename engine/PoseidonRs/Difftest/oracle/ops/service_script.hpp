#pragma once

// The input of some ops in service*.cpp: bytes that are read as a list of steps with their numbers.
// Keep in step with Script in Difftest/src/ops/service/script.rs. Behind the end, all bytes are 0.

#include <climits>
#include <cstdint>
#include <iterator>
#include <string>

namespace Oracle
{
class ServiceScript
{
  public:
    explicit ServiceScript(const std::string& data) : _data(data) {}

    bool Done() const { return _pos >= _data.size(); }
    int Byte() { return Done() ? 0 : static_cast<uint8_t>(_data[_pos++]); }
    bool Flag() { return Byte() % 2 != 0; }
    int Below(int limit) { return Byte() % limit; }
    // Often one that is special.
    int Int()
    {
        static const int odd[] = {0, 1, -1, 2302, 8, 65535, 65536, INT_MAX, INT_MIN, 14};
        const int kind = Byte();
        if (kind < 200)
        {
            return odd[kind % std::size(odd)];
        }
        uint32_t bits = 0;
        for (int i = 0; i < 4; i++)
        {
            bits |= static_cast<uint32_t>(Byte()) << (8 * i);
        }
        return static_cast<int>(bits);
    }
    int64_t Long()
    {
        const int64_t high = Int();
        return static_cast<int64_t>(static_cast<uint64_t>(high) << 32 | static_cast<uint32_t>(Int()));
    }
    // One that may be meant, or any bytes.
    std::string Text()
    {
        static const char* const usual[] = {"",
                                            "https://master.example",
                                            "http://master.example/",
                                            "master.example",
                                            "/",
                                            "https://",
                                            "http://",
                                            "HTTPS://a",
                                            "10.0.0.5:2302",
                                            "[::1]:2302",
                                            ":2302",
                                            "host:",
                                            "host: +7x",
                                            "host:-5",
                                            "host:4294967298",
                                            "host:99999999999999999999",
                                            "host:-99999999999999999999",
                                            "a:b:1",
                                            "client",
                                            "coop 8 & more",
                                            "effects-pack",
                                            "\"quoted\\\"\n",
                                            "\xc3\xa9~_-.",
                                            "10.0.0.5"};
        const int kind = Byte();
        if (kind < 192)
        {
            return usual[kind % std::size(usual)];
        }
        std::string text;
        for (int i = kind % 24; i > 0; i--)
        {
            text += static_cast<char>(Byte());
        }
        return text;
    }

  private:
    const std::string& _data;
    size_t _pos = 0;
};
} // namespace Oracle
