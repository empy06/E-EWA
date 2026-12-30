#pragma once

// An oracle op reads one input file with the original C++ code and describes the result with
// Dump. The Rust side (Difftest/src) describes its own result the same way, and the two texts
// must be identical. Register an op by putting ORACLE_OP(name) { ... } in ops/<name>.cpp.

#include <cstdint>
#include <string>
#include <string_view>

namespace Oracle
{
class Dump
{
    std::string _text;

    void Line(std::string_view key, const std::string& value);

  public:
    void Int(std::string_view key, int64_t value);
    // Bit pattern, so that NaN payloads and signed zeros are compared too.
    void Float(std::string_view key, float value);
    void Floats(std::string_view key, const float* values, size_t count);
    // Escaped bytes.
    void Text(std::string_view key, std::string_view value);
    // Length and hash.
    void Blob(std::string_view key, const void* data, size_t size);
    const std::string& Result() const { return _text; }
};

struct Input
{
    std::string path; // the file, for code that opens it by name
    std::string data; // its contents
};

typedef void (*OpFunction)(const Input& in, Dump& out);

struct Registration
{
    Registration(const char* name, OpFunction function);
};
} // namespace Oracle

#define ORACLE_OP(name)                                                   \
    static void name(const Oracle::Input& in, Oracle::Dump& out);         \
    static Oracle::Registration name##Registration(#name, name);          \
    static void name([[maybe_unused]] const Oracle::Input& in, Oracle::Dump& out)
