#include "Oracle.hpp"

#include <Poseidon/UI/Locale/Stringtable/CodepageTranscode.hpp>
#include <Poseidon/UI/Locale/Stringtable/Stringtable.hpp>
#include <Poseidon/UI/Locale/SupportedLanguages.hpp>

#include <algorithm>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <vector>

using namespace Poseidon;

static std::vector<std::string> Split(const std::string& text, char separator)
{
    std::vector<std::string> parts;
    size_t start = 0;
    while (start <= text.size())
    {
        const size_t end = std::min(text.find(separator, start), text.size());
        parts.push_back(text.substr(start, end - start));
        start = end + 1;
    }
    return parts;
}

static std::vector<std::string> Lines(const std::string& path)
{
    std::ifstream file(path, std::ios::binary);
    return Split(std::string(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>()), '\n');
}

static std::string_view View(const RString& text)
{
    return std::string_view(text, text.GetLength());
}

// Input: several files in one. The Rust side has unpacked them to <input>.d, and has written
// texts to look up to <input>.keys and what to do to <input>.actions.
ORACLE_OP(stringtable)
{
    const std::vector<std::string> keys = Lines(in.path + ".keys");
    const std::vector<std::string> actions = Lines(in.path + ".actions");
    std::filesystem::current_path(in.path + ".d");
    GLanguage = "";
    int registered = 0;
    for (const std::string& line : actions)
    {
        out.Text("action", line);
        const std::vector<std::string> action = Split(line, '\t');
        if (action[0] == "load")
        {
            LoadStringtable(action[1].c_str(), action[2].c_str(), 0, action[3] == "1");
        }
        else if (action[0] == "language")
        {
            out.Int("result", SetLanguage(action[1].c_str()));
        }
        else if (action[0] == "clear")
        {
            ClearStringtable();
            registered = 0;
        }
        else if (action[0] == "lookup")
        {
            for (const std::string& key : keys)
            {
                out.Text("found", View(LookupStringtableCsv(action[1].c_str(), key.c_str())));
            }
            continue;
        }
        else if (action[0] == "register")
        {
            for (const std::string& key : keys)
            {
                const int id = RegisterString(key.c_str());
                out.Int("id", id);
                registered += id >= 0;
            }
        }
        out.Text("language", View(GLanguage));
        out.Int("generation", GetLanguageGeneration());
        for (const std::string& key : keys)
        {
            out.Text("text", View(LocalizeString(key.c_str())));
            out.Text("fallback", LocalizeStringWithFallback(key.c_str(), "fallback"));
            for (const char* prefix : {"@", "$", ""})
            {
                out.Text("localized", View(Localize((prefix + key).c_str())));
            }
            const RString decoded = DecodeLegacyTextToRString(key.c_str(), CodepageForLanguage(GLanguage));
            out.Text("decoded", View(decoded));
        }
        for (int id = -1; id <= registered; id++)
        {
            out.Text("registered", View(LocalizeString(id)));
        }
    }
}

// Input: names of languages, one per line.
ORACLE_OP(languages)
{
    for (const std::string& line : Split(in.data, '\n'))
    {
        out.Int("index", CfgLib::FindSupportedLanguageIndex(line));
        out.Text("name", CfgLib::NormalizeSupportedLanguage(line));
        out.Text("fallback", CfgLib::NormalizeSupportedLanguage("?", line));
        out.Int("codepage", static_cast<int>(CodepageForLanguage(line.c_str())));
    }
}
