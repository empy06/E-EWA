#include "Oracle.hpp"

#include <Evaluator/EvalState.hpp>
#include <Evaluator/EvaluatorHost.hpp>
#include <Evaluator/SqsRunner.hpp>
#include <Evaluator/Validate.hpp>
#include <Poseidon/IO/ParamFile/ParamFile.hpp>
#include <Poseidon/IO/Serialization/ParamArchive.hpp>
#include <Random/randomGen.hpp>

#include <fstream>
#include <sstream>
#include <utility>
#include <vector>

#include <sys/resource.h>
#include <unistd.h>

using namespace Poseidon;

void InitScriptingDefaults();

namespace
{
std::string_view View(const RString& text)
{
    return {text.Data(), static_cast<size_t>(text.GetLength())};
}

// Texts that show what the evaluator passes on.
struct Texts : GameStateInfoFunctions
{
    // Storing an array in itself reports EvalDim without the two numbers, which prints garbage.
    bool sizes = false;
    mutable std::vector<std::pair<std::string, std::string>> shown;

    const char* GetErrorString(EvalError error) const override
    {
        switch (error)
        {
            case EvalOper:
                return "operator <%s>";
            case EvalType:
                return "100%% type %s, not %s";
            case EvalDim:
                return sizes ? "size %d, not %d" : "size";
            case EvalDivZero:
                return "zero";
            default:
                return "other";
        }
    }
    RString GetTypeName(GameType type) const override
    {
        switch (type)
        {
            case GameScalar:
                return "Number";
            case GameArray:
                return "Array";
            case GameBool:
                return ""; // left out of lists
            case GameString:
                return "String";
            case GameNothing:
                return "Nothing";
            case GameIf:
                return "If";
            case GameForTo:
                return "ForTo";
            case GameVoid:
                return "Anything";
            default:
                return "Other";
        }
    }
    void DisplayErrorMessage(const char* position, const char* error) const override
    {
        if (shown.size() < 1000)
        {
            shown.emplace_back(position, error);
        }
    }
};
Texts texts;

GameState& Mutable(const GameState* state)
{
    return const_cast<GameState&>(*state);
}

GameValue Error(const GameState* state, GameValuePar arg)
{
    const int code = toInt((float)arg);
    // The others need arguments.
    if (code >= 0 && code <= EvalBreak && code != EvalOper && code != EvalType && code != EvalDim)
    {
        state->SetError(EvalError(code));
    }
    return GameValue();
}

GameValue Freeze(const GameState*, GameValuePar arg)
{
    GameValue value = arg;
    value.SetReadOnly(true);
    return value;
}

// Commands that use the interface of the evaluator the way the game does. The Rust side has the
// same ones.
void RegisterTestCommands(EvalState& state)
{
    state.NewType("OBJECT", MockGameObject, nullptr, "Object");
    state.NewType("GROUP", MockGameGroup, nullptr, "Group");

    const GameType any = GameVoid;
    auto function = [&](GameType result, const char* name, ProcUnary proc, GameType arg)
    { state.NewFunction(GameFunction(result, name, proc, arg)); };
    auto oper = [&](const char* name, ProcBinary proc)
    { state.NewOperator(GameOperator(GameNothing, name, ::function, proc, GameString, any)); };

    function(GameAny, "tEvaluate", [](const GameState* s, GameValuePar a) { return s->Evaluate((RString)a); },
             GameString);
    function(GameAny, "tRun", [](const GameState* s, GameValuePar a) { return s->EvaluateMultiple((RString)a); },
             GameString);
    function(GameBool, "tBool", [](const GameState* s, GameValuePar a) -> GameValue
             { return s->EvaluateBool((RString)a); }, GameString);
    function(GameBool, "tCheck", [](const GameState* s, GameValuePar a) -> GameValue
             { return s->CheckEvaluate((RString)a); }, GameString);
    function(GameNothing, "tExecute",
             [](const GameState* s, GameValuePar a)
             {
                 Mutable(s).Execute((RString)a);
                 return GameValue();
             },
             GameString);
    function(GameNothing, "tError", Error, GameScalar);
    function(GameNothing, "tSize",
             [](const GameState* s, GameValuePar a)
             {
                 const GameArrayType& array = a;
                 s->SetError(EvalDim, array.Size(), 3);
                 return GameValue();
             },
             GameArray);
    function(GameNothing, "tType",
             [](const GameState* s, GameValuePar a)
             {
                 s->TypeError(GameType(GameArray | GameString | MockGameGroup), a.GetType());
                 return GameValue();
             },
             any);
    function(GameScalar, "tErrorPos", [](const GameState* s, GameValuePar) -> GameValue
             { return float(s->GetLastErrorPos()); }, any);
    function(GameString, "tErrorText", [](const GameState* s, GameValuePar) -> GameValue
             { return s->GetLastErrorText(); }, any);
    function(GameArray, "tFreeze", Freeze, GameArray);
    function(GameAny, "tGet", [](const GameState* s, GameValuePar a) { return s->VarGet((RString)a); }, GameString);
    function(GameNothing, "tDeclare",
             [](const GameState* s, GameValuePar a)
             {
                 Mutable(s).VarLocal((RString)a);
                 return GameValue();
             },
             GameString);
    function(GameNothing, "tDelete",
             [](const GameState* s, GameValuePar a)
             {
                 Mutable(s).VarDelete((RString)a);
                 return GameValue();
             },
             GameString);
    function(GameBool, "tIsReadOnly", [](const GameState* s, GameValuePar a) -> GameValue
             { return s->VarReadOnly((RString)a); }, GameString);
    function(GameBool, "tIsName", [](const GameState* s, GameValuePar a) -> GameValue
             { return s->IdtfGoodName((RString)a); }, GameString);

    oper("tSet",
         [](const GameState* s, GameValuePar a, GameValuePar b)
         {
             Mutable(s).VarSet((RString)a, b);
             return GameValue();
         });
    oper("tSetFixed",
         [](const GameState* s, GameValuePar a, GameValuePar b)
         {
             Mutable(s).VarSet((RString)a, b, true);
             return GameValue();
         });
    oper("tSetAsLocal",
         [](const GameState* s, GameValuePar a, GameValuePar b)
         {
             Mutable(s).VarSet((RString)a, b, false, true);
             return GameValue();
         });
    oper("tSetLocal",
         [](const GameState* s, GameValuePar a, GameValuePar b)
         {
             s->VarSetLocal((RString)a, b);
             return GameValue();
         });
    oper("tSetLocalAs",
         [](const GameState* s, GameValuePar a, GameValuePar b)
         {
             s->VarSetLocal((RString)a, b, true, true);
             return GameValue();
         });
    // Deletes a variable that the game holds on to: VarSet with nil.
    oper("tClear",
         [](const GameState* s, GameValuePar a, GameValuePar)
         {
             Mutable(s).VarSet((RString)a, GameValue());
             return GameValue();
         });
}

// The table that GRandGen.RandomValue() reads. It is random but always the same; this one is
// easier to reproduce.
void FixRandomNumbers()
{
    struct Layout
    {
        int seed;
        short seeds[RandomTable::Size];
        short values[RandomTable::Size];
    };
    static_assert(sizeof(Layout) == sizeof(RandomGenerator));
    Layout& layout = reinterpret_cast<Layout&>(GRandGen);
    layout.seed = 0;
    for (int i = 0; i < RandomTable::Size; i++)
    {
        layout.values[i] = (i * 20011 + 7) & (RandomTable::Size - 1);
    }
}

// Not enough for the arrays that Rust refuses to make.
void LimitMemory()
{
    size_t pages = 0;
    std::ifstream("/proc/self/statm") >> pages;
    const rlim_t limit = pages * sysconf(_SC_PAGESIZE) + (256 << 20);
    const rlimit memory{limit, limit};
    setrlimit(RLIMIT_AS, &memory);
}

void Prepare(bool sizes = false)
{
    InitScriptingDefaults();
    GameState::SetDefaultInfoFunctions(&texts);
    texts.sizes = sizes;
    texts.shown.clear();
    FixRandomNumbers();
    LimitMemory();
}

struct TestState : EvalState
{
    TestState()
    {
        Init();
        RegisterEvalCommands();
        RegisterTestCommands(*this);
    }
};

class ValueDump
{
    Oracle::Dump& _out;
    std::vector<const GameData*> _arrays;
    int _depth = 0;

  public:
    explicit ValueDump(Oracle::Dump& out) : _out(out) {}

    void Value(GameValuePar value)
    {
        const GameType type = value.GetType();
        _out.Int("type", static_cast<uint32_t>(type));
        _out.Int("nil", value.GetNil());
        if (type == GameScalar && !value.GetNil())
        {
            _out.Float("number", value);
        }
        if (type != GameArray || value.GetNil())
        {
            const RString text = value.GetDebugText();
            _out.Blob("size", text.Data(), text.GetLength());
            _out.Text("text", View(text).substr(0, 300));
            return;
        }
        // Which array it is, to see which are shared.
        for (size_t i = 0; i < _arrays.size(); i++)
        {
            if (_arrays[i] == value.GetData())
            {
                _out.Int("same as", i);
                return;
            }
        }
        _arrays.push_back(value.GetData());
        const GameArrayType& items = value;
        _out.Int("items", items.Size());
        _out.Int("fixed", value.GetReadOnly());
        if (_depth == 0)
        {
            const RString text = value.GetDebugText();
            _out.Blob("size", text.Data(), text.GetLength());
            _out.Text("text", View(text).substr(0, 300));
        }
        if (_depth < 20)
        {
            _depth++;
            for (int i = 0; i < items.Size() && i < 100; i++)
            {
                Value(items[i]);
            }
            _depth--;
        }
    }

    void Variables(const VarBankType& variables)
    {
        _out.Int("variables", variables.NItems());
        variables.ForEach(
            [](const GameVariable& variable, const VarBankType*, void* self)
            {
                auto* dump = static_cast<ValueDump*>(self);
                dump->_out.Text("name", View(variable._name));
                dump->_out.Int("read only", variable._readOnly);
                dump->Value(variable._value);
            },
            this);
    }
};

void DumpError(Oracle::Dump& out, const GameState& state)
{
    out.Int("error", state.GetLastError());
    out.Int("error pos", state.GetLastErrorPos());
    out.Text("error text", View(state.GetLastErrorText()));
}

void DumpShown(Oracle::Dump& out)
{
    out.Int("shown", texts.shown.size());
    for (size_t i = 0; i < texts.shown.size() && i < 20; i++)
    {
        out.Text("place", texts.shown[i].first);
        out.Text("message", texts.shown[i].second);
    }
    texts.shown.clear();
}

void DumpOutput(Oracle::Dump& out, const std::string& output)
{
    out.Blob("size", output.data(), output.size());
    out.Text("output", std::string_view(output).substr(0, 1000));
}

using Run = GameValue (*)(GameState& state, const char* text);

const Run runs[] = {
    [](GameState& s, const char* text) { return s.EvaluateMultiple(text); },
    [](GameState& s, const char* text) { return s.EvaluateMultiple(text, true); },
    [](GameState& s, const char* text) { return s.Evaluate(text); },
    [](GameState& s, const char* text)
    {
        s.Execute(text);
        return GameValue();
    },
    [](GameState& s, const char* text) -> GameValue { return s.EvaluateBool(text); },
    [](GameState& s, const char* text) -> GameValue { return s.EvaluateMultipleBool(text, true); },
    [](GameState& s, const char* text) -> GameValue { return s.CheckEvaluate(text); },
    [](GameState& s, const char* text) -> GameValue { return s.CheckEvaluateBool(text); },
    [](GameState& s, const char* text) -> GameValue { return s.CheckExecute(text); },
};

// Run a script in every way there is, each time in a new state.
void RunScript(Oracle::Dump& out, const std::string& text)
{
    for (const Run run : runs)
    {
        for (const bool locals : {true, false})
        {
            TestState state;
            ValueDump dump(out);
            GameVarSpace vars;
            if (locals)
            {
                state.BeginContext(&vars);
            }
            const GameValue value = run(state, text.c_str()); // kept, so that no array takes its place
            dump.Value(value);
            DumpError(out, state);
            DumpShown(out);
            DumpOutput(out, state.getOutput());
            if (locals)
            {
                state.EndContext();
                dump.Variables(vars._vars);
            }
            dump.Variables(state.GetVariables());
        }
    }
}

std::string ReadPrepared(const Oracle::Input& in)
{
    std::ifstream file(in.path + ".sqf", std::ios::binary);
    std::stringstream text;
    text << file.rdbuf();
    return text.str();
}
} // namespace

// Input: a script.
ORACLE_OP(script_text)
{
    Prepare();
    RunScript(out, in.data);
}

// Input: anything. The script is in the file <input>.sqf, prepared by the Rust side.
ORACLE_OP(script_gen)
{
    Prepare();
    RunScript(out, ReadPrepared(in));
}

// As script_gen, for scripts that take long: run them once.
ORACLE_OP(script_hostile)
{
    Prepare();
    TestState state;
    ValueDump dump(out);
    GameVarSpace vars;
    state.BeginContext(&vars);
    const GameValue value = state.EvaluateMultiple(ReadPrepared(in).c_str());
    dump.Value(value);
    DumpError(out, state);
    state.EndContext();
    dump.Variables(vars._vars);
    dump.Variables(state.GetVariables());
}

// As script_gen, but each line is an expression of its own.
ORACLE_OP(script_ops)
{
    Prepare(true);
    TestState state;
    std::istringstream lines(ReadPrepared(in));
    std::string line;
    while (std::getline(lines, line))
    {
        GameVarSpace vars;
        state.BeginContext(&vars);
        ValueDump dump(out);
        const GameValue value = state.EvaluateMultiple(line.c_str());
        dump.Value(value);
        DumpError(out, state);
        out.Int("ok", state.CheckEvaluate(line.c_str()));
        DumpError(out, state);
        state.EndContext();
    }
    DumpShown(out);

    AutoArray<RStringS> names;
    const auto all = [](const char*) { return true; };
    state.AppendNularOpList(names, all);
    state.AppendFunctionList(names, all);
    state.AppendOperatorList(names, all);
    for (int i = 0; i < names.Size(); i++)
    {
        out.Text("command", static_cast<const char*>(names[i]));
    }
}

// Input: an SQS script.
ORACLE_OP(script_sqs)
{
    Prepare();
    SqsRunner runner("test");
    runner.parse(in.data);
    for (const SqsLine& line : runner.lines())
    {
        out.Text("wait", line.waitUntil);
        out.Text("suspend", line.suspendUntil);
        out.Text("condition", line.condition);
        out.Text("statement", line.statement);
    }
    for (const SqsLabel& label : runner.labels())
    {
        out.Text("label", label.name);
        out.Int("line", label.line);
    }
    TestState state;
    GameArrayType arguments;
    arguments.Add(GameValue(42.0f));
    arguments.Add(GameValue("text"));
    for (const GameValue& argument : {GameValue(arguments), GameValue()})
    {
        out.Int("result", runner.run(state, argument));
        DumpShown(out);
        DumpOutput(out, state.getOutput());
        ValueDump(out).Variables(state.GetVariables());
    }
}

static void DumpSummary(Oracle::Dump& out, const ValidationSummary& summary)
{
    out.Int("passed", summary.passed);
    out.Int("failed", summary.failed);
    out.Int("skipped", summary.skipped);
    for (const ValidationResult& result : summary.results)
    {
        out.Text("source", result.source);
        out.Int("index", result.index);
        out.Text("status", result.status);
        out.Text("error", result.error);
        out.Text("code", result.code);
    }
}

// Input: any text. The folder <input>.docs has it as a.md and b.json.
ORACLE_OP(script_tool)
{
    Prepare();
    // The tool has no messages.
    GameState::SetDefaultInfoFunctions(nullptr);
    EvaluatorHost host;
    for (const EvaluatorRunResult& result : {
             host.EvaluateExpression(in.data),
             host.EvaluateInlineSqs(in.data),
             host.EvaluateSqfFile(in.path, false, {"a", "b c"}),
             host.EvaluateSqfFile(in.path, true),
             host.EvaluateSqsFile(in.path),
             host.EvaluateSqsFile(in.path, {"a"}),
         })
    {
        out.Int("exit code", result.exitCode);
        out.Text("output", result.stdoutText);
        out.Text("errors", result.stderrText);
    }
    host.SetVerbose(true);
    DumpSummary(out, host.ValidateBook(in.path + ".docs"));
    DumpSummary(out, host.ValidateRef(in.path + ".docs"));
    host.SetVerbose(false);
    DumpSummary(out, host.ValidateBook(in.path + ".docs"));
    DumpSummary(out, host.ValidateRef(in.path + ".docs"));
}

static LSError SerializeVariables(ParamArchive& archive, GameState& state)
{
    archive.SetParams(&state);
    return archive.Serialize("Variables", state.GetVariables(), 1);
}

// Input: a script. Save the variables it leaves and load them again.
ORACLE_OP(script_save)
{
    Prepare();
    const std::string path = in.path + ".script_save.bin";
    {
        TestState state;
        state.EvaluateMultiple(in.data.c_str());
        ParamArchiveSave archive(13);
        out.Int("save", SerializeVariables(archive, state) != LSOK);
        QOStream text;
        archive.GetParamFile()->Save(text, 0);
        out.Blob("size", text.str(), text.pcount());
        out.Text("text", std::string_view(text.str(), text.pcount()).substr(0, 4000));
        archive.SaveBin(path.c_str());
    }
    TestState state;
    ParamArchiveLoad archive;
    archive.LoadBin(path.c_str());
    archive.FirstPass();
    out.Int("load", SerializeVariables(archive, state) != LSOK);
    archive.SecondPass();
    out.Int("second pass", SerializeVariables(archive, state) != LSOK);
    ValueDump(out).Variables(state.GetVariables());
}

// Input: the text of a saved game.
ORACLE_OP(script_load)
{
    Prepare();
    // The engine library registers its own. This is about the variables, not about ParamFile.
    static PreprocessorFunctions preprocessor;
    static EvaluatorFunctions evaluator;
    ParamFile::SetDefaultPreprocFunctions(&preprocessor);
    ParamFile::SetDefaultEvalFunctions(&evaluator);
    TestState state;
    ParamArchiveLoad archive;
    archive.Load(in.path.c_str());
    archive.FirstPass();
    out.Int("load", SerializeVariables(archive, state) != LSOK);
    ValueDump(out).Variables(state.GetVariables());
}
