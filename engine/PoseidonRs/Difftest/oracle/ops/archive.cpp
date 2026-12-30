#include "Oracle.hpp"

#include <Poseidon/Core/Global.hpp>
#include <Poseidon/Foundation/Containers/HashMap.hpp>
#include <Poseidon/Foundation/Containers/StaticArray.hpp>
#include <Poseidon/Foundation/Enums/EnumNames.hpp>
#include <Poseidon/Foundation/Types/LLinks.hpp>
#include <Poseidon/Foundation/Types/RemoveLinks.hpp>
#include <Poseidon/IO/ParamFile/ParamFile.hpp>
#include <Poseidon/IO/ParamFile/ParamFileCtx.hpp>
#include <Poseidon/IO/ParamFileExt.hpp>
#include <Poseidon/IO/Serialization/ParamArchive.hpp>
#include <Poseidon/IO/Serialization/SerializeBinExt.hpp>

#include <fstream>
#include <memory>
#include <sstream>
#include <vector>

using namespace Poseidon;
using Poseidon::Foundation::EnumName;
using Poseidon::Foundation::Time;
using Poseidon::Foundation::TimeSec;

extern void InitParamFileExtDefaults();

namespace
{
enum TestLevel : int
{
};
} // namespace

namespace Poseidon::Foundation
{
template <>
const EnumName* GetEnumNames(TestLevel)
{
    static const EnumName names[] = {EnumName(0, "NONE"),     EnumName(1, "Arcade"),    EnumName(2, "NORMAL"),
                                     EnumName(1, "TRAINING"), EnumName(5, "west side"), EnumName()};
    return names;
}
} // namespace Poseidon::Foundation

namespace
{
std::string_view View(const RString& text)
{
    return {text.Data(), static_cast<size_t>(text.GetLength())};
}

// The engine library registers its own versions; ask for the base classes instead.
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

// ---- Description of the structures; see archive.rs. ----

struct Field
{
    char kind;
    std::string name;
    int minVersion;
    bool hasDefault;
    std::string def;
    std::string child;
    int childType = 0;
};

struct Type
{
    std::string name;
    std::vector<Field> fields;
};

struct Schema
{
    std::vector<Type> types;
    int now = 0;
    int version = 0;
    bool keepGoing = false;
};

constexpr std::string_view Kinds = "bicfstTvemkE1234VCSIDMoqOArlwRLWPHN";

int Number(std::string_view text)
{
    const bool negative = !text.empty() && text[0] == '-';
    text.remove_prefix(negative);
    int value = 0;
    for (size_t i = 0; i < text.size() && i < 9 && text[i] >= '0' && text[i] <= '9'; i++)
    {
        value = value * 10 + (text[i] - '0');
    }
    return negative ? -value : value;
}

Schema ParseSchema(const std::string& data)
{
    Schema schema;
    std::string_view rest = std::string_view(data).substr(0, data.find("\n====\n"));
    for (bool more = true; more;)
    {
        const size_t end = rest.find('\n');
        more = end != rest.npos;
        std::string_view line = rest.substr(0, end);
        rest.remove_prefix(more ? end + 1 : rest.size());
        line = line.substr(0, line.find('\0'));
        std::string fields[5];
        for (int i = 0; i < 5; i++)
        {
            const size_t space = i < 4 ? line.find(' ') : line.npos;
            fields[i] = line.substr(0, space);
            if (space == line.npos)
            {
                break;
            }
            line.remove_prefix(space + 1);
        }
        if (fields[0] == "@")
        {
            schema.now = std::abs(Number(fields[1]));
            schema.version = Number(fields[2]);
            schema.keepGoing = Number(fields[3]) != 0;
        }
        else if (fields[0] == "type")
        {
            if (schema.types.size() < 100)
            {
                schema.types.push_back({fields[1], {}});
            }
        }
        else if (fields[0].size() == 1 && Kinds.find(fields[0][0]) != Kinds.npos && !schema.types.empty() &&
                 schema.types.back().fields.size() < 100)
        {
            schema.types.back().fields.push_back({fields[0][0], fields[1], Number(fields[2]),
                                                  !fields[3].empty() && fields[3] != "-", fields[3], fields[4]});
        }
    }
    if (schema.types.empty())
    {
        schema.types.emplace_back();
    }
    for (Type& type : schema.types)
    {
        for (Field& field : type.fields)
        {
            for (size_t i = 0; i < schema.types.size(); i++)
            {
                if (schema.types[i].name == field.child)
                {
                    field.childType = i;
                    break;
                }
            }
        }
    }
    return schema;
}

// ---- Objects that references lead to. ----

struct PlainTarget : RefCount
{
    int id;
    explicit PlainTarget(int id) : id(id) {}
    LSError SaveRef(ParamArchive& ar);
    static RefCount* LoadRef(ParamArchive& ar);
};
struct LinkTarget : RemoveLinks
{
    int id;
    explicit LinkTarget(int id) : id(id) {}
    LSError SaveRef(ParamArchive& ar);
    static RefCount* LoadRef(ParamArchive& ar);
};
struct LLinkTarget : RemoveLLinks
{
    int id;
    explicit LLinkTarget(int id) : id(id) {}
    LSError SaveRef(ParamArchive& ar);
    static RefCount* LoadRef(ParamArchive& ar);
};

struct Targets
{
    int id;
    Ref<PlainTarget> plain;
    Ref<LinkTarget> link;
    Ref<LLinkTarget> llink;
    explicit Targets(int id) : id(id), plain(new PlainTarget(id)), link(new LinkTarget(id)), llink(new LLinkTarget(id))
    {
    }
};

struct Context
{
    const Schema* schema;
    int current = 0; // the type of the next node
    std::vector<Targets> objects;
    std::vector<std::pair<int, std::string>> errors;
    int depth = 0;
    size_t fields = 0; // the number that was serialized in this pass
    int64_t missingItems = 0;
};

Context& Ctx(ParamArchive& ar)
{
    return *static_cast<Context*>(ar.GetParams());
}

LSError SaveId(ParamArchive& ar, int id)
{
    PARAM_CHECK(ar.Serialize("id", id, 1))
    return id == 15 ? LSDiskFull : LSOK;
}

const Targets* FindTargets(ParamArchive& ar)
{
    int id = -1;
    if (ar.Serialize("id", id, 1) != LSOK)
    {
        return nullptr;
    }
    for (const Targets& targets : Ctx(ar).objects)
    {
        if (targets.id == id)
        {
            return &targets;
        }
    }
    return nullptr;
}

LSError PlainTarget::SaveRef(ParamArchive& ar)
{
    return SaveId(ar, id);
}
LSError LinkTarget::SaveRef(ParamArchive& ar)
{
    return SaveId(ar, id);
}
LSError LLinkTarget::SaveRef(ParamArchive& ar)
{
    return SaveId(ar, id);
}
// 17 gives an object of another class, for the dynamic_cast.
RefCount* PlainTarget::LoadRef(ParamArchive& ar)
{
    const Targets* targets = FindTargets(ar);
    return !targets ? nullptr : targets->id == 17 ? static_cast<RefCount*>(targets->link) : targets->plain;
}
RefCount* LinkTarget::LoadRef(ParamArchive& ar)
{
    const Targets* targets = FindTargets(ar);
    return !targets ? nullptr : targets->id == 17 ? static_cast<RefCount*>(targets->plain) : targets->link;
}
RefCount* LLinkTarget::LoadRef(ParamArchive& ar)
{
    const Targets* targets = FindTargets(ar);
    return !targets ? nullptr : targets->id == 17 ? static_cast<RefCount*>(targets->plain) : targets->llink;
}

// ---- The structures. ----

struct Data;

struct Node : SerializeClass
{
    std::shared_ptr<std::vector<Data>> data; // null until loaded or saved
    int defaults = 0;

    LSError Serialize(ParamArchive& ar) override;
    bool IsDefaultValue(ParamArchive& ar) const override;
    void LoadDefaultValues(ParamArchive& ar) override { defaults += ar.GetPass() == ParamArchive::PassFirst ? 1 : 10; }
    const char* GetKey() const;
    void Dump(Oracle::Dump& out) const;
};

struct Thing : RefCount
{
    int id = -1;
    Node node;

    LSError Serialize(ParamArchive& ar) { return node.Serialize(ar); }
    static Thing* CreateObject(ParamArchive& ar)
    {
        int id = -1;
        ar.Serialize("id", id, 1);
        if (id == 13)
        {
            return nullptr;
        }
        if (id == 14)
        {
            ar.SecondPass();
        }
        Ctx(ar).objects.emplace_back(id);
        Thing* thing = new Thing;
        thing->id = id;
        return thing;
    }
};

struct Data
{
    char kind;
    bool b = true;
    int i = 77;
    unsigned char c = 77;
    float f = 7.5f;
    RString s = "init";
    Time t = Time(7000);
    TimeSec sec = TimeSec(Time(7000));
    Vector3 v = Vector3(7, 7, 7);
    TestLevel e = TestLevel(2);
    Matrix4 m = MIdentity;
    Color k = Color(7, 7, 7, 7);
    AutoArray<bool> bools;
    AutoArray<int> ints;
    AutoArray<float> floats;
    AutoArray<RString> texts;
    AutoArray<Vector3> vectors;
    SoundPars sound;
    Node node;
    AutoArray<Node> items;
    std::shared_ptr<MapStringToClass<Node, AutoArray<Node>>> map;
    Ref<Thing> object;
    std::shared_ptr<SRef<Thing>> owned;
    RefArray<Thing> objects;
    std::shared_ptr<StaticArray<Ref<Thing>>> statics;
    Ref<PlainTarget> plain;
    Link<LinkTarget> link;
    LLink<LLinkTarget> llink;
    RefArray<PlainTarget> plains;
    LinkArray<LinkTarget> links;
    LLinkArray<LLinkTarget> llinks;

    explicit Data(char kind) : kind(kind)
    {
        bools.Add(true);
        ints.Add(77);
        floats.Add(7.5f);
        texts.Add("init");
        vectors.Add(Vector3(7, 7, 7));
        sound.name = "init";
        sound.vol = 1;
        sound.freq = 2;
        sound.volRnd = 3;
        sound.freqRnd = 4;
        if (kind == 'M')
        {
            map = std::make_shared<MapStringToClass<Node, AutoArray<Node>>>();
        }
        if (kind == 'q')
        {
            owned = std::make_shared<SRef<Thing>>();
        }
        if (kind == 'A')
        {
            statics = std::make_shared<StaticArray<Ref<Thing>>>();
        }
    }

    LSError Serialize(const Field& field, ParamArchive& ar);
    void Dump(Oracle::Dump& out) const;
};

ParamEntry* Entry(ParamArchive& ar);

template <auto Member>
struct Reveal
{
    friend ParamEntry* Entry(ParamArchive& ar) { return ar.*Member; }
};
template struct Reveal<&ParamArchive::_entry>;

ParamEntry* FindItems(ParamArchive& ar, const char* name, ParamEntry*& list)
{
    ParamEntry* entry = Entry(ar)->FindEntry(name);
    list = entry ? entry->GetClassInterface() : nullptr;
    return list ? list->FindEntry("items") : nullptr;
}

// Rust limits the number of items that are not in the file. C++ would go on for minutes or run
// out of memory, so count that as a crash.
void CheckItems(ParamArchive& ar, const Field& field, ParamArchive::Pass pass)
{
    if (ar.IsSaving() || ar.GetPass() != pass || ar.GetArVersion() < field.minVersion)
    {
        return;
    }
    ParamEntry* list = nullptr;
    if (const ParamEntry* items = FindItems(ar, field.name.c_str(), list))
    {
        const int n = *items;
        int64_t& missing = Ctx(ar).missingItems;
        missing += std::max(0, std::max(0, n) - list->GetEntryCount());
        if (missing > 1 << 22)
        {
            abort();
        }
    }
}

template <class List>
void Truncate(List& list)
{
    if (list.Size() > 20000)
    {
        list.Resize(20000);
    }
}

LSError Data::Serialize(const Field& field, ParamArchive& ar)
{
    if (ar.IsSaving())
    {
        // A damaged count can give millions of items, and each becomes a class.
        Truncate(vectors);
        Truncate(items);
        Truncate(objects);
        Truncate(plains);
        Truncate(links);
        Truncate(llinks);
        if (statics)
        {
            Truncate(*statics);
        }
    }
    const RStringB name = field.name.c_str();
    const int min = field.minVersion;
    const int n = Number(field.def);
    const float unit = n / 8.0f;
    const bool def = field.hasDefault;
    const bool loadsFirst =
        ar.IsLoading() && ar.GetPass() == ParamArchive::PassFirst && ar.GetArVersion() >= std::max(min, 1);
    switch (kind)
    {
        case 'b':
            return def ? ar.Serialize(name, b, min, n != 0) : ar.Serialize(name, b, min);
        case 'i':
            return def ? ar.Serialize(name, i, min, n) : ar.Serialize(name, i, min);
        case 'c':
            return def ? ar.Serialize(name, c, min, static_cast<unsigned char>(n)) : ar.Serialize(name, c, min);
        case 'f':
            return def ? ar.Serialize(name, f, min, unit) : ar.Serialize(name, f, min);
        case 's':
            return def ? ar.Serialize(name, s, min, RString(field.def == "~" ? "" : field.def.c_str()))
                       : ar.Serialize(name, s, min);
        case 't':
            return def ? ar.Serialize(name, t, min, Time(n)) : ar.Serialize(name, t, min);
        case 'T':
        {
            const TimeSec sd(static_cast<short>(n));
            return def ? ar.Serialize(name, sec, min, sd) : ar.Serialize(name, sec, min);
        }
        case 'v':
            return def ? ar.Serialize(name, v, min, Vector3(unit, unit + 1, unit + 2)) : ar.Serialize(name, v, min);
        case 'e':
            return def ? ar.SerializeEnum(name, e, min, TestLevel(n)) : ar.SerializeEnum(name, e, min);
        case 'E':
        {
            std::vector<EnumName> names;
            std::stringstream list(field.child);
            for (std::string item; std::getline(list, item, ',') && !item.empty();)
            {
                names.emplace_back(static_cast<int>(names.size()), item.c_str());
            }
            names.emplace_back();
            return ar.SerializeEnumValue(name, i, min, names.data());
        }
        case 'm':
        {
            Matrix4 identity = MIdentity;
            const Matrix4 old = m;
            const LSError error = def ? ar.Serialize(name, m, min, identity) : ar.Serialize(name, m, min);
            if (ar.IsLoading() && ar.GetArVersion() >= min && ar.GetArVersion() < 1)
            {
                m = old; // it was set from uninitialised vectors
            }
            return error;
        }
        case 'k':
            // Reads past the end of an array otherwise. Rust reports an error.
            if (loadsFirst)
            {
                ParamEntry* entry = Entry(ar)->FindEntry(name);
                if (!entry || entry->GetSize() < 4)
                {
                    const LSError error = entry ? LSStructure : LSNoEntry;
                    ar.OnError(error, name);
                    return error;
                }
            }
            else if (ar.IsLoading() && ar.GetArVersion() >= min && ar.GetArVersion() < 1)
            {
                return LSOK;
            }
            return def ? ar.Serialize(name, k, min, Color(unit, 0, 0, 1)) : ar.Serialize(name, k, min);
        case '1':
            return ar.SerializeArray(name, bools, min);
        case '2':
            return ar.SerializeArray(name, ints, min);
        case '3':
            return ar.SerializeArray(name, floats, min);
        case '4':
            return ar.SerializeArray(name, texts, min);
        case 'V':
        {
            CheckItems(ar, field, ParamArchive::PassFirst);
            const int old = vectors.Size();
            const LSError error = ar.SerializeArray(name, vectors, min);
            if (error != LSOK && ar.IsLoading())
            {
                // The new vectors from the bad one on are uninitialised. Rust has zeros.
                ParamEntry* list = nullptr;
                FindItems(ar, field.name.c_str(), list);
                int bad = 0;
                for (; list && bad < vectors.Size(); bad++)
                {
                    const ParamEntry* entry = list->FindEntry(("vector" + std::to_string(bad)).c_str());
                    if (!entry || entry->GetSize() != 3)
                    {
                        break;
                    }
                }
                for (int j = std::max(bad, old); j < vectors.Size(); j++)
                {
                    vectors[j] = VZero;
                }
            }
            return error;
        }
        case 'C':
            return ar.Serialize(name, node, min);
        case 'S':
            return ar.Serialize(name, sound, min);
        case 'I':
            CheckItems(ar, field, ParamArchive::PassFirst);
            return ar.Serialize(name, items, min);
        case 'D':
            CheckItems(ar, field, ParamArchive::PassFirst);
            return ar.SerializeDef(name, items, min);
        case 'M':
            return ar.Serialize(name, *map, min);
        case 'o':
            return ar.Serialize(name, object, min);
        case 'q':
            return ar.Serialize(name, *owned, min);
        case 'O':
            CheckItems(ar, field, ParamArchive::PassFirst);
            return ar.Serialize(name, objects, min);
        case 'A':
            CheckItems(ar, field, ParamArchive::PassFirst);
            return ar.Serialize(name, *statics, min);
        case 'r':
            return ar.SerializeRef(name, plain, min);
        case 'l':
            return ar.SerializeRef(name, link, min);
        case 'w':
            return ar.SerializeRef(name, llink, min);
        case 'R':
            CheckItems(ar, field, ParamArchive::PassSecond);
            return ar.SerializeRefs(name, plains, min);
        case 'L':
            CheckItems(ar, field, ParamArchive::PassSecond);
            return ar.SerializeRefs(name, links, min);
        case 'W':
            CheckItems(ar, field, ParamArchive::PassSecond);
            return ar.SerializeRefs(name, llinks, min);
        case 'P':
        {
            if (ar.IsLoading() && ar.GetPass() == ParamArchive::PassFirst)
            {
                return LSOK;
            }
            ParamArchive sub;
            if (!ar.OpenSubclass(name, sub))
            {
                return LSOK;
            }
            sub.FirstPass();
            PARAM_CHECK(node.Serialize(sub))
            ar.CloseSubclass(sub);
            return LSOK;
        }
        case 'H':
            if (ar.IsLoading())
            {
                b = ar.IsSubclass(name);
            }
            return LSOK;
        case 'N':
            i = Glob.time.toInt();
            PARAM_CHECK(def ? ar.Serialize(name, i, min, n) : ar.Serialize(name, i, min))
            Glob.time = Time(i == INT_MIN ? INT_MAX : std::abs(i));
            return LSOK;
    }
    return LSOK;
}

LSError Node::Serialize(ParamArchive& ar)
{
    Context& context = Ctx(ar);
    const int current = context.current;
    context.fields += 1 + context.schema->types[current].fields.size();
    if (context.depth > 40 || context.fields > 100000)
    {
        return LSUnknownError;
    }
    context.depth++;
    const std::vector<Field>& fields = context.schema->types[current].fields;
    if (!data || data->empty())
    {
        data = std::make_shared<std::vector<Data>>();
        data->reserve(fields.size());
        for (const Field& field : fields)
        {
            data->emplace_back(field.kind);
        }
    }
    LSError result = LSOK;
    for (size_t i = 0; i < std::min(fields.size(), data->size()); i++)
    {
        context.current = fields[i].childType;
        result = (*data)[i].Serialize(fields[i], ar);
        if (result != LSOK)
        {
            if (!context.schema->keepGoing)
            {
                break;
            }
            context.errors.emplace_back(result, View(ParamArchive::GetErrorContext()));
            result = LSOK;
        }
    }
    context.depth--;
    context.current = current;
    return result;
}

bool Node::IsDefaultValue(ParamArchive&) const
{
    return !data || data->empty() || ((*data)[0].i == 0 && strchr("iEN", (*data)[0].kind));
}

const char* Node::GetKey() const
{
    if (data)
    {
        for (const Data& item : *data)
        {
            if (item.kind == 's')
            {
                return item.s;
            }
        }
    }
    return "";
}

void Node::Dump(Oracle::Dump& out) const
{
    out.Int("node", defaults);
    if (data)
    {
        for (const Data& item : *data)
        {
            item.Dump(out);
        }
    }
    out.Int("end", 0);
}

template <class List, class Function>
void DumpList(Oracle::Dump& out, const List& list, Function dump)
{
    out.Int("size", list.Size());
    for (int i = 0; i < list.Size() && i < 500; i++)
    {
        dump(list[i]);
    }
}

void DumpVector(Oracle::Dump& out, const char* key, Vector3Par v)
{
    const float values[] = {v.X(), v.Y(), v.Z()};
    out.Floats(key, values, 3);
}

void Data::Dump(Oracle::Dump& out) const
{
    const auto thing = [&](const Thing* thing)
    {
        if (!thing)
        {
            out.Int("null", 1);
            return;
        }
        out.Int("object", thing->id);
        thing->node.Dump(out);
    };
    const auto dumpNode = [&](const Node& node) { node.Dump(out); };
    const auto id = [&](const auto& ref)
    {
        const auto* target = ref ? &*ref : nullptr;
        out.Int("id", target ? target->id : -1);
    };
    switch (kind)
    {
        case 'b':
        case 'H':
            return out.Int("bool", b);
        case 'i':
        case 'E':
        case 'N':
            return out.Int("int", i);
        case 'c':
            return out.Int("byte", c);
        case 'f':
            return out.Float("float", f);
        case 's':
            return out.Text("text", View(s));
        case 't':
            return out.Int("time", t.toInt());
        case 'T':
        {
            short seconds;
            memcpy(&seconds, &sec, sizeof(seconds));
            return out.Int("seconds", seconds);
        }
        case 'v':
            return DumpVector(out, "vector", v);
        case 'e':
            return out.Int("enum", e);
        case 'm':
            DumpVector(out, "matrix", m.DirectionAside());
            DumpVector(out, "matrix", m.DirectionUp());
            DumpVector(out, "matrix", m.Direction());
            return DumpVector(out, "matrix", m.Position());
        case 'k':
        {
            const float values[] = {k.R(), k.G(), k.B(), k.A()};
            return out.Floats("color", values, 4);
        }
        case '1':
            return DumpList(out, bools, [&](bool value) { out.Int("bool", value); });
        case '2':
            return DumpList(out, ints, [&](int value) { out.Int("int", value); });
        case '3':
            return DumpList(out, floats, [&](float value) { out.Float("float", value); });
        case '4':
            return DumpList(out, texts, [&](const RString& value) { out.Text("text", View(value)); });
        case 'V':
            return DumpList(out, vectors, [&](Vector3Par value) { DumpVector(out, "vector", value); });
        case 'C':
        case 'P':
            return node.Dump(out);
        case 'S':
        {
            out.Text("sound", View(sound.name));
            const float values[] = {sound.vol, sound.freq, sound.volRnd, sound.freqRnd};
            return out.Floats("sound", values, 4);
        }
        case 'I':
        case 'D':
            return DumpList(out, items, dumpNode);
        case 'M':
            out.Int("size", map->NItems());
            for (int i = 0; map->NItems() > 0 && i < map->NTables(); i++)
            {
                const AutoArray<Node>& chain = map->GetTable(i);
                for (int j = 0; j < chain.Size(); j++)
                {
                    chain[j].Dump(out);
                }
            }
            return;
        case 'o':
            return thing(object);
        case 'q':
            return thing(*owned);
        case 'O':
            return DumpList(out, objects, [&](const Ref<Thing>& item) { thing(item); });
        case 'A':
            return DumpList(out, *statics, [&](const Ref<Thing>& item) { thing(item); });
        case 'r':
            return out.Int("id", plain ? plain->id : -1);
        case 'l':
            return id(link);
        case 'w':
            return id(llink);
        case 'R':
            return DumpList(out, plains, [&](const Ref<PlainTarget>& item) { out.Int("id", item ? item->id : -1); });
        case 'L':
            return DumpList(out, links, id);
        case 'W':
            return DumpList(out, llinks, id);
    }
}

// ---- The ops. ----

void DumpResult(LSError result, Context& context, Oracle::Dump& out)
{
    out.Int("result", result);
    out.Text("name", result == LSOK ? "" : ParamArchive::GetErrorName(result));
    out.Text("context", View(ParamArchive::GetErrorContext()));
    out.Int("errors", context.errors.size());
    for (size_t i = 0; i < context.errors.size() && i < 100; i++)
    {
        out.Int("error", context.errors[i].first);
        out.Text("at", context.errors[i].second);
    }
    context.errors.clear();
}

void Open(ParamArchiveLoad& ar, const Oracle::Input& in, const Schema& schema, Oracle::Dump& out)
{
    // In Rust these belong to the archive.
    Glob.time = Time(schema.now);
    ParamArchive::CancelError();
    const std::string path = in.path + ".a";
    const bool loaded = ar.LoadBin(path.c_str());
    out.Int("binary", loaded);
    out.Int("version", ar.GetArVersion());
    out.Text("context", View(ParamArchive::GetErrorContext()));
    if (!loaded)
    {
        out.Int("text", ar.Load(path.c_str()));
        out.Int("version", ar.GetArVersion());
        out.Text("context", View(ParamArchive::GetErrorContext()));
    }
}

LSError RunPass(ParamArchive& ar, ParamArchive::Pass pass, Node& node, Context& context)
{
    context.fields = 0;
    ar.SetParams(&context);
    if (pass == ParamArchive::PassFirst)
    {
        context.missingItems = 0;
        ar.FirstPass();
    }
    else
    {
        ar.SecondPass();
    }
    return node.Serialize(ar);
}

// Load the first file quietly.
void Loaded(const Oracle::Input& in, const Schema& schema, Node& node, Context& context)
{
    Oracle::Dump quiet;
    ParamArchiveLoad ar;
    Open(ar, in, schema, quiet);
    RunPass(ar, ParamArchive::PassFirst, node, context);
    RunPass(ar, ParamArchive::PassSecond, node, context);
    context.errors.clear();
    // Links to a deleted object.
    std::erase_if(context.objects, [](const Targets& targets) { return targets.id == 16; });
    ParamArchive::CancelError();
}

std::string ReadAll(const std::string& path)
{
    std::ifstream file(path, std::ios::binary);
    std::stringstream data;
    data << file.rdbuf();
    return data.str();
}

std::string DumpSaved(ParamArchiveSave& ar, Node& node, Context& context, const Oracle::Input& in, Oracle::Dump& out)
{
    context.fields = 0;
    ar.SetParams(&context);
    const LSError result = node.Serialize(ar);
    DumpResult(result, context, out);
    const std::string textPath = in.path + ".text", binaryPath = in.path + ".binary";
    ar.Save(textPath.c_str());
    const std::string text = ReadAll(textPath);
    out.Blob("text", text.data(), text.size());
    ar.SaveBin(binaryPath.c_str());
    const std::string binary = ReadAll(binaryPath);
    out.Blob("binary", binary.data(), binary.size());
    return binaryPath;
}
} // namespace

ORACLE_OP(archive_load)
{
    UseDefaults();
    const Schema schema = ParseSchema(in.data);
    Context context{&schema};
    ParamArchiveLoad ar;
    Open(ar, in, schema, out);
    Node node;
    for (ParamArchive::Pass pass : {ParamArchive::PassFirst, ParamArchive::PassSecond, ParamArchive::PassFirst})
    {
        const LSError result = RunPass(ar, pass, node, context);
        DumpResult(result, context, out);
        out.Int("now", Glob.time.toInt());
        node.Dump(out);
    }
}

ORACLE_OP(archive_save)
{
    UseDefaults();
    const Schema schema = ParseSchema(in.data);
    Context context{&schema};
    std::string saved;
    {
        Node node;
        Loaded(in, schema, node, context);
        ParamArchiveSave ar(schema.version);
        saved = DumpSaved(ar, node, context, in, out);
    }

    // Its own output.
    ParamArchive::CancelError();
    ParamArchiveLoad load;
    out.Int("loaded", load.LoadBin(saved.c_str()));
    Node node;
    context.objects.clear();
    for (ParamArchive::Pass pass : {ParamArchive::PassFirst, ParamArchive::PassSecond})
    {
        const LSError result = RunPass(load, pass, node, context);
        DumpResult(result, context, out);
    }
    node.Dump(out);
    ParamArchive::CancelError();
    ParamArchiveSave ar(schema.version);
    DumpSaved(ar, node, context, in, out);
}

ORACLE_OP(archive_update)
{
    UseDefaults();
    const Schema schema = ParseSchema(in.data);
    Context context{&schema};
    Node node;
    Loaded(in, schema, node, context);
    ParamArchiveSave ar(schema.version);
    const std::string path = in.path + ".b";
    const bool parsed = ar.ParseBin(path.c_str());
    out.Int("binary", parsed);
    if (!parsed)
    {
        out.Int("text", ar.Parse(path.c_str()) == LSOK);
    }
    DumpSaved(ar, node, context, in, out);
}

ORACLE_OP(archive_binary)
{
    QOStream saved;
    SerializeBinStream save(&saved);
    for (size_t start : {0, 4, 52, 88})
    {
        const std::string data = in.data.substr(std::min(start, in.data.size()));
        QIStream stream(data.data(), static_cast<int>(data.size()));
        SerializeBinStream f(&stream);
        Matrix4 matrix;
        Matrix3 rotation;
        Vector3 vector;
        f << matrix;
        out.Int("error", stream.fail());
        f << rotation;
        out.Int("error", stream.fail());
        f << vector;
        out.Int("error", stream.fail());
        DumpVector(out, "matrix", matrix.DirectionAside());
        DumpVector(out, "matrix", matrix.DirectionUp());
        DumpVector(out, "matrix", matrix.Direction());
        DumpVector(out, "matrix", matrix.Position());
        DumpVector(out, "matrix", rotation.DirectionAside());
        DumpVector(out, "matrix", rotation.DirectionUp());
        DumpVector(out, "matrix", rotation.Direction());
        if (!stream.fail())
        {
            DumpVector(out, "vector", vector);
            save << vector;
        }
        save << rotation;
        save << matrix;
    }
    out.Blob("saved", saved.str(), saved.pcount());
}
