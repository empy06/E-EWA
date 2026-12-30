#if !POSEIDON_USE_RUST // looks into the C++ class, which is not there then

#include "Oracle.hpp"

// Preprocessor is only declared in this file. Giving the class next to it another name lets both
// this copy and the engine's own CPreprocessorFunctions exist.
#define CPreprocessorFunctions OraclePreprocessorFunctions
#include <Poseidon/IO/PreprocC/PreprocC.cpp>
#undef CPreprocessorFunctions

#include <Evaluator/express.hpp>
#include <Poseidon/IO/ParamFile/ParamFile.hpp>

#include <filesystem>

#include <unistd.h>

using namespace Poseidon;

// The script command preprocessFile, which has a preprocessor of its own.
GameValue StringPreprocess(const GameState* state, GameValuePar oper1);

namespace
{
class InspectedPreprocessor : public Preprocessor
{
    int _depth = 0;

  protected:
    // Endless includes go on until opening a file fails. That counts as an empty file, so the
    // result depends on "ulimit -n", or on the stack if that is smaller. Count it as a crash.
    QIStream* OnEnterInclude(const char* filename) override
    {
        if (++_depth > 1000)
        {
            abort();
        }
        return Preprocessor::OnEnterInclude(filename);
    }
    void OnExitInclude(QIStream* stream) override
    {
        _depth--;
        Preprocessor::OnExitInclude(stream);
    }

  public:
    // Not initialised by the engine, although reading an empty file looks at it.
    InspectedPreprocessor() { memset(text, 0, sizeof(text)); }
};

void DumpText(Oracle::Dump& out, std::string_view text)
{
    out.Blob("size", text.data(), text.size());
    out.Text("text", text.substr(0, 4096));
}

// Input: any file. The files to read are in the folder <input>.src, prepared by the Rust side.
void Run(const Oracle::Input& in, Oracle::Dump& out)
{
    const std::filesystem::path start = std::filesystem::current_path();
    std::filesystem::current_path(in.path + ".src");
    for (const char* name : {"mission/main.hpp", "mission\\main.hpp", "main.hpp"})
    {
        InspectedPreprocessor preprocessor;
        QOStream inspected;
        const bool ok = preprocessor.Process(&inspected, name);
        out.Int("ok", ok);
        if (!ok)
        {
            out.Int("error", preprocessor.error);
            out.Int("line", preprocessor.curline);
            out.Text("file", std::string_view(preprocessor.filename, preprocessor.filename.GetLength()));
        }
        DumpText(out, std::string_view(inspected.str(), inspected.pcount()));

        QOStream config;
        const bool configOk = ParamFile::DefaultPreprocFunctions()->Preprocess(config, name);
        out.Int("config same", configOk == ok && config.pcount() == inspected.pcount() &&
                                   memcmp(config.str(), inspected.str(), config.pcount()) == 0);
    }
    // Found as "scripts\\main.hpp", because there is no mission folder.
    const RString script = StringPreprocess(nullptr, GameValue(RString("main.hpp")));
    DumpText(out, std::string_view(script, script.GetLength()));
    std::filesystem::current_path(start);
}
} // namespace

ORACLE_OP(preproc_text)
{
    Run(in, out);
}

ORACLE_OP(preproc_gen)
{
    Run(in, out);
}

ORACLE_OP(preproc_depth)
{
    Run(in, out);
}

// Endless or very long work, so do not wait for the usual time limit.
ORACLE_OP(preproc_hostile)
{
    alarm(2);
    Run(in, out);
}

#endif
