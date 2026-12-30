#include "Oracle.hpp"

#include <Poseidon/Foundation/Algorithms/Crc.hpp>
#include <Poseidon/IO/ParamFile/ParamFile.hpp>
#include <Poseidon/IO/ParamFile/ParamFileCtx.hpp>
#include <Poseidon/IO/ParamFileExt.hpp>
#include <Poseidon/IO/Streams/SerializeBin.hpp>
#include <Poseidon/UI/Locale/Stringtable/Stringtable.hpp>

#include <unistd.h>

#include <vector>

using namespace Poseidon;

extern void InitParamFileExtDefaults();
extern const ParamEntry* FindConfigParamEntry(const char* path);
extern unsigned int CalculateConfigCRC(const char* path);

namespace Poseidon
{
// As in ParamFileExt.cpp, which keeps the definition to itself.
class PASumCalculator : public Foundation::CRCCalculator
{
};
} // namespace Poseidon

namespace
{
// Access to a private member: explicit instantiation may name it.
template <auto Member>
struct Reveal
{
    friend const ParamClass* BaseOf(const ParamClass& cls) { return cls.*Member; }
};
template struct Reveal<&ParamClass::_base>;
const ParamClass* BaseOf(const ParamClass& cls);

std::string_view View(const RString& text)
{
    return {text.Data(), static_cast<size_t>(text.GetLength())};
}

// Evaluator and stringtable whose results show the order and arguments of the calls.
struct LoggingEvaluator : EvaluatorFunctions
{
    Oracle::Dump* out = nullptr;
    std::string log;
    int created = 0;

    void Note(const char* what, const char* expr) { log.append(what).append(":").append(expr).append("\n"); }

    GameVarSpace* CreateVariables() override
    {
        created++;
        log.append("new\n");
        return nullptr;
    }
    // Rust has one function for both.
    float EvaluateFloat(const char* expr, GameVarSpace*) override { return EvaluateFloatInternal(expr); }
    float EvaluateFloatInternal(const char* expr) override
    {
        Note("float", expr);
        return strlen(expr) * 1.5f;
    }
    RString EvaluateStringInternal(const char* expr) override
    {
        Note("string", expr);
        const size_t length = strlen(expr);
        // Every kind of result: int, float, text, nothing.
        switch (length % 4)
        {
            case 0:
                return RString(std::to_string(length).c_str());
            case 1:
                return RString((std::to_string(length) + ".25").c_str());
            case 2:
                return "";
            default:
                return RString((std::string("<") + expr + ">").substr(0, 2000).c_str());
        }
    }
    void ExecuteInternal(const char* expr) override { Note("exec", expr); }
    void VarSetFloatInternal(const char* name, float value, bool readOnly, bool forceLocal) override
    {
        Note("set", name);
        log.append(std::to_string(static_cast<int>(value))).append(readOnly && forceLocal ? "\n" : "?\n");
    }
    GameVarSpace* LoadVariables(SerializeBinStream& f) override
    {
        log.append("load ").append(std::to_string(f.LoadInt())).append("\n");
        return nullptr;
    }
    void SaveVariables(SerializeBinStream& f, GameVarSpace*) override { f.SaveInt(77); }
};

struct BracketLocalizer : LocalizeStringFunctions
{
    RString LocalizeString(const char* str) override { return RString("[", str) + RString("]"); }
};

// The engine library registers the C preprocessor; ask for the base class versions instead.
void UseDefaults()
{
    static PreprocessorFunctions preprocessor;
    static EvaluatorFunctions evaluator;
    static LocalizeStringFunctions localizer;
    ParamFile::SetDefaultPreprocFunctions(&preprocessor);
    ParamFile::SetDefaultEvalFunctions(&evaluator);
    ParamFile::SetDefaultLocalizeStringFunctions(&localizer);
    InitParamFileExtDefaults();
}

void DumpItem(const IParamArrayValue& item, Oracle::Dump& out)
{
    if (item.IsArrayValue())
    {
        out.Int("items", item.GetItemCount());
        for (int i = 0; i < item.GetItemCount(); i++)
        {
            DumpItem(item[i], out);
        }
        out.Int("end", 0);
        return;
    }
    out.Text(item.IsTextValue() ? "text" : item.IsFloatValue() ? "float" : item.IsIntValue() ? "int" : "?",
             View(item.GetValueRaw()));
    out.Text("value", View(item.GetValue()));
    out.Float("f", item.GetFloat());
    out.Int("i", item.GetInt());
}

const char* Kind(const ParamEntry& entry)
{
    return entry.IsClass()         ? "class"
           : entry.IsArray()       ? "array"
           : entry.IsTextValue()   ? "text"
           : entry.IsFloatValue()  ? "float"
           : entry.IsIntValue()    ? "int"
                                   : "?";
}

void DumpEntry(const ParamEntry& entry, Oracle::Dump& out)
{
    out.Text(Kind(entry), View(entry.GetName()));
    if (entry.IsArray())
    {
        out.Int("access", entry.GetAccessMode());
        out.Int("size", entry.GetSize());
        for (int i = 0; i < entry.GetSize(); i++)
        {
            DumpItem(entry[i], out);
        }
        if (entry.GetSize() > 0)
        {
            out.Text("past end", View(entry[entry.GetSize()].GetValueRaw()));
        }
    }
    out.Text("raw", View(entry.GetValueRaw()));
    out.Text("value", View(static_cast<RStringB>(entry)));
    out.Float("f", static_cast<float>(entry));
    out.Int("i", static_cast<int>(entry));
    out.Int("b", static_cast<bool>(entry));
    // The buffers in GetContext overflow on longer names.
    if (entry.GetName().GetLength() < 500)
    {
        out.Text("context", View(entry.GetContext()));
    }
}

void DumpFound(const ParamEntry* entry, Oracle::Dump& out)
{
    if (!entry)
    {
        out.Int("missing", 1);
        return;
    }
    out.Text(Kind(*entry), View(entry->GetName()));
    out.Text("raw", View(entry->GetValueRaw()));
}

void DumpClass(const ParamClass& cls, ParamOwnerList& owners, Oracle::Dump& out)
{
    out.Text("base", cls.GetBaseName());
    out.Int("access", cls.GetAccessMode());
    out.Text("owner", View(cls.GetOwner()));
    out.Int("visible", cls.CheckVisible(owners));
    out.Int("root", cls.GetFile()->GetParent() == nullptr);
    out.Int("checksum", cls.HasChecksum());
    out.Int("to check", cls.GetNumberOfClassesForChecking());
    PASumCalculator sum;
    sum.Reset();
    cls.CalculateCheckValue(sum);
    out.Int("crc", sum.GetResult());

    // Everything the bases and the parent can supply, looked up in another case.
    RString names[64];
    int count = 0;
    std::vector<const ParamClass*> sources;
    for (const ParamClass* source = cls.GetParent(); source; source = source->GetParent())
    {
        sources.push_back(source);
        for (int i = 0; i < source->GetEntryCount(); i++)
        {
            const ParamClass* base = source->GetEntry(i).GetClassInterface();
            if (base && base != &cls && cls.IsDerivedFrom(*base))
            {
                sources.push_back(base);
            }
        }
    }
    for (const ParamClass* source : sources)
    {
        for (int i = 0; i < source->GetEntryCount() && count < 64; i++)
        {
            RString name = source->GetEntry(i).GetName();
            name.Upper();
            names[count++] = name;
        }
    }
    for (int i = 0; i < count; i++)
    {
        out.Text("find", View(names[i]));
        DumpFound(cls.FindEntry(names[i]), out);
        DumpFound(cls.FindEntryNoInheritance(names[i]), out);
        DumpFound(cls.FindEntry(names[i], owners), out);
    }

    const ParamEntryWithContext context(cls, owners);
    const int visible = context.GetEntryCount();
    out.Int("visible entries", visible);
    if (visible > 0)
    {
        out.Text("last visible", View(context.GetEntry(visible - 1).GetName()));
    }

    out.Int("entries", cls.GetEntryCount());
    for (int i = 0; i < cls.GetEntryCount(); i++)
    {
        const ParamEntry& entry = cls.GetEntry(i);
        DumpEntry(entry, out);
        if (entry.IsClass())
        {
            DumpClass(*entry.GetClassInterface(), owners, out);
        }
    }
    out.Int("end", 0);
}

void DumpFile(const ParamFile& file, Oracle::Dump& out)
{
    out.Text("file", View(file.GetName()));
    ParamOwnerList owners;
    owners.Add("AddonA");
    owners.Add("");
    DumpClass(file, owners, out);
    for (int i = 0, n = file.GetNumberOfClassesForChecking(); i < n; i++)
    {
        const ParamClass* cls = file.SelectClassForChecking(i);
        out.Text("check", cls ? View(cls->GetName()) : "-");
    }
}

std::string SaveText(const ParamFile& file)
{
    QOStream text;
    file.Save(text, 0);
    return {text.str(), static_cast<size_t>(text.pcount())};
}

std::string SaveBinary(ParamFile& file)
{
    QOStream binary;
    SerializeBinStream f(&binary);
    file.SerializeBin(f);
    file.SaveVariables(f);
    return {binary.str(), static_cast<size_t>(binary.pcount())};
}

void Collect(ParamClass& cls, std::vector<ParamClass*>& classes)
{
    classes.push_back(&cls);
    for (int i = 0; i < cls.GetEntryCount(); i++)
    {
        const ParamClass* child = cls.GetEntry(i).GetClassInterface();
        if (child)
        {
            Collect(const_cast<ParamClass&>(*child), classes);
        }
    }
}

// Merging can make a class its own base, and lookups then crash or never end.
bool DumpCircular(ParamFile& file, Oracle::Dump& out)
{
    std::vector<ParamClass*> classes;
    Collect(file, classes);
    int circular = 0;
    for (const ParamClass* cls : classes)
    {
        const ParamClass* base = cls;
        for (size_t i = 0; i < classes.size() && base; i++)
        {
            base = BaseOf(*base);
        }
        circular += base != nullptr;
    }
    out.Int("circular", circular);
    return circular > 0;
}

// Both saved forms, and what a second trip through each of them gives.
void DumpSaved(ParamFile& file, Oracle::Dump& out)
{
    const std::string text = SaveText(file);
    out.Blob("text", text.data(), text.size());
    const std::string binary = SaveBinary(file);
    out.Blob("binary", binary.data(), binary.size());
    {
        ParamFile again;
        QIStream in(text.data(), static_cast<int>(text.size()));
        again.Parse(in);
        const std::string second = SaveText(again);
        out.Blob("text again", second.data(), second.size());
    }
    {
        ParamFile again;
        QIStream in(binary.data(), static_cast<int>(binary.size()));
        SerializeBinStream f(&in);
        again.SerializeBin(f);
        out.Int("error", f.GetError());
        const std::string second = SaveBinary(again);
        out.Blob("binary again", second.data(), second.size());
    }
}

void DumpVerified(ParamFile& file, Oracle::Dump& out)
{
    file.SetAccessModeForAll(PAReadOnlyVerified);
    PASumCalculator sum;
    sum.Reset();
    file.CalculateCheckValue(sum);
    out.Int("full crc", sum.GetResult());
}
} // namespace

// Input: config text.
ORACLE_OP(paramfile_text)
{
    UseDefaults();
    ParamFile file;
    out.Int("result", file.Parse(in.path.c_str()));
    DumpFile(file, out);
    DumpSaved(file, out);
    DumpVerified(file, out);

    ParamFile plain;
    QIStream words(in.data.data(), static_cast<int>(in.data.size()));
    plain.ParsePlainText(words);
    out.Int("words", plain.GetEntryCount());
    const std::string text = SaveText(plain);
    out.Blob("plain", text.data(), text.size());
}

// Input: config text. Shows every call to the evaluator and the stringtable.
ORACLE_OP(paramfile_eval)
{
    UseDefaults();
    static LoggingEvaluator evaluator;
    static BracketLocalizer localizer;
    ParamFile::SetDefaultEvalFunctions(&evaluator);
    ParamFile::SetDefaultLocalizeStringFunctions(&localizer);
    alarm(2); // see DumpCircular; the same can happen inside Update
    ParamFile file;
    QIStream text(in.data.data(), static_cast<int>(in.data.size()));
    file.Parse(text);
    out.Int("pos", text.tellg());
    out.Text("calls", evaluator.log);
    DumpFile(file, out);

    // Entries that were merged in cannot evaluate expressions until SetFile.
    ParamFile merged;
    merged.Add("expression", "1+2");
    merged.Update(file);
    if (DumpCircular(merged, out))
    {
        return;
    }
    for (int i = 0; i < merged.GetEntryCount(); i++)
    {
        const ParamEntry& entry = merged.GetEntry(i);
        out.Float("unbound", entry.IsArray() ? 0 : static_cast<float>(entry));
    }
    merged.SetFile(&merged);
    DumpFile(merged, out);

    evaluator.log.clear();
    const std::string binary = SaveBinary(file);
    out.Blob("binary", binary.data(), binary.size());
    ParamFile loaded;
    QIStream bytes(binary.data(), static_cast<int>(binary.size()));
    SerializeBinStream f(&bytes);
    loaded.SerializeBin(f);
    loaded.SetFile(&loaded);
    loaded.LoadVariables(f);
    out.Int("rest", bytes.rest());
    out.Text("calls", evaluator.log);
    DumpFile(loaded, out);
}

// Input: binary config or save.
ORACLE_OP(paramfile_binary)
{
    UseDefaults();
    ParamFile file;
    out.Int("ok", file.ParseBin(in.path.c_str()));
    DumpFile(file, out);
    DumpSaved(file, out);
    DumpVerified(file, out);

    ParamFile again;
    QIStream bytes(in.data.data(), static_cast<int>(in.data.size()));
    SerializeBinStream f(&bytes);
    again.SerializeBin(f);
    out.Int("error", f.GetError());
    out.Int("pos", bytes.tellg());
    out.Int("fail", bytes.fail());

    ParamFile either;
    out.Int("either", either.ParseBinOrTxt(in.path.c_str()));
    out.Int("entries", either.GetEntryCount());
}

// Input: two config texts with a line "====" between them. The second is merged into the first.
ORACLE_OP(paramfile_merge)
{
    UseDefaults();
    alarm(2); // see DumpCircular; the same can happen inside Update
    static const std::string separator = "\n====\n";
    const size_t split = std::min(in.data.find(separator), in.data.size());
    const std::string second = in.data.substr(std::min(split + separator.size(), in.data.size()));
    ParamFile target, source;
    QIStream targetText(in.data.data(), static_cast<int>(split));
    target.Parse(targetText);
    QIStream sourceText(second.data(), static_cast<int>(second.size()));
    source.Parse(sourceText);
    source.SetOwner("AddonA");
    for (int round = 0; round < 2; round++)
    {
        target.Update(source);
        if (DumpCircular(target, out))
        {
            DumpSaved(target, out);
            return;
        }
        DumpFile(target, out);
        DumpSaved(target, out);
    }
}

namespace
{
const char* const Names[] = {"a", "B", "Car", "tank", "wheels", "speed", "access", "", "A", "TANK", "new", "other"};
const char* const Texts[] = {"",     "text", "42",  "-7.5", "0x1F",  "db-10",  "1e3",
                             "$STR", " 5",   "5 ",  "nan",  "-inf",  "say \"hi\"", "$STR_X",
                             "0x",   "1e99", "2147483648", "dbx", "$ST", "0x1p4"};
const float Floats[] = {0.0f,   -0.0f,  1.0f,      0.5f,   1.5f,    2.5f,       -2.5f,       3.14159f, 1e-5f,
                        1e-10f, 1e10f,  1e38f,     1e-45f, 1e6f,    123456.7f,  1234567.0f,  0.0078125f,
                        2147483648.0f, -3e9f, 100000.5f, 0.1f, 16777216.0f, 3.16228e-05f, -1.0f / 3.0f};
const int Ints[] = {0, 1, -1, 2, 3, 4, 100, 2147483647, -2147483647 - 1, 16777217, 5, -2};

const char* const EditTarget = "class A { speed = 1; list[] = {1, 2.5, \"x\", {3, 4}}; class In { t = 1; }; };\n"
                               "class Car: A { speed = \"2+3\"; class In: In { u = 2; }; wheels[] = {4}; };\n"
                               "class Tank: Car { class Turret { gun = 1.5; }; access = 1; };\n"
                               "class Lock { access = 3; deep = 1; class Down { x = 1; }; };\n";
const char* const EditSource = "class Car { speed = 2.75; wheels[] = {5, 6}; new = 1; };\n"
                               "class Tank: Car { class Turret { gun = 3; ammo = \"b\"; }; };\n"
                               "class Lock { deep = 2; }; speed = 9; tank = 1; class New: Tank { wheels = 3; };\n";
} // namespace

// Input: any bytes, read as editing commands on a small config.
ORACLE_OP(paramfile_edit)
{
    UseDefaults();
    alarm(2);
    ParamFile file;
    QIStream targetText(EditTarget, static_cast<int>(strlen(EditTarget)));
    file.Parse(targetText);
    for (size_t at = 0; at + 4 <= in.data.size() && at < 4 * 200; at += 4)
    {
        const auto* command = reinterpret_cast<const unsigned char*>(in.data.data()) + at;
        std::vector<ParamClass*> classes;
        Collect(file, classes);
        ParamClass& cls = *classes[command[1] % classes.size()];
        const char* name = Names[command[2] % std::size(Names)];
        const unsigned value = command[3];
        const char* text = Texts[value % std::size(Texts)];
        const float real = Floats[value % std::size(Floats)];
        const int integer = Ints[value % std::size(Ints)];
        out.Int("command", command[0] % 21);
        switch (command[0] % 21)
        {
            case 0:
                cls.Add(name, text);
                break;
            case 1:
                cls.Add(name, real);
                break;
            case 2:
                cls.Add(name, integer);
                break;
            case 3:
            {
                const ParamClass* added = cls.AddClass(name);
                out.Text("class", added ? View(added->GetContext()) : "-");
                break;
            }
            case 4:
            case 5:
            {
                ParamEntry* array = cls.AddArray(name);
                out.Int("array", array && array->IsArray());
                if (array)
                {
                    array->AddValue(text);
                    array->AddValue(real);
                    array->AddValue(integer);
                }
                break;
            }
            case 6:
            {
                // Deleting a class that others inherit from leaves them with a dangling pointer.
                const ParamEntry* entry = cls.FindEntryNoInheritance(name);
                bool used = false;
                if (entry && entry->IsClass())
                {
                    std::vector<ParamClass*> gone;
                    Collect(const_cast<ParamClass&>(*entry->GetClassInterface()), gone);
                    for (const ParamClass* user : classes)
                    {
                        if (std::find(gone.begin(), gone.end(), user) == gone.end())
                        {
                            for (const ParamClass* base : gone)
                            {
                                used = used || user->IsDerivedFrom(*base);
                            }
                        }
                    }
                }
                out.Int("used", used);
                if (!used)
                {
                    cls.Delete(name);
                }
                break;
            }
            case 7:
                cls.SetAccessMode(static_cast<ParamAccessMode>(static_cast<int>(value % 5) - 1));
                break;
            case 8:
                cls.SetAccessModeForAll(static_cast<ParamAccessMode>(static_cast<int>(value % 4) - 1));
                break;
            case 9:
                cls.CheckInheritedAccess();
                break;
            case 10:
                cls.SetOwner(value % 3 == 0 ? "" : value % 3 == 1 ? "AddonA" : "AddonB", value % 2 == 0);
                break;
            case 11:
            {
                const ParamClass* base = classes[value % classes.size()];
                if (!base->IsDerivedFrom(cls))
                {
                    cls.SetBase(base);
                }
                break;
            }
            case 12:
            case 13:
            case 14:
            {
                ParamEntry* entry = cls.FindEntry(name);
                if (entry && command[0] % 21 == 12)
                {
                    entry->SetValue(text);
                }
                else if (entry && command[0] % 21 == 13)
                {
                    entry->SetValue(real);
                }
                else if (entry)
                {
                    entry->SetValue(integer);
                }
                break;
            }
            case 15:
            case 16:
            {
                ParamEntry* entry = cls.FindEntry(value % 2 ? "list" : name);
                if (entry && command[0] % 21 == 15)
                {
                    entry->SetValue(value % 7, text);
                }
                else if (entry)
                {
                    entry->SetValue(value % 7, real);
                }
                break;
            }
            case 17:
            {
                ParamEntry* entry = cls.FindEntry(value % 2 ? "list" : name);
                IParamArrayValue* inner = entry ? entry->AddArrayValue() : nullptr;
                out.Int("inner", inner != nullptr);
                if (inner)
                {
                    inner->AddValue(text);
                    inner->AddArrayValue()->AddValue(integer);
                    inner->AddValue(real);
                }
                break;
            }
            case 18:
            {
                ParamEntry* entry = cls.FindEntry(value % 2 ? "list" : name);
                if (entry && value % 3 == 0)
                {
                    entry->Clear();
                }
                else if (entry)
                {
                    entry->SetAccessMode(static_cast<ParamAccessMode>(static_cast<int>(value % 5) - 1));
                    entry->AddValue(integer);
                }
                break;
            }
            case 19:
            {
                // A new one each time: arrays in the target share their elements with the source, so
                // that commands 15 and 16 would change it. In Rust they are copies.
                ParamFile source;
                QIStream sourceText(EditSource, static_cast<int>(strlen(EditSource)));
                source.Parse(sourceText);
                std::vector<ParamClass*> sources;
                Collect(source, sources);
                cls.Update(*sources[value % sources.size()]);
                break;
            }
            default:
                file.SetFile(&file);
                break;
        }
    }
    DumpFile(file, out);
    DumpSaved(file, out);
    DumpVerified(file, out);
}

// Input: a line with a file name, a line with a config path, then config text.
ORACLE_OP(paramfile_ext)
{
    UseDefaults();
    GLanguage = "English";
    const size_t first = std::min(in.data.find('\n'), in.data.size());
    const size_t second = std::min(in.data.find('\n', std::min(first + 1, in.data.size())), in.data.size());
    const std::string name = std::string(in.data, 0, first).c_str();
    const std::string path = std::string(in.data, std::min(first + 1, in.data.size()),
                                         second - std::min(first + 1, second)).c_str();
    for (auto function : {GetShapeName, GetAnimationName, GetPictureName, GetSoundName})
    {
        out.Text("name", View(function(name.c_str())));
    }
    out.Text("bare", View(GetDefaultName(name.c_str(), "", ".x")));

    QIStream text(in.data.data() + second, static_cast<int>(in.data.size() - second));
    Pars.Parse(text);
    QIStream resources(in.data.data() + second, static_cast<int>(in.data.size() - second));
    Res.Parse(resources);
    Res.SetAccessModeForAll(PAReadOnlyVerified);

    const ParamEntry* found = FindConfigParamEntry(path.c_str());
    out.Text("entry", found ? View(found->GetContext()) : "-");
    out.Int("crc", CalculateConfigCRC(path.c_str()));
    if ((Pars >> "CfgWorlds").FindEntry("initWorld"))
    {
        const RString initial = Pars >> "CfgWorlds" >> "initWorld";
        if ((Pars >> "CfgWorlds").FindEntry(name.c_str()) || (Pars >> "CfgWorlds").FindEntry(initial))
        {
            out.Text("world", View(GetWorldName(name.c_str())));
        }
        out.Text("menu world", View(GetMenuInitWorld()));
    }
    const FontID font = GetFontID(name.c_str());
    out.Text("font", View(font.name));

    std::vector<ParamClass*> classes;
    Collect(Pars, classes);
    for (const ParamClass* cls : classes)
    {
        for (int i = 0; i < cls->GetEntryCount(); i++)
        {
            const ParamEntry& entry = cls->GetEntry(i);
            if (!entry.IsArray())
            {
                continue;
            }
            out.Text("array", View(entry.GetName()));
            const Color color = GetColor(entry);
            const float parts[] = {color.R(), color.G(), color.B(), color.A()};
            out.Floats("color", parts, 4);
            out.Int("packed", static_cast<DWORD>(GetPackedColor(entry)));
            PackedColor packed;
            out.Int("is color", Poseidon::GetValue(packed, entry));
            out.Int("packed", static_cast<DWORD>(packed));
            SoundPars sound;
            const bool ok = Poseidon::GetValue(sound, entry);
            out.Int("sound", ok);
            if (ok)
            {
                out.Text("file", View(sound.name));
                const float values[] = {sound.vol, sound.freq, sound.volRnd, sound.freqRnd};
                out.Floats("values", values, 4);
            }
        }
    }
}
