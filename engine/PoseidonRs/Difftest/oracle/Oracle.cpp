// Usage: PoseidonOracle <op> [side] < list-of-input-paths
//
// Writes one <input>.<op>.<side>.txt next to each input; side is "cpp" unless given. Every input runs in a forked
// child, so a crash or a hang in the C++ code only affects that input and is recorded as "CRASH".

#include "Oracle.hpp"

#include <Poseidon/Foundation/Framework/AppFrame.hpp>

#include <cinttypes>
#include <cstdio>
#include <cstring>
#include <exception>
#include <fstream>
#include <iostream>
#include <map>
#include <sstream>

#include <fcntl.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

namespace Oracle
{
static std::map<std::string, OpFunction>& Ops()
{
    static std::map<std::string, OpFunction> ops;
    return ops;
}

Registration::Registration(const char* name, OpFunction function)
{
    Ops()[name] = function;
}

void Dump::Line(std::string_view key, const std::string& value)
{
    _text.append(key).append("=").append(value).append("\n");
}

void Dump::Int(std::string_view key, int64_t value)
{
    Line(key, std::to_string(value));
}

void Dump::Float(std::string_view key, float value)
{
    Floats(key, &value, 1);
}

void Dump::Floats(std::string_view key, const float* values, size_t count)
{
    std::string text;
    for (size_t i = 0; i < count; i++)
    {
        uint32_t bits;
        memcpy(&bits, values + i, sizeof(bits));
        char hex[16];
        snprintf(hex, sizeof(hex), i ? " %08x" : "%08x", bits);
        text += hex;
    }
    Line(key, text);
}

void Dump::Text(std::string_view key, std::string_view value)
{
    std::string text = "\"";
    for (unsigned char c : value)
    {
        if (c >= 0x20 && c < 0x7f && c != '"' && c != '\\')
        {
            text += static_cast<char>(c);
        }
        else
        {
            char hex[8];
            snprintf(hex, sizeof(hex), "\\x%02x", c);
            text += hex;
        }
    }
    Line(key, text + "\"");
}

void Dump::Blob(std::string_view key, const void* data, size_t size)
{
    uint64_t hash = 0xcbf29ce484222325; // FNV-1a
    for (size_t i = 0; i < size; i++)
    {
        hash = (hash ^ static_cast<const unsigned char*>(data)[i]) * 0x100000001b3;
    }
    char text[64];
    snprintf(text, sizeof(text), "%zu bytes %016" PRIx64, size, hash);
    Line(key, text);
}

static std::string RunOp(OpFunction op, const std::string& path)
{
    std::ifstream file(path, std::ios::binary);
    std::stringstream data;
    data << file.rdbuf();
    Dump dump;
    try
    {
        op(Input{path, data.str()}, dump);
    }
    catch (const std::bad_alloc&)
    {
        return "CRASH out of memory\n";
    }
    catch (const std::exception&)
    {
        return dump.Result() + "EXCEPTION\n";
    }
    return dump.Result();
}

static void WriteResult(const std::string& path, const std::string& text)
{
    std::ofstream(path, std::ios::binary) << text;
}
} // namespace Oracle

int main(int argc, char** argv)
{
    using namespace Oracle;
    auto op = argc == 2 || argc == 3 ? Ops().find(argv[1]) : Ops().end();
    if (op == Ops().end())
    {
        fprintf(stderr, "usage: %s <op> [side] < input-paths\nops:", argv[0]);
        for (const auto& entry : Ops())
            fprintf(stderr, " %s", entry.first.c_str());
        fprintf(stderr, "\n");
        return 2;
    }

    const std::string side = argc == 3 ? argv[2] : "cpp";
    std::string path;
    while (std::getline(std::cin, path))
    {
        const std::string result = path + "." + op->first + "." + side + ".txt";
        const pid_t child = fork();
        if (child < 0)
        {
            perror("fork");
            return 1;
        }
        if (child == 0)
        {
            // The engine logs damaged input at length; none of that is compared.
            const int null = open("/dev/null", O_WRONLY);
            dup2(null, STDOUT_FILENO);
            dup2(null, STDERR_FILENO);
            const rlimit noCore{0, 0};
            setrlimit(RLIMIT_CORE, &noCore);
            alarm(20);
            WriteResult(result, RunOp(op->second, path));
            _exit(0);
        }
        int status = 0;
        waitpid(child, &status, 0);
        if (!WIFEXITED(status) || WEXITSTATUS(status) != 0)
        {
            WriteResult(result, "CRASH status " + std::to_string(status) + "\n");
        }
    }
    return 0;
}
