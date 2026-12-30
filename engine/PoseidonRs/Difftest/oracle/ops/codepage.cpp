#include "Oracle.hpp"

#include <Poseidon/UI/Locale/Stringtable/CodepageTranscode.hpp>

using namespace Poseidon;

static void DumpText(const std::string& text, Oracle::Dump& out)
{
    const Codepage codepages[] = {Codepage::Utf8, Codepage::CP1252, Codepage::CP1250, Codepage::CP1251};
    out.Int("language", static_cast<int>(CodepageForLanguage(text.c_str())));
    for (Codepage codepage : codepages)
    {
        out.Text("transcoded", TranscodeToUtf8(text, codepage));
        out.Int("selected", static_cast<int>(SelectLegacyTextCodepage(text, codepage)));
        out.Text("decoded", DecodeLegacyTextToUtf8(text, codepage));
        const RString string = DecodeLegacyTextToRString(RString(text.c_str()), codepage);
        out.Text("string", std::string_view(string, string.GetLength()));
    }
}

// Input: texts, one per line. The whole input is one more text.
ORACLE_OP(codepage)
{
    DumpText(in.data, out);
    size_t start = 0;
    while (start <= in.data.size())
    {
        const size_t end = std::min(in.data.find('\n', start), in.data.size());
        DumpText(in.data.substr(start, end - start), out);
        start = end + 1;
    }
}
