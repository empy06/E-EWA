#include <Poseidon/Network/MasterServerPublisher.hpp>

#include <Poseidon/Network/MasterServerServiceClient.hpp>
#include <Poseidon/Network/Network.hpp>
#include <Poseidon/Network/NetworkServerCommon.hpp>
#include <Poseidon/Foundation/Framework/PoTime.hpp>

#include <string>
#include <Poseidon/Foundation/Strings/RString.hpp>
#if POSEIDON_USE_RUST
#include <memory>
#include <PoseidonRs/Bridge.hpp>
#include <PoseidonRs/NetService.h>
#endif

using Poseidon::Foundation::getSystemTime;

namespace Poseidon
{

namespace
{
#if !POSEIDON_USE_RUST
constexpr uint64_t ServicePublishIntervalMs = 30000;
constexpr uint64_t ServiceRetryIntervalMs = 5000;
#endif

MasterServerPublisherCallbacks GCallbacks{};
std::string GMasterServerHost;
std::string GProxyServer;
#if POSEIDON_USE_RUST
// As what the server is registered, and when to publish next.
std::unique_ptr<prs_publisher, decltype(&prs_publisher_free)> GPublisher{prs_publisher_new(), prs_publisher_free};
#else
std::string GPublishedServerId;
uint64_t GNextPublishMs = 0;
#endif

uint64_t NowMs()
{
    return getSystemTime() / 1000;
}

const char* ProxyServerArg()
{
    return GProxyServer.empty() ? nullptr : GProxyServer.c_str();
}

void ResetPublisherState()
{
    GCallbacks = {};
    GMasterServerHost.clear();
    GProxyServer.clear();
#if POSEIDON_USE_RUST
    GPublisher.reset(prs_publisher_new());
#else
    GPublishedServerId.clear();
    GNextPublishMs = 0;
#endif
}

bool QueryRegistration(MasterServerServiceRegistration& registration)
{
    if (GCallbacks.serviceRegistrationQuery == nullptr ||
        !GCallbacks.serviceRegistrationQuery(registration, GCallbacks.userdata))
    {
        return false;
    }

    if (registration.serverId.empty() && !registration.address.empty() && registration.hostPort > 0)
    {
        registration.serverId = BuildMasterServerServiceServerId(registration.address, registration.hostPort);
    }
    return !registration.serverId.empty();
}

bool PublishState(bool heartbeat)
{
    MasterServerServiceRegistration registration;
    if (!QueryRegistration(registration))
    {
        return false;
    }

    const bool ok =
        PublishMasterServerServiceRegistration(GMasterServerHost.c_str(), ProxyServerArg(), registration, heartbeat);
#if POSEIDON_USE_RUST
    const std::string& id = registration.serverId;
    prs_publisher_sent(GPublisher.get(), {Rust::Bytes(id.data()), id.size()}, ok, NowMs());
#else
    if (ok)
    {
        GPublishedServerId = registration.serverId;
    }
    GNextPublishMs = NowMs() + (ok ? ServicePublishIntervalMs : ServiceRetryIntervalMs);
#endif
    return ok;
}
} // namespace

bool StartMasterServerPublisher(const char* masterServerHost, const char* proxyServer, int queryPort,
                                const MasterServerPublisherCallbacks& callbacks)
{
    // Persist the server token per local port, so it survives restarts (the master then
    // recognizes us on re-register instead of treating it as a takeover).
#if POSEIDON_USE_RUST
    const RString tokenDir = Poseidon::GetUserDirectory();
    std::string tokenPath;
    prs_service_token_path({Rust::Bytes(tokenDir.Data()), static_cast<size_t>(tokenDir.GetLength())}, queryPort,
                           Rust::Append<std::string>, &tokenPath);
#else
    std::string tokenDir = Poseidon::GetUserDirectory().Data();
    if (!tokenDir.empty() && tokenDir.back() != '/' && tokenDir.back() != '\\')
    {
        tokenDir += '/';
    }
    const std::string tokenPath = tokenDir + "papabear_token_" + std::to_string(queryPort);
#endif
    SetMasterServerServiceTokenStore(tokenPath.c_str());

    ResetPublisherState();
    GCallbacks = callbacks;
    GMasterServerHost = masterServerHost != nullptr ? masterServerHost : "";
    GProxyServer = proxyServer != nullptr ? proxyServer : "";
    return PublishState(false);
}

void StopMasterServerPublisher()
{
#if POSEIDON_USE_RUST
    std::string publishedServerId;
    prs_publisher_server_id(GPublisher.get(), Rust::Append<std::string>, &publishedServerId);
    if (!publishedServerId.empty())
    {
        UnregisterMasterServerService(GMasterServerHost.c_str(), ProxyServerArg(), publishedServerId.c_str());
    }
#else
    if (!GPublishedServerId.empty())
    {
        UnregisterMasterServerService(GMasterServerHost.c_str(), ProxyServerArg(), GPublishedServerId.c_str());
    }
#endif
    ResetPublisherState();
}

void TickMasterServerPublisher()
{
#if POSEIDON_USE_RUST
    if (prs_publisher_is_due(GPublisher.get(), NowMs()))
    {
        PublishState(prs_publisher_is_registered(GPublisher.get()));
    }
#else
    if (NowMs() < GNextPublishMs)
    {
        return;
    }
    PublishState(!GPublishedServerId.empty());
#endif
}

void NotifyMasterServerStateChanged()
{
#if POSEIDON_USE_RUST
    PublishState(prs_publisher_is_registered(GPublisher.get()));
#else
    PublishState(!GPublishedServerId.empty());
#endif
}

} // namespace Poseidon
