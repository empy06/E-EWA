// The other side is in Difftest/src/ops/service/answers.rs.

#include "../Oracle.hpp"

#include <Poseidon/Network/MasterServerServiceClient.hpp>

using namespace Poseidon;

static void DescribeSession(const MasterServerServiceSession& session, Oracle::Dump& out)
{
    out.Text("app", session.app);
    out.Text("address", session.address);
    out.Int("port", session.hostPort);
    out.Text("hostName", session.hostName);
    out.Text("mission", session.mission);
    out.Text("transport", session.transportImplementation);
    out.Int("actualVersion", session.actualVersion);
    out.Int("requiredVersion", session.requiredVersion);
    out.Text("versionTag", session.versionTag);
    out.Int("password", session.password);
    out.Int("gameState", session.gameState);
    out.Int("ping", session.ping);
    out.Int("players", session.numPlayers);
    out.Int("maxPlayers", session.maxPlayers);
    out.Int("timeLeft", session.timeLeft);
    out.Int("stateElapsedSeconds", session.stateElapsedSeconds);
    out.Text("mods", session.mod);
    for (const auto& package : session.modPackages)
    {
        out.Text("package", package.modId);
        out.Int("revision", package.packageRevision);
    }
    out.Int("equalModRequired", session.equalModRequired);
}

static void DescribeMod(const MasterServerServiceModCatalogEntry& entry, Oracle::Dump& out)
{
    out.Text("id", entry.modId);
    out.Text("app", entry.app);
    out.Int("actualVersion", entry.actualVersion);
    out.Text("versionTag", entry.versionTag);
    out.Int("compatible", entry.compatible);
    out.Text("name", entry.name);
    out.Text("version", entry.version);
    out.Int("packageRevision", entry.packageRevision);
    out.Text("sha256", entry.sha256);
    out.Int("publishedUnixMs", entry.publishedUnixMs);
    out.Text("folderName", entry.folderName);
    out.Text("description", entry.description);
    for (const std::string& author : entry.authors)
    {
        out.Text("author", author);
    }
    out.Text("homepageUrl", entry.homepageUrl);
    out.Text("downloadUrl", entry.downloadUrl);
    out.Int("sizeBytes", entry.sizeBytes);
}

ORACLE_OP(service_answers)
{
    const char* json = in.data.c_str();

    // All results have something in them before, which must be gone.
    std::vector<MasterServerServiceSession> sessions(2);
    bool ok = ParseMasterServerServiceListResponse(json, sessions);
    out.Int("sessions", ok ? static_cast<int64_t>(sessions.size()) : sessions.empty() ? -1 : -2);
    for (const auto& session : sessions)
    {
        DescribeSession(session, out);
    }

    std::vector<MasterServerServiceModCatalogEntry> mods(2);
    ok = ParseMasterServerServiceModListResponse(json, mods);
    out.Int("mods", ok ? static_cast<int64_t>(mods.size()) : mods.empty() ? -1 : -2);
    for (const auto& entry : mods)
    {
        DescribeMod(entry, out);
    }

    MasterServerServiceModCatalogEntry entry;
    entry.modId = "old";
    entry.packageRevision = 77;
    entry.authors = {"old"};
    ok = ParseMasterServerServiceModDetailResponse(json, entry);
    out.Int("mod", ok);
    if (ok)
    {
        DescribeMod(entry, out);
    }
    else
    {
        out.Int("cleared", entry.modId.empty() && entry.packageRevision == 1 && entry.authors.empty());
    }

    std::vector<MasterServerServiceModUsageServer> users(2);
    ok = ParseMasterServerServiceModUsageResponse(json, users);
    out.Int("users", ok ? static_cast<int64_t>(users.size()) : users.empty() ? -1 : -2);
    for (const auto& user : users)
    {
        out.Text("serverId", user.serverId);
        out.Text("hostName", user.hostName);
        out.Text("mission", user.mission);
        out.Int("players", user.players);
        out.Int("maxPlayers", user.maxPlayers);
        out.Int("password", user.password);
    }

    MasterServerServiceServerDetail detail;
    detail.server.address = "old";
    detail.server.modPackages.resize(1);
    detail.players.resize(1);
    detail.mods.resize(1);
    detail.playerHistory.resize(1);
    detail.recentSessions.resize(1);
    ok = ParseMasterServerServiceServerDetailResponse(json, detail);
    out.Int("detail", ok);
    if (!ok)
    {
        out.Int("cleared", detail.server.address.empty() && detail.server.modPackages.empty() &&
                               detail.server.timeLeft == 15 && detail.players.empty() && detail.mods.empty() &&
                               detail.playerHistory.empty() && detail.recentSessions.empty());
        return;
    }
    DescribeSession(detail.server, out);
    for (const auto& player : detail.players)
    {
        out.Text("player", player.name);
        out.Text("role", player.role);
    }
    for (const auto& reference : detail.mods)
    {
        out.Text("id", reference.modId);
        out.Text("name", reference.name);
        out.Int("known", reference.known);
        out.Text("version", reference.version);
        out.Text("description", reference.description);
        out.Text("homepageUrl", reference.homepageUrl);
        out.Text("downloadUrl", reference.downloadUrl);
    }
    for (const auto& sample : detail.playerHistory)
    {
        out.Int("observedUnixMs", sample.observedUnixMs);
        out.Int("players", sample.players);
    }
    for (const auto& session : detail.recentSessions)
    {
        out.Text("mission", session.mission);
        out.Text("label", session.label);
        out.Int("playedMinutes", session.playedMinutes);
        out.Int("peakPlayers", session.peakPlayers);
        out.Int("endedUnixMs", session.endedUnixMs);
    }
}
