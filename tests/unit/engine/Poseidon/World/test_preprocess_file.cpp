// The script command preprocessFile. Unlike configs, it looks for included files only under the
// name that is written, not next to the including file.

#include <Evaluator/express.hpp>

#include <catch2/catch_test_macros.hpp>

#include <filesystem>
#include <fstream>
#include <string>

GameValue StringPreprocess(const GameState* state, GameValuePar oper1);

namespace
{
class TemporaryFolder
{
    std::filesystem::path _start = std::filesystem::current_path();
    std::filesystem::path _folder = std::filesystem::temp_directory_path() / "poseidon_preprocess_file";

  public:
    TemporaryFolder()
    {
        std::filesystem::remove_all(_folder);
        std::filesystem::create_directories(_folder / "scripts");
        std::filesystem::current_path(_folder);
    }
    ~TemporaryFolder()
    {
        std::filesystem::current_path(_start);
        std::filesystem::remove_all(_folder);
    }
};

void Write(const char* path, const char* text)
{
    std::ofstream(path, std::ios::binary) << text;
}

std::string Preprocess(const char* name)
{
    const RString text = StringPreprocess(nullptr, GameValue(RString(name)));
    return std::string(text, text.GetLength());
}
} // namespace

TEST_CASE("preprocessFile expands macros and includes", "[script][preprocessor]")
{
    TemporaryFolder folder;
    Write("numbers.hpp", "#define TWICE(x) x + x");
    Write("scripts/main.sqf", "#include \"numbers.hpp\"\n_a = TWICE(4);");
    CHECK(Preprocess("main.sqf") == "\n_a = 4 + 4;");
}

TEST_CASE("preprocessFile returns an empty string on errors", "[script][preprocessor]")
{
    TemporaryFolder folder;
    Write("scripts/beside.hpp", "#define A 1");
    Write("scripts/include.sqf", "_a = 1;\n#include \"beside.hpp\"\n");
    Write("scripts/open.sqf", "_a = 1;\n#ifdef A\n");
    CHECK(Preprocess("include.sqf").empty());
    CHECK(Preprocess("open.sqf").empty());
    // Not found gives an empty name, which exists on Linux and is an empty file. On Windows it is an error.
    CHECK(Preprocess("missing.sqf").find_first_not_of('\n') == std::string::npos);
}
