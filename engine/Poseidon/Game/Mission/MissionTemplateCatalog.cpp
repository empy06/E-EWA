#include <Poseidon/Game/Mission/MissionTemplateCatalog.hpp>

#include <Poseidon/Core/ModSystem.hpp>
#include <Poseidon/Foundation/platform.hpp>
#include <Poseidon/IO/Filesystem/DirScanner.hpp>
#include <Poseidon/UI/Locale/MissionHtmlLocalization.hpp>

#include <cctype>
#include <set>
#include <string.h>
#include <string>
#if POSEIDON_USE_RUST
#include <PoseidonRs/GameMission.h>
#endif

namespace Poseidon
{

namespace
{

bool EndsWithIgnoreCase(const char* value, const char* suffix)
{
#if POSEIDON_USE_RUST
    return prs_ends_with_ignore_case(reinterpret_cast<const uint8_t*>(value), strlen(value),
                                     reinterpret_cast<const uint8_t*>(suffix), strlen(suffix));
#else
    const size_t valueLen = strlen(value);
    const size_t suffixLen = strlen(suffix);
    return valueLen >= suffixLen && stricmp(value + valueLen - suffixLen, suffix) == 0;
#endif
}

RString StripSuffix(RString value, const char* suffix)
{
#if POSEIDON_USE_RUST
    const size_t keep =
        prs_strip_suffix_len(static_cast<size_t>(value.GetLength()), strlen(suffix));
    return value.Substring(0, static_cast<int>(keep));
#else
    return value.Substring(0, value.GetLength() - (int)strlen(suffix));
#endif
}

void AddTemplate(AutoArray<MissionTemplateEntry>& templates, RString name, RString basePath, bool bank)
{
    MissionTemplateEntry& entry = templates.Append();
    entry.name = name;
    entry.basePath = basePath;
    entry.bank = bank;
}

void ScanTemplateEntries(AutoArray<MissionTemplateEntry>& templates, std::set<std::string>& seen, RString root,
                         RString world, bool multiplayer, bool bank)
{
    char suffix[256];
    snprintf(suffix, sizeof(suffix), bank ? ".%s.pbo" : ".%s", (const char*)world);

    DirScanner scanner;
    if (!scanner.First(root, nullptr))
        return;

    do
    {
        if (scanner.IsDirectory() == bank)
            continue;

        const RString filename = scanner.GetName();
        if (!EndsWithIgnoreCase(filename, suffix))
            continue;

        const RString templ = StripSuffix(filename, suffix);
        std::string key((const char*)templ);
        for (char& c : key)
            c = static_cast<char>(tolower(static_cast<unsigned char>(c)));
        if (!seen.insert(key).second)
            continue; // a mod (scanned first) or an earlier same-name entry already claimed this template
        AddTemplate(templates, templ, GetMissionTemplateBasePath(multiplayer, templ, world), bank);
    } while (scanner.Next());
}

} // namespace

RString GetMissionTemplateRoot(bool multiplayer)
{
#if POSEIDON_USE_RUST
    return RString(prs_mission_template_root(multiplayer));
#else
    return multiplayer ? RString("Templates") : RString("SPTemplates");
#endif
}

RString GetMissionTemplateBasePath(bool multiplayer, RString templ, RString world)
{
#if POSEIDON_USE_RUST
    const uint8_t* tData = reinterpret_cast<const uint8_t*>(static_cast<const char*>(templ));
    const size_t tLen = static_cast<size_t>(templ.GetLength());
    const uint8_t* wData = reinterpret_cast<const uint8_t*>(static_cast<const char*>(world));
    const size_t wLen = static_cast<size_t>(world.GetLength());
    const size_t total = prs_mission_template_base_path(multiplayer, tData, tLen, wData, wLen, nullptr, 0);
    std::string buf(total, '\0');
    if (total > 0)
    {
        prs_mission_template_base_path(multiplayer, tData, tLen, wData, wLen,
                                       reinterpret_cast<uint8_t*>(buf.data()), total);
    }
    return RString(buf.c_str());
#else
    return GetMissionTemplateRoot(multiplayer) + RString("\\") + templ + RString(".") + world;
#endif
}

RString ResolveMissionTemplateDisplayName(RString missionDirectory, RString fallback)
{
    RString displayName = LoadLocalizedMissionBriefingName(missionDirectory, fallback);
    return displayName.GetLength() > 0 ? displayName : fallback;
}

RString GetMissionTemplateSelectorText(const MissionTemplateEntry& templ)
{
    return templ.name;
}

void ListMissionTemplates(AutoArray<MissionTemplateEntry>& templates, bool multiplayer, RString world)
{
    templates.Clear();

    const RString subRoot = GetMissionTemplateRoot(multiplayer);

    std::set<std::string> seen;
    struct Ctx
    {
        AutoArray<MissionTemplateEntry>* templates;
        std::set<std::string>* seen;
        RString world;
        bool multiplayer;
        RString subRoot;
    } ctx{&templates, &seen, world, multiplayer, subRoot};

    // Every active mod's Templates/SPTemplates (packed only) plus the base, additively and deduped
    // case-folded (mods first). basePath stays relative; the load side resolves it via the mod dir.
    ModSystem::EnumDirectories(
        [](RStringB dir, void* context) -> bool
        {
            auto* c = static_cast<Ctx*>(context);
            if (dir.GetLength() == 0)
            {
                ScanTemplateEntries(*c->templates, *c->seen, c->subRoot, c->world, c->multiplayer, false);
                ScanTemplateEntries(*c->templates, *c->seen, c->subRoot, c->world, c->multiplayer, true);
            }
            else
            {
                const char sep[2] = {PATH_SEP, '\0'};
                const RString modRoot = RString((const char*)dir) + RString(sep) + c->subRoot;
                ScanTemplateEntries(*c->templates, *c->seen, modRoot, c->world, c->multiplayer, true);
            }
            return false;
        },
        &ctx);
}

} // namespace Poseidon
