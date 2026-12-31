#pragma once

// What the ops in message*.cpp have in common. The input is a script: bytes that are read as
// values, formats and damage. Keep in step with Script in Difftest/src/ops/message.rs.

#include "Oracle.hpp"

#include <Poseidon/Foundation/PoseidonPCH.hpp>
#include <Poseidon/Network/NetworkImpl.hpp>
#include <Poseidon/Network/NetworkMessages.hpp>

#include <spdlog/sinks/base_sink.h>

#include <algorithm>
#include <bit>
#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

namespace Oracle
{
using namespace Poseidon;
using Poseidon::Foundation::LogCategory;
using Poseidon::Foundation::Time;

class Script
{
  public:
    explicit Script(std::string data) : _data(std::move(data)) {}

    bool Done() const { return _pos >= _data.size(); }
    int Byte() { return Done() ? 0 : static_cast<uint8_t>(_data[_pos++]); }
    int Below(int count) { return Byte() % count; }
    uint32_t Bits()
    {
        uint32_t bits = 0;
        for (int i = 0; i < 4; i++)
            bits |= static_cast<uint32_t>(Byte()) << 8 * i;
        return bits;
    }
    int Int()
    {
        static const int odd[] = {0, 1, -1, 63, 64, -64, 127, 128, 8191, 8192, -8192, 65536, INT_MAX, INT_MIN + 1};
        const int kind = Byte();
        if (kind < 100)
            return kind % 10;
        if (kind < 170)
            return static_cast<int8_t>(Byte());
        return kind < 220 ? odd[kind % 14] : static_cast<int>(Bits());
    }
    // Always finite.
    float Float()
    {
        static const float odd[] = {0,     -0.0f, 1,      -1,    0.5f, 2,     H_PI, -H_PI,
                                    1e-9f, 1e9f,  -1e9f, 1e30f, 100,  2.01f, -0.01f, 6.5f};
        const int kind = Byte();
        if (kind < 128)
            return kind / 127.0f;
        if (kind < 200)
            return static_cast<int16_t>(Bits()) / 4096.0f;
        if (kind < 240)
            return odd[kind % 16];
        const float value = std::bit_cast<float>(Bits());
        return std::isfinite(value) ? value : 0.25f;
    }
    // Often a name of the tables.
    std::string Text()
    {
        static const char* const names[] = {"M16",   "supplying", "stand", "binoc", "m16",         "",
                                            "Stand", "AK74",      "id",    "civil", "binoclying", "position"};
        const int kind = Byte();
        if (kind < 180)
            return names[kind % 12];
        std::string text;
        for (int i = kind % 24; i > 0; i--)
            text += static_cast<char>(std::max(Byte(), 1));
        return text;
    }
    std::string Bytes()
    {
        const int kind = Byte();
        const int size = kind < 100 ? 48 : kind < 180 ? 4 : kind < 250 ? kind % 7 : kind;
        std::string bytes;
        for (int i = 0; i < size; i++)
            bytes += static_cast<char>(Byte());
        return bytes;
    }
    Vector3 Vector()
    {
        const float x = Float(), y = Float(), z = Float();
        return Vector3(x, y, z);
    }
    Matrix3 Matrix()
    {
        const bool any = Below(4) == 0;
        Vector3 axes[3];
        for (Vector3& axis : axes)
        {
            axis = Vector();
            if (!any)
            {
                for (int i = 0; i < 3; i++)
                    axis[i] = std::clamp(axis[i], -1.0005f, 1.0005f);
            }
        }
        Matrix3 matrix;
        matrix.SetDirectionAside(axes[0]);
        matrix.SetDirectionUp(axes[1]);
        matrix.SetDirection(axes[2]);
        return matrix;
    }
    NetworkId Id()
    {
        const int creator = Below(3);
        const int id = Int();
        return NetworkId(creator, id);
    }

    size_t Pos() const { return _pos; }
    // Some of the bytes from start on, which another script reads, changed as this one says.
    Script Changed(size_t start)
    {
        std::string part = _data.substr(start, _pos - start);
        Damage(part);
        return Script(part);
    }
    void Damage(std::string& bytes)
    {
        for (int i = Below(4); i > 0 && !bytes.empty(); i--)
        {
            const uint32_t at = Bits();
            bytes[at % bytes.size()] = static_cast<char>(Byte());
        }
    }

  private:
    std::string _data;
    size_t _pos = 0;
};

// Which NaN comes out of a calculation is up to the compiler.
inline float Plain(float value)
{
    return std::isnan(value) ? NAN : value;
}

inline std::string Hex(const char* data, size_t size)
{
    std::string text;
    char part[4];
    for (size_t i = 0; i < size; i++)
    {
        snprintf(part, sizeof(part), "%02x", static_cast<uint8_t>(data[i]));
        text += part;
    }
    return text;
}

inline std::string Hex(float value)
{
    char text[16];
    snprintf(text, sizeof(text), "%08x", std::bit_cast<uint32_t>(value));
    return text;
}

inline std::string Hex(Vector3Par v)
{
    return Hex(Plain(v[0])) + "," + Hex(Plain(v[1])) + "," + Hex(Plain(v[2]));
}

inline std::string Hex(Matrix3Par m)
{
    return Hex(m.DirectionAside()) + "," + Hex(m.DirectionUp()) + "," + Hex(m.Direction());
}

// The errors in the log, without where they are from.
struct Errors : spdlog::sinks::base_sink<std::mutex>
{
    std::vector<std::string> lines;

    static Errors& Get()
    {
        static const std::shared_ptr<Errors> sink = []
        {
            auto added = std::make_shared<Errors>();
            LogDetail::Get(LogCategory::Network)->sinks().push_back(added);
            if (LogDetail::Get(LogCategory::Core) != LogDetail::Get(LogCategory::Network))
                LogDetail::Get(LogCategory::Core)->sinks().push_back(added);
            return added;
        }();
        return *sink;
    }

    // Describes and forgets them. Only the first ones, as there can be very many.
    void Note(Dump& out)
    {
        std::string text;
        for (size_t i = 0; i < std::min<size_t>(lines.size(), 12); i++)
            text += lines[i] + ";";
        out.Int("errors", static_cast<int64_t>(lines.size()));
        out.Text("log", text);
        lines.clear();
    }

  protected:
    void sink_it_(const spdlog::details::log_msg& message) override
    {
        if (message.level < spdlog::level::err)
            return;
        std::string text(message.payload.data(), message.payload.size());
        for (const char* start : {"check failed: ", ") : "})
        {
            if (const size_t at = text.find(start); at != text.npos)
                text = text.substr(at + strlen(start));
        }
        lines.push_back(text);
    }
    void flush_() override {}
};
} // namespace Oracle
