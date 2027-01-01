#include <Poseidon/Network/NetworkMissionTransfer.hpp>

#include <Poseidon/Foundation/Platform/GamePaths.hpp>
#include <Poseidon/Foundation/Common/Filenames.hpp>
#include <Poseidon/Network/Network.hpp>
#include <Poseidon/IO/Streams/QBStream.hpp>
#include <Poseidon/Foundation/Algorithms/Crc.hpp>

#include <filesystem>
#include <stdio.h>
#include <string.h>
#include <string>
#include <system_error>
#include <Poseidon/Foundation/Common/GamePaths.hpp>
#include <Poseidon/Foundation/Containers/RStringArray.hpp>
#include <Poseidon/Foundation/Strings/RString.hpp>
#include <Poseidon/Foundation/platform.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetRules.h>
#include <PoseidonRs/Bridge.hpp>
#endif

namespace Poseidon
{

bool ValidateNetworkMissionFileOnDisk(const RString& missionPath, int expectedFileSizeL, int expectedFileSizeH,
                                      int expectedFileCrc)
{
    const RString fileNameExt = missionPath + RString(".pbo");

    std::error_code ec;
    const auto fileSize = std::filesystem::file_size(std::string(fileNameExt), ec);
    if (ec)
    {
        return false;
    }

    QIFStream f;
    f.open(fileNameExt);
    Poseidon::Foundation::CRCCalculator crc;
    return DoesNetworkMissionFileMatchHeader(fileSize, crc.CRC(f.act(), f.rest()), expectedFileSizeL, expectedFileSizeH,
                                             expectedFileCrc);
}

#if POSEIDON_USE_RUST
static prs_rules_text RulesTextOfCStr(const char* s)
{
    return s ? prs_rules_text{reinterpret_cast<const uint8_t*>(s), strlen(s)} : prs_rules_text{nullptr, 0};
}

static RString RulesWriteRString(void (*fn)(prs_rules_text, prs_write_fn, void*), const char* arg)
{
    std::string out;
    fn(RulesTextOfCStr(arg), &Poseidon::Rust::Append<std::string>, &out);
    return out.empty() ? RString() : RString(out.c_str());
}

static RString RulesWriteRString2(void (*fn)(prs_rules_text, prs_rules_text, prs_write_fn, void*), const char* a,
                                  const char* b)
{
    std::string out;
    fn(RulesTextOfCStr(a), RulesTextOfCStr(b), &Poseidon::Rust::Append<std::string>, &out);
    return out.empty() ? RString() : RString(out.c_str());
}
#endif

bool IsSafeNetworkMissionFileName(const char* missionFileName)
{
#if POSEIDON_USE_RUST
    return missionFileName != nullptr && prs_rules_is_safe_mission_file_name(RulesTextOfCStr(missionFileName));
#else
    return missionFileName != nullptr && missionFileName[0] != 0 && IsRelativePath(missionFileName) &&
           strchr(missionFileName, '/') == nullptr && strchr(missionFileName, '\\') == nullptr;
#endif
}

RString BuildNetworkMissionTransferCacheBasePath(const char* missionFileName)
{
#if POSEIDON_USE_RUST
    if (missionFileName == nullptr)
    {
        return RString();
    }
    const RString folder = RString(GamePaths::Instance().CacheDir().c_str()) +
                           RString(GameDirs::MPMissionsCachePath().c_str());
    return RulesWriteRString2(&prs_rules_mission_cache_base_path, folder.Data(), missionFileName);
#else
    if (!IsSafeNetworkMissionFileName(missionFileName))
    {
        return RString();
    }

    return RString(GamePaths::Instance().CacheDir().c_str()) + RString(GameDirs::MPMissionsCachePath().c_str()) +
           RString(missionFileName);
#endif
}

RString BuildNetworkMissionTransferCachePboPath(const char* missionFileName)
{
#if POSEIDON_USE_RUST
    if (missionFileName == nullptr)
    {
        return RString();
    }
    const RString folder = RString(GamePaths::Instance().CacheDir().c_str()) +
                           RString(GameDirs::MPMissionsCachePath().c_str());
    return RulesWriteRString2(&prs_rules_mission_cache_pbo_path, folder.Data(), missionFileName);
#else
    const RString basePath = BuildNetworkMissionTransferCacheBasePath(missionFileName);
    return basePath.GetLength() > 0 ? basePath + RString(".pbo") : RString();
#endif
}

RString BuildNetworkMissionTransferCachePboPathFromTransferPath(const char* transferPath)
{
#if POSEIDON_USE_RUST
    if (transferPath == nullptr)
    {
        return RString();
    }
    const RString folder = RString(GamePaths::Instance().CacheDir().c_str()) +
                           RString(GameDirs::MPMissionsCachePath().c_str());
    return RulesWriteRString2(&prs_rules_mission_cache_pbo_from_transfer, folder.Data(), transferPath);
#else
    if (transferPath == nullptr)
    {
        return RString();
    }

    const char* fileName = GetFilenameExt(transferPath);
    const char* ext = strrchr(fileName, '.');
    if (ext == nullptr || stricmp(ext, ".pbo") != 0)
    {
        return RString();
    }

    return BuildNetworkMissionTransferCachePboPath(RString(fileName).Substring(0, ext - fileName));
#endif
}

RString BuildNetworkMissionTransferBankPath(const char* transferPath)
{
#if POSEIDON_USE_RUST
    if (transferPath == nullptr)
    {
        return RString();
    }
    return RulesWriteRString(&prs_rules_mission_bank_path, transferPath);
#else
    if (transferPath == nullptr)
    {
        return RString();
    }

    const char* ext = strrchr(transferPath, '.');
    if (ext == nullptr || stricmp(ext, ".pbo") != 0)
    {
        return RString(transferPath);
    }

    return RString(transferPath).Substring(0, ext - transferPath);
#endif
}

RString BuildNetworkMissionTransferFailureMessage(const char* format, const char* playerName, const char* transferPath)
{
    char message[512];
    snprintf(message, sizeof(message), "%s", "");

    if (format != nullptr && playerName != nullptr)
    {
        snprintf(message, sizeof(message), format, playerName);
        if (transferPath != nullptr)
        {
            sprintf(message + strlen(message), " - %s", transferPath);
        }
    }

    return message;
}

RString BuildNetworkMissionBriefingErrorMessage(const char* loadErrorMessage, const char* missingAddonMessage)
{
    if (loadErrorMessage != nullptr && loadErrorMessage[0] != 0)
    {
        return RString(loadErrorMessage);
    }

    return missingAddonMessage != nullptr ? RString(missingAddonMessage) : RString();
}

RString BuildNetworkMissionMissingAddonMessage(const char* baseMessage, const FindArrayRStringCI& missingAddons)
{
    RString message = baseMessage != nullptr ? RString(baseMessage) : RString();
    for (int i = 0; i < missingAddons.Size(); ++i)
    {
        if (i > 0)
        {
            message = message + RString(", ");
        }
        message = message + missingAddons[i];
    }
    return message;
}

} // namespace Poseidon
