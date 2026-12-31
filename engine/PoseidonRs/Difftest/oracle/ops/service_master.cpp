// The other side is in Difftest/src/ops/service/{request,master}.rs.
//
// The engine's files are compiled in here once more, without the network, the clock, the user's folder and
// the tag of this build.

#include <Poseidon/Foundation/PoseidonPCH.hpp>

#include "../Oracle.hpp"
#include "service_script.hpp"

#include <Poseidon/Core/Version.hpp>
#include <Poseidon/Foundation/Framework/Log.hpp>
#include <Poseidon/Foundation/Framework/PoTime.hpp>
#include <Poseidon/Foundation/Strings/StrFormat.hpp>
#include <Poseidon/Network/MasterServerBrowser.hpp>
#include <Poseidon/Network/MasterServerPublisher.hpp>
#include <Poseidon/Network/MasterServerServiceClient.hpp>
#include <Poseidon/Network/Network.hpp>
#include <Poseidon/Network/NetworkConfig.hpp>
#include <Poseidon/Network/NetworkServerCommon.hpp>
#include <Poseidon/Network/XML/Xml.hpp>

#include <algorithm>
#include <atomic>
#include <condition_variable>
#include <curl/curl.h>
#include <filesystem>
#include <fstream>
#include <memory>
#include <mutex>
#include <optional>
#include <sstream>
#include <thread>
#include <type_traits>
#include <vector>

namespace
{
// What the network and the system do, as the script says.
struct FakeWorld
{
    // Of the next requests.
    CURLcode result = CURLE_OK;
    long status = 200;
    std::string body;
    // What the second way to read gives.
    std::optional<std::string> download;

    std::string userDirectory;
    uint64_t now = 0; // ms
    std::string versionTag = "dev";

    Oracle::Dump* out = nullptr;

    // Requests of another thread wait until it is their turn.
    std::thread::id mainThread;
    std::mutex mutex;
    std::condition_variable changed;
    bool released = false;
};
FakeWorld* GFake = nullptr;

struct FakeCurl
{
    std::string url, userAgent, method, body, token;
    const char* bodyData = nullptr;
    long bodySize = 0;
    size_t (*write)(char*, size_t, size_t, void*) = nullptr;
    void* writeTo = nullptr;
};

CURL* FakeCurlInit()
{
    return reinterpret_cast<CURL*>(new FakeCurl);
}

void FakeCurlCleanup(CURL* curl)
{
    delete reinterpret_cast<FakeCurl*>(curl);
}

template <class Value>
void FakeCurlSet(CURL* handle, CURLoption option, Value value)
{
    FakeCurl& curl = *reinterpret_cast<FakeCurl*>(handle);
    if constexpr (std::is_same_v<Value, const char*>)
    {
        switch (option)
        {
            case CURLOPT_URL:
                curl.url = value;
                break;
            case CURLOPT_USERAGENT:
                curl.userAgent = value;
                break;
            case CURLOPT_CUSTOMREQUEST:
                curl.method = value;
                break;
            case CURLOPT_POSTFIELDS:
                curl.bodyData = value;
                break;
            default:
                break;
        }
    }
    else if constexpr (std::is_same_v<Value, long>)
    {
        if (option == CURLOPT_POSTFIELDSIZE)
        {
            curl.bodySize = value;
        }
    }
    else if constexpr (std::is_same_v<Value, std::string*>)
    {
        curl.writeTo = value;
    }
    else if constexpr (std::is_same_v<Value, size_t (*)(char*, size_t, size_t, void*)>)
    {
        curl.write = value;
    }
    else if constexpr (std::is_same_v<Value, curl_slist*>)
    {
        const std::string prefix = "Authorization: Bearer ";
        for (const curl_slist* header = value; header; header = header->next)
        {
            const std::string text = header->data;
            if (text.compare(0, prefix.size(), prefix) == 0)
            {
                curl.token = text.substr(prefix.size());
            }
        }
    }
}

CURLcode FakeCurlPerform(CURL* handle)
{
    FakeCurl& curl = *reinterpret_cast<FakeCurl*>(handle);
    if (std::this_thread::get_id() != GFake->mainThread)
    {
        std::unique_lock lock(GFake->mutex);
        GFake->changed.wait(lock, [] { return GFake->released; });
        GFake->released = false;
    }
    if (curl.bodyData)
    {
        curl.body.assign(curl.bodyData, static_cast<size_t>(curl.bodySize));
    }
    GFake->out->Text("method", curl.method);
    GFake->out->Text("url", curl.url);
    GFake->out->Text("agent", curl.userAgent);
    GFake->out->Text("token", curl.token);
    GFake->out->Text("body", curl.body);
    if (GFake->result == CURLE_OK)
    {
        curl.write(GFake->body.data(), 1, GFake->body.size(), curl.writeTo);
    }
    return GFake->result;
}

void FakeCurlInfo(CURL*, CURLINFO, long* status)
{
    *status = GFake->status;
}
} // namespace

static char* FakeDownloadFile(const char* url, size_t& size, const char*)
{
    GFake->out->Text("download", url);
    if (!GFake->download)
    {
        return nullptr;
    }
    size = GFake->download->size();
    char* data = static_cast<char*>(malloc(size + 1));
    memcpy(data, GFake->download->data(), size);
    return data;
}

namespace Poseidon
{
static RString FakeUserDirectory()
{
    return GFake->userDirectory.c_str();
}
static RString FakeVersionTag()
{
    return GFake->versionTag.c_str();
}
namespace Foundation
{
static unsigned64 FakeSystemTime()
{
    return GFake->now * 1000;
}
} // namespace Foundation
} // namespace Poseidon

#undef curl_easy_setopt
#undef curl_easy_getinfo
#define curl_easy_init FakeCurlInit
#define curl_easy_cleanup FakeCurlCleanup
#define curl_easy_setopt FakeCurlSet
#define curl_easy_perform FakeCurlPerform
#define curl_easy_getinfo FakeCurlInfo
#define DownloadFile FakeDownloadFile
#define GetUserDirectory FakeUserDirectory
#define GetVersionTag FakeVersionTag
#define getSystemTime FakeSystemTime

#include "../../../../Poseidon/Network/MasterServerBrowser.cpp"
#include "../../../../Poseidon/Network/MasterServerPublisher.cpp"
#include "../../../../Poseidon/Network/MasterServerServiceClient.cpp"

using namespace Poseidon;
using Oracle::ServiceScript;

ORACLE_OP(service_request)
{
    FakeWorld world;
    GFake = &world;
    ServiceScript script(in.data);
    while (!script.Done())
    {
        const int step = script.Below(12);
        out.Int("step", step);
        switch (step)
        {
            case 0:
            {
                const std::string url = script.Text();
                std::string address = "old";
                int port = 77;
                out.Int("usable", TryParseMasterServerServiceServerAddress(url.c_str(), address, port));
                out.Text("address", address);
                out.Int("port", port);
                break;
            }
            case 1:
            {
                const std::string address = script.Text();
                out.Text("id", BuildMasterServerServiceServerId(address, script.Int()));
                break;
            }
            case 2:
                world.versionTag = script.Text().c_str();
                break;
            case 3:
                out.Text("agent", BuildMasterServerServiceUserAgent(script.Text().c_str()));
                break;
            case 4:
            {
                const std::string host = script.Text();
                out.Text("url", BuildMasterServerServiceResourceUrl(host.c_str(), script.Text().c_str()));
                break;
            }
            case 5:
            {
                const std::string host = script.Text();
                const std::string id = script.Text();
                out.Text("page", BuildMasterServerServiceServerDetailUrl(host.c_str(), id.c_str()));
                out.Text("page", BuildMasterServerServiceUnregisterUrl(host.c_str(), id.c_str()));
                out.Text("page", BuildMasterServerServiceModDetailUrl(host.c_str(), id.c_str()));
                out.Text("page", BuildMasterServerServiceModVersionsUrl(host.c_str(), id.c_str()));
                out.Text("page", BuildMasterServerServiceModServersUrl(host.c_str(), id.c_str()));
                break;
            }
            case 6:
            case 7:
            {
                const std::string host = script.Text();
                const std::string serverName = script.Text();
                const std::string missionName = script.Text();
                MasterServerBrowserFilter filter;
                filter.serverName = serverName.c_str();
                filter.missionName = missionName.c_str();
                filter.minPlayers = script.Int();
                filter.maxPlayers = script.Int();
                filter.includeFullServers = script.Flag();
                out.Text("list", BuildMasterServerServiceListUrl(host.c_str(), filter));
                break;
            }
            case 8:
            {
                const std::string host = script.Text();
                out.Text("mods", BuildMasterServerServiceModListUrl(host.c_str(), script.Text().c_str()));
                break;
            }
            case 9:
            {
                MasterServerServiceRegistration registration;
                for (std::string* text :
                     {&registration.app, &registration.serverId, &registration.address, &registration.hostName,
                      &registration.mission, &registration.transportImplementation, &registration.versionTag,
                      &registration.mod, &registration.platform, &registration.island, &registration.description,
                      &registration.param1, &registration.param2, &registration.requiredAddons})
                {
                    *text = script.Text();
                }
                for (int i = script.Below(4); i > 0; i--)
                {
                    const std::string id = script.Text();
                    registration.modPackages.push_back({id, script.Long()});
                }
                for (int* number :
                     {&registration.hostPort, &registration.actualVersion, &registration.requiredVersion,
                      &registration.gameState, &registration.numPlayers, &registration.maxPlayers,
                      &registration.timeLeft, &registration.stateElapsedSeconds, &registration.difficulty,
                      &registration.respawn, &registration.respawnDelay})
                {
                    *number = script.Int();
                }
                for (bool* flag : {&registration.password, &registration.equalModRequired, &registration.cadetMode,
                                   &registration.joinInProgress, &registration.disabledAI,
                                   &registration.sessionLocked, &registration.dedicated})
                {
                    *flag = script.Flag();
                }
                out.Text("json", BuildMasterServerServiceRegistrationJson(registration));
                break;
            }
            case 10:
            {
                const std::string text = script.Text();
                out.Text("error", SanitizeMasterServerServiceError(text));
                out.Text("error", SanitizeMasterServerServiceError(text, static_cast<size_t>(script.Below(20))));
                break;
            }
            default:
                out.Text("attribution",
                         static_cast<const char*>(FormatNetworkMasterServerAttribution(script.Text().c_str())));
                break;
        }
    }
    GFake = nullptr;
}

namespace
{
const char* const Hosts[] = {"https://m", "", "m/"};
const char* const Bodies[] = {"",
                              "{}",
                              "{\"token\":\"first\"}",
                              "{\"token\":\"second \"}",
                              "{\"token\":\"two\\nlines\"}",
                              "{\"token\":\"\"}",
                              "{\"token\":5}",
                              "[\"token\"]",
                              "<html>",
                              "[{\"address\":\"1.2.3.4\",\"hostport\":2302}]",
                              "[{\"address\":\"a\"},{\"address\":\"b\"},7]"};
const char* const TokenFiles[] = {"", "saved", "saved \r\n", "one\ntwo", " \n", "  a b  "};

struct FakeServer
{
    bool known = true;
    std::string id;
    std::string address = "10.0.0.5";
    int port = 2302;

    static bool Query(MasterServerServiceRegistration& registration, void* userdata)
    {
        const FakeServer& server = *static_cast<FakeServer*>(userdata);
        registration.serverId = server.id;
        registration.address = server.address;
        registration.hostPort = server.port;
        return server.known;
    }
};

void DumpFiles(const std::filesystem::path& root, Oracle::Dump& out)
{
    std::vector<std::filesystem::path> paths;
    for (const auto& entry : std::filesystem::recursive_directory_iterator(root))
    {
        paths.push_back(entry.path());
    }
    std::sort(paths.begin(), paths.end(), [](const auto& a, const auto& b) { return a.string() < b.string(); });
    for (const auto& path : paths)
    {
        out.Text("file", std::filesystem::relative(path, root).string());
        if (std::filesystem::is_regular_file(path))
        {
            std::ifstream file(path, std::ios::binary);
            std::stringstream text;
            text << file.rdbuf();
            out.Text("holds", text.str());
        }
    }
}

void DumpBrowser(MasterServerBrowser* browser, Oracle::Dump& out)
{
    out.Int("state", static_cast<int>(GetMasterServerBrowserState(browser)));
    const int count = GetMasterServerBrowserCount(browser);
    out.Int("count", count);
    for (int i = -1; i <= count; i++)
    {
        MasterServerSessionInfo session;
        if (TryGetMasterServerBrowserSession(browser, i, session))
        {
            out.Text("address", session.address);
        }
    }
}
} // namespace

ORACLE_OP(service_master)
{
    namespace fs = std::filesystem;
    const fs::path root = in.path + ".cpp.d";
    fs::remove_all(root);
    fs::create_directories(root / "user");

    FakeWorld world;
    world.out = &out;
    world.mainThread = std::this_thread::get_id();
    GFake = &world;
    FakeServer server;
    MasterServerBrowser* browser = CreateMasterServerBrowser(Hosts[0], nullptr, nullptr);
    bool fetching = false;
    // Lets the other thread do its request, and waits for the end.
    const auto finishFetch = [&]
    {
        if (!fetching)
        {
            return;
        }
        fetching = false;
        {
            std::lock_guard lock(world.mutex);
            world.released = true;
        }
        world.changed.notify_all();
        while (!browser->fetchDone.load())
        {
            std::this_thread::yield();
        }
    };

    ServiceScript script(in.data);
    while (!script.Done())
    {
        const int step = script.Below(18);
        out.Int("step", step);
        switch (step)
        {
            case 0:
            {
                static const char* const folders[] = {"/user", "/user/", "/user/a\\", "/missing"};
                world.userDirectory = root.string() + folders[script.Below(4)];
                const char* host = Hosts[script.Below(3)];
                MasterServerPublisherCallbacks callbacks;
                callbacks.serviceRegistrationQuery = FakeServer::Query;
                callbacks.userdata = &server;
                out.Int("ok", StartMasterServerPublisher(host, nullptr, script.Below(3), callbacks));
                break;
            }
            case 1:
                StopMasterServerPublisher();
                break;
            case 2:
            case 3:
            case 4:
                TickMasterServerPublisher();
                break;
            case 5:
                NotifyMasterServerStateChanged();
                break;
            case 6:
            case 7:
            {
                static const uint64_t passed[] = {1, 4999, 5000, 5001, 29999, 30000, 30001, 100};
                world.now += passed[script.Below(8)];
                break;
            }
            case 8:
            case 9:
            {
                static const long statuses[] = {200, 200, 200, 299, 300, 404, 500, 199};
                world.result = script.Below(5) == 0 ? CURLE_COULDNT_CONNECT : CURLE_OK;
                world.status = statuses[script.Below(8)];
                world.body = Bodies[script.Below(std::size(Bodies))];
                world.download.reset();
                if (script.Flag())
                {
                    world.download = Bodies[script.Below(std::size(Bodies))];
                }
                break;
            }
            case 10:
            {
                static const char* const ids[] = {"", "own:1", "own/2"};
                static const char* const addresses[] = {"10.0.0.5", "", "[::1]"};
                static const int ports[] = {2302, 0, -1};
                server.known = script.Below(5) != 0;
                server.id = ids[script.Below(3)];
                server.address = addresses[script.Below(3)];
                server.port = ports[script.Below(3)];
                break;
            }
            case 11:
            {
                const fs::path path = root / "user" / ("papabear_token_" + std::to_string(script.Below(3)));
                fs::remove_all(path);
                const int kind = script.Below(8);
                if (kind < 6)
                {
                    std::ofstream(path, std::ios::binary) << TokenFiles[kind];
                }
                else if (kind == 6)
                {
                    fs::create_directory(path);
                    std::ofstream(path / "full") << "x";
                }
                break;
            }
            case 12:
            {
                static const char* const names[] = {"", "a b"};
                MasterServerBrowserFilter filter;
                filter.serverName = names[script.Below(2)];
                filter.minPlayers = script.Below(2);
                if (GetMasterServerBrowserState(browser) == MasterServerBrowserState::Idle)
                {
                    finishFetch(); // this waits for it otherwise
                    UpdateMasterServerBrowser(browser, filter);
                    fetching = true;
                }
                else
                {
                    UpdateMasterServerBrowser(browser, filter);
                }
                break;
            }
            case 13:
                finishFetch();
                break;
            case 14:
                ThinkMasterServerBrowser(browser);
                break;
            case 15:
                HaltMasterServerBrowser(browser);
                break;
            case 16:
                ClearMasterServerBrowser(browser);
                break;
            default:
            {
                const char* host = Hosts[script.Below(3)];
                switch (script.Below(5))
                {
                    case 0:
                    {
                        MasterServerServiceServerDetail detail;
                        out.Int("server", FetchMasterServerServiceServerDetail(host, "a:1", nullptr, detail));
                        break;
                    }
                    case 1:
                    {
                        std::vector<MasterServerServiceModCatalogEntry> mods(1);
                        out.Int("mods", FetchMasterServerServiceModList(host, "words", nullptr, mods));
                        out.Int("count", static_cast<int64_t>(mods.size()));
                        break;
                    }
                    case 2:
                    {
                        MasterServerServiceModCatalogEntry mod;
                        out.Int("mod", FetchMasterServerServiceModDetail(host, "id", nullptr, mod));
                        break;
                    }
                    case 3:
                    {
                        std::vector<MasterServerServiceModCatalogEntry> mods(1);
                        out.Int("versions", FetchMasterServerServiceModVersions(host, "id", nullptr, mods));
                        out.Int("count", static_cast<int64_t>(mods.size()));
                        break;
                    }
                    default:
                    {
                        std::vector<MasterServerServiceModUsageServer> users(1);
                        out.Int("users", FetchMasterServerServiceModServers(host, "id", nullptr, users));
                        out.Int("count", static_cast<int64_t>(users.size()));
                        break;
                    }
                }
                break;
            }
        }
        DumpBrowser(browser, out);
        DumpFiles(root, out);
    }
    finishFetch();
    DestroyMasterServerBrowser(browser);
    StopMasterServerPublisher();
    GFake = nullptr;
    fs::remove_all(root);
}
