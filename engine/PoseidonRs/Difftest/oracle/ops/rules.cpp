// Differential comparison op `rules`; the Rust side is in Difftest/src/ops/rules.rs.

#include "../Oracle.hpp"

#include <Poseidon/Foundation/Common/Filenames.hpp>
#include <Poseidon/Network/NetworkCustomAssets.hpp>
namespace Poseidon
{
bool IsSafeNetworkMissionFileName(const char* missionFileName);
}
#include <Poseidon/Network/NetworkFileTransfer.hpp>
#include <Poseidon/Network/NetworkMissionTransfer.hpp>
#include <Poseidon/Network/NetworkServerAuth.hpp>
#include <Poseidon/Network/NetworkServerDispatch.hpp>
#include <Poseidon/Network/WireBounds.hpp>

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <limits>
#include <string>
#include <vector>

namespace
{
struct Cursor
{
    const uint8_t* data;
    size_t size;
    size_t pos = 0;

    bool U8(uint8_t& out)
    {
        if (pos >= size)
            return false;
        out = data[pos++];
        return true;
    }
    bool Bool(bool& out)
    {
        uint8_t b = 0;
        if (!U8(b))
            return false;
        out = (b & 1) != 0;
        return true;
    }
    bool I32(int32_t& out)
    {
        if (size - pos < 4)
            return false;
        uint32_t v = uint32_t(data[pos]) | (uint32_t(data[pos + 1]) << 8) | (uint32_t(data[pos + 2]) << 16) |
                     (uint32_t(data[pos + 3]) << 24);
        pos += 4;
        out = static_cast<int32_t>(v);
        return true;
    }
    bool U32(uint32_t& out)
    {
        int32_t v = 0;
        if (!I32(v))
            return false;
        out = static_cast<uint32_t>(v);
        return true;
    }
    bool I64(int64_t& out)
    {
        if (size - pos < 8)
            return false;
        uint64_t v = 0;
        for (int i = 0; i < 8; ++i)
        {
            v |= uint64_t(data[pos + i]) << (8 * i);
        }
        pos += 8;
        out = static_cast<int64_t>(v);
        return true;
    }
    bool F32(float& out)
    {
        uint32_t bits = 0;
        if (!U32(bits))
            return false;
        memcpy(&out, &bits, 4);
        return true;
    }
    bool Bytes(std::string& out)
    {
        uint8_t len = 0;
        if (!U8(len) || size - pos < len)
            return false;
        out.assign(reinterpret_cast<const char*>(data + pos), len);
        pos += len;
        return true;
    }
};

void B(Oracle::Dump& out, std::string_view key, bool v)
{
    out.Int(key, v ? 1 : 0);
}

void T(Oracle::Dump& out, std::string_view key, const void* data, size_t size)
{
    out.Text(key, std::string_view(static_cast<const char*>(data), size));
}

void T(Oracle::Dump& out, std::string_view key, const RString& s)
{
    out.Text(key, std::string_view(s.Data(), static_cast<size_t>(s.GetLength())));
}

std::string UntilNul(const std::string& s)
{
    const size_t n = s.find('\0');
    return n == std::string::npos ? s : s.substr(0, n);
}

bool StartsWithCI(const std::string& haystack, const std::string& needle)
{
    if (haystack.size() < needle.size())
        return false;
    return strnicmp(haystack.c_str(), needle.c_str(), needle.size()) == 0;
}

bool FileStartsWith(const std::string& name, const std::string& prefix, const std::string& userDir)
{
    if (StartsWithCI(name, prefix))
        return true;
    return StartsWithCI(name, userDir + prefix);
}

struct RecFile
{
    std::string name;
    std::vector<bool> segments;
    std::vector<uint8_t> data;
    int32_t received = 0;
};

struct ReceiverState
{
    std::vector<RecFile> files;

    int64_t UnfinishedBytes(const std::string& prefix, const std::string& userDir) const
    {
        int64_t bytes = 0;
        for (const auto& f : files)
        {
            if (prefix.empty() || FileStartsWith(f.name, prefix, userDir))
            {
                bytes += static_cast<int64_t>(f.data.size());
            }
        }
        return bytes;
    }

    bool IsReceiving(const std::string& path) const
    {
        for (const auto& f : files)
        {
            if (f.name == path)
                return true;
        }
        return false;
    }

    void DropUnfinished(const std::string& prefix, const std::string& userDir)
    {
        for (int i = static_cast<int>(files.size()) - 1; i >= 0; --i)
        {
            if (FileStartsWith(files[i].name, prefix, userDir))
            {
                files.erase(files.begin() + i);
            }
        }
    }

    bool HasSegment(const std::string& path, int32_t segment) const
    {
        if (segment < 0)
            return false;
        for (const auto& f : files)
        {
            if (f.name == path && segment < static_cast<int32_t>(f.segments.size()))
            {
                return f.segments[segment];
            }
        }
        return false;
    }

    int32_t Receive(const std::string& path, int32_t totSize, int32_t totSeg, int32_t seg, int32_t off,
                    const std::string& payload, std::vector<uint8_t>& completed)
    {
        static const int32_t kMaxTransferBytes = 256 * 1024 * 1024;
        static const int32_t kMaxTransferSegments = 1024 * 1024;
        const int32_t dataSize = static_cast<int32_t>(payload.size());
        if (!Poseidon::WireBounds::SegmentInBounds(totSize, totSeg, seg, off, dataSize) ||
            !Poseidon::WireBounds::ValidLength(totSize, kMaxTransferBytes) ||
            !Poseidon::WireBounds::ValidCount(totSeg, kMaxTransferSegments))
        {
            return -1;
        }
        int index = -1;
        for (int i = 0; i < static_cast<int>(files.size()); ++i)
        {
            if (files[i].name == path)
            {
                index = i;
                break;
            }
        }
        if (index < 0)
        {
            static const int64_t kMaxUnfinishedBytes = int64_t(kMaxTransferBytes) + 64 * 1024 * 1024;
            if (UnfinishedBytes("", "") + totSize > kMaxUnfinishedBytes)
                return -1;
            RecFile rf;
            rf.name = path;
            rf.segments.assign(static_cast<size_t>(totSeg), false);
            rf.data.assign(static_cast<size_t>(totSize), 0);
            rf.received = 0;
            files.push_back(std::move(rf));
            index = static_cast<int>(files.size()) - 1;
        }
        RecFile& f = files[index];
        if (seg >= static_cast<int32_t>(f.segments.size()) ||
            !Poseidon::WireBounds::RangeInBounds(off, dataSize, static_cast<int32_t>(f.data.size())))
        {
            return -1;
        }
        int remaining = 0;
        for (bool got : f.segments)
        {
            if (!got)
                ++remaining;
        }
        bool got = f.segments[seg];
        const bool complete = Poseidon::ApplyReceivedNetworkFileTransferSegment(got, dataSize, f.received, remaining);
        f.segments[seg] = got;
        if (!payload.empty())
        {
            memcpy(f.data.data() + off, payload.data(), payload.size());
        }
        if (!complete)
            return 0;
        completed = std::move(f.data);
        files.erase(files.begin() + index);
        return 1;
    }
};

struct VoteEntry
{
    int32_t player = 0;
    std::string value;
};

struct VotingEntry
{
    std::string id;
    float threshold = 0.0f;
    bool selection = false;
    std::vector<VoteEntry> votes;

    void Add(int32_t player, const std::string& val)
    {
        for (auto& v : votes)
        {
            if (v.player == player)
            {
                v.value = val;
                return;
            }
        }
        votes.push_back(VoteEntry{player, val});
    }

    const std::string* GetValue(int* n, int* n2) const
    {
        if (votes.empty())
            return nullptr;
        std::vector<const VoteEntry*> values;
        std::vector<int> counts;
        for (const auto& v : votes)
        {
            int found = -1;
            for (int j = 0; j < static_cast<int>(values.size()); ++j)
            {
                if (values[j]->value == v.value)
                {
                    found = j;
                    break;
                }
            }
            if (found >= 0)
            {
                counts[found]++;
            }
            else
            {
                values.push_back(&v);
                counts.push_back(1);
            }
        }
        const VoteEntry* best = nullptr;
        int maxVotes = 0;
        for (int i = 0; i < static_cast<int>(counts.size()); ++i)
        {
            if (counts[i] > maxVotes)
            {
                maxVotes = counts[i];
                best = values[i];
            }
        }
        if (n)
            *n = maxVotes;
        if (n2)
        {
            int max2 = 0;
            for (int i = 0; i < static_cast<int>(counts.size()); ++i)
            {
                if (counts[i] > max2 && values[i] != best)
                {
                    max2 = counts[i];
                }
            }
            *n2 = max2;
        }
        return best ? &best->value : nullptr;
    }

    bool Check(const std::vector<int32_t>& ids) const
    {
        int sum = 0;
        int n = static_cast<int>(ids.size());
        for (const auto& v : votes)
        {
            for (int32_t id : ids)
            {
                if (id == v.player)
                {
                    sum++;
                    break;
                }
            }
        }
        if (Poseidon::VoteThresholdMet(sum, n, threshold))
            return true;
        if (!selection)
            return false;
        int first = 0, second = 0;
        int rest = n - sum;
        GetValue(&first, &second);
        return Poseidon::VoteSelectionComplete(first, second, rest);
    }
};

void DumpApplied(Oracle::Dump& out, const char* label, bool has, const std::string& id, const std::string& val)
{
    if (has)
    {
        T(out, label, id.data(), id.size());
        T(out, "vval", val.data(), val.size());
    }
    else
    {
        B(out, "vnone", true);
    }
}

constexpr int kPrepareOk = 1;
constexpr int kTransferMission = 2;
constexpr int kLoadIsland = 3;
constexpr int kBriefing = 4;
constexpr int kPlay = 5;
constexpr int kAiPlayer = 1;
constexpr int kNoPlayer = 0;

struct SimplePlayer
{
    int dpid;
    int state;
    bool missionFileValid;
    bool hasRole;
};

int ToIntRound(double x)
{
    double r = std::rint(x);
    if (!std::isfinite(r))
        return 0;
    if (r < static_cast<double>(std::numeric_limits<int>::min()))
        return std::numeric_limits<int>::min();
    if (r > static_cast<double>(std::numeric_limits<int>::max()))
        return std::numeric_limits<int>::max();
    return static_cast<int>(r);
}
} // namespace

ORACLE_OP(rules)
{
    Cursor c{reinterpret_cast<const uint8_t*>(in.data.data()), in.data.size()};
    ReceiverState receiver;
    std::vector<VotingEntry> votings;
    AutoArray<bool> seen;
    AutoArray<bool> requested;

    for (int step = 0; step < 256; ++step)
    {
        uint8_t tag = 0;
        if (!c.U8(tag))
            break;
        switch (tag % 10)
        {
            case 0:
            {
                bool dedicated, voted, hasRole;
                int32_t from, gm, bot, policyN, sum, n, first, second, rest, cur, newP, state, reqState;
                float thr;
                std::string nameRaw, a0Raw, a1Raw;
                if (!c.Bool(dedicated) || !c.Bool(voted) || !c.I32(from) || !c.I32(gm) || !c.I32(bot) ||
                    !c.I32(policyN) || !c.I32(sum) || !c.I32(n) || !c.F32(thr) || !c.I32(first) || !c.I32(second) ||
                    !c.I32(rest) || !c.I32(cur) || !c.I32(newP) || !c.I32(state) || !c.I32(reqState) ||
                    !c.Bool(hasRole) || !c.Bytes(nameRaw) || !c.Bytes(a0Raw) || !c.Bytes(a1Raw))
                    return;
                const std::string name = UntilNul(nameRaw);
                AutoArray<RString> allowed;
                allowed.Add(RString(UntilNul(a0Raw).c_str()));
                allowed.Add(RString(UntilNul(a1Raw).c_str()));
                auto policy = policyN == 1   ? Poseidon::RemoteExecPolicyMode::AllowListed
                              : policyN == 2 ? Poseidon::RemoteExecPolicyMode::AllowAll
                                             : Poseidon::RemoteExecPolicyMode::DenyClient;
                B(out, "auth_login", Poseidon::AdminLoginAllowed(dedicated, gm, voted, kAiPlayer));
                B(out, "auth_gm", Poseidon::CommandFromGameMaster(dedicated, from, gm));
                B(out, "auth_pw", Poseidon::CommandFromPasswordAdmin(dedicated, from, gm, voted));
                B(out, "auth_re_srv", Poseidon::RemoteExecServerAuthorized(from, gm, kAiPlayer));
                B(out, "auth_re_cli",
                  Poseidon::RemoteExecClientAuthorized(from, gm, bot, kAiPlayer, policy, allowed,
                                                       RString(name.c_str())));
                out.Int("auth_rights", Poseidon::ComputeAdminRights(0x0f, from == gm, voted, 1, 2));
                B(out, "auth_adm_bot", Poseidon::CommandFromAdminOrBot(from, gm, bot));
                B(out, "auth_sel", Poseidon::SelectPlayerAuthorized(from, newP, gm, bot));
                B(out, "auth_vote_open", Poseidon::VotingOpen(dedicated, gm, kAiPlayer));
                B(out, "auth_vote_thr", Poseidon::VoteThresholdMet(sum, n, thr));
                B(out, "auth_vote_sel", Poseidon::VoteSelectionComplete(first, second, rest));
                B(out, "auth_swap", Poseidon::RoleSwapAllowed(cur, newP, from, kAiPlayer, kNoPlayer));
                B(out, "auth_self", Poseidon::RoleSelfRefreshAllowed(cur, newP, from));
                B(out, "auth_dup", Poseidon::RoleDuplicateClearRequired(cur, newP));
                B(out, "auth_lock", Poseidon::ShouldLockRole(newP, from, kAiPlayer, kNoPlayer));
                B(out, "auth_catchup",
                  Poseidon::DelayedRoleShouldStartMissionCatchUp(voted, state, reqState, hasRole, kTransferMission,
                                                                 kBriefing));
                B(out, "auth_stale",
                  Poseidon::ShouldIgnoreStaleMissionReadyState(reqState, cur, state, kPrepareOk, kTransferMission,
                                                               kBriefing));
                B(out, "auth_bcast",
                  Poseidon::ShouldBroadcastNetworkMissionState(state, voted, reqState, hasRole, kTransferMission,
                                                               kLoadIsland, kBriefing, kPlay));
                B(out, "auth_accept", Poseidon::ClientShouldAcceptTransferState(state, kLoadIsland));
                B(out, "auth_relay", Poseidon::RelayEligible(newP, state, from, kTransferMission));
                break;
            }
            case 1:
            {
                std::string nickRaw, picRaw, urlRaw, tmpRaw, assetRaw, cacheRaw;
                int32_t pid;
                if (!c.Bytes(nickRaw) || !c.Bytes(picRaw) || !c.Bytes(urlRaw) || !c.Bytes(tmpRaw) || !c.I32(pid) ||
                    !c.Bytes(assetRaw) || !c.Bytes(cacheRaw))
                    return;
                const std::string nick = UntilNul(nickRaw);
                const std::string pic = UntilNul(picRaw);
                const std::string url = UntilNul(urlRaw);
                const std::string tmp = UntilNul(tmpRaw);
                const std::string asset = UntilNul(assetRaw);
                const std::string cache = UntilNul(cacheRaw);
                B(out, "p_comp", Poseidon::IsSafeNetworkAssetPathComponent(asset.c_str()));
                B(out, "p_http", Poseidon::IsNetworkHttpUrl(pic.c_str()));
                T(out, "p_sq_rel", Poseidon::BuildNetworkSquadPictureRelativePath(nick.c_str(), pic.c_str()));
                T(out, "p_sq_tmp", Poseidon::BuildNetworkSquadPictureTmpPath(nick.c_str(), pic.c_str()));
                T(out, "p_sq_url", Poseidon::BuildNetworkSquadPictureDownloadUrl(url.c_str(), pic.c_str()));
                B(out, "p_face", Poseidon::IsNetworkPlayerFaceAssetName(asset.c_str()));
                const RString key = Poseidon::BuildNetworkPlayerStorageKey(pid);
                T(out, "p_key", key);
                T(out, "p_pa_tmp", Poseidon::BuildNetworkPlayerAssetTmpPath(key, asset.c_str()));
                T(out, "p_ps_tmp", Poseidon::BuildNetworkPlayerSoundTmpPath(key, asset.c_str()));
                T(out, "p_srv_dir", Poseidon::BuildNetworkServerPlayerUploadDir(tmp.c_str(), pid));
                T(out, "p_srv_asset",
                  Poseidon::BuildNetworkServerPlayerAssetUploadPath(tmp.c_str(), pid, asset.c_str()));
                T(out, "p_srv_sound",
                  Poseidon::BuildNetworkServerPlayerSoundUploadPath(tmp.c_str(), pid, asset.c_str()));
                B(out, "p_safe_xfer", Poseidon::IsSafeNetworkTransferredAssetPath(asset.c_str()));
                B(out, "p_safe_srv", Poseidon::IsSafeNetworkServerPlayerUploadPath(asset.c_str(), tmp.c_str(), pid));
                T(out, "p_norm_srv", Poseidon::NormalizeNetworkServerPlayerUploadPath(asset.c_str(), tmp.c_str(), pid));
                {
                    const RString prefix = Poseidon::BuildNetworkServerPlayerUploadDir(tmp.c_str(), pid);
                    const RString rel =
                        (prefix.GetLength() > 0 && strnicmp(asset.c_str(), prefix.Data(), prefix.GetLength()) == 0)
                            ? RString(asset.c_str() + prefix.GetLength())
                            : RString(asset.c_str());
                    T(out, "p_rel_up", rel);
                }
                B(out, "p_safe_mis", Poseidon::IsSafeNetworkMissionFileName(asset.c_str()));
                {
                    const RString mBase = Poseidon::IsSafeNetworkMissionFileName(asset.c_str())
                                              ? RString((cache + asset).c_str())
                                              : RString();
                    T(out, "p_m_base", mBase);
                    T(out, "p_m_pbo", mBase.GetLength() > 0 ? mBase + RString(".pbo") : RString());
                    const char* fileName = ::GetFilenameExt(asset.c_str());
                    const char* ext = strrchr(fileName, '.');
                    RString fromXfer;
                    if (ext != nullptr && stricmp(ext, ".pbo") == 0)
                    {
                        const RString stem = RString(fileName).Substring(0, ext - fileName);
                        if (Poseidon::IsSafeNetworkMissionFileName(stem))
                        {
                            fromXfer = RString(cache.c_str()) + stem + RString(".pbo");
                        }
                    }
                    T(out, "p_m_xfer", fromXfer);
                }
                T(out, "p_m_bank", Poseidon::BuildNetworkMissionTransferBankPath(asset.c_str()));
                break;
            }
            case 2:
            {
                std::string pathRaw, payload, userDirRaw;
                int32_t totSize, totSeg, seg, off;
                if (!c.Bytes(pathRaw) || !c.I32(totSize) || !c.I32(totSeg) || !c.I32(seg) || !c.I32(off) ||
                    !c.Bytes(payload) || !c.Bytes(userDirRaw))
                    return;
                const std::string path = UntilNul(pathRaw);
                const std::string userDir = UntilNul(userDirRaw);
                const std::string fullPath =
                    Poseidon::IsSafeNetworkTransferredAssetPath(path.c_str()) ? (userDir + path) : path;
                std::vector<uint8_t> completed;
                const int32_t res = receiver.Receive(fullPath, totSize, totSeg, seg, off, payload, completed);
                if (res == 1)
                {
                    out.Int("rcv_len", static_cast<int64_t>(completed.size()));
                    T(out, "rcv_bytes", completed.data(), completed.size());
                }
                out.Int("rcv_res", res);
                B(out, "rcv_has", receiver.HasSegment(fullPath, seg));
                B(out, "rcv_is", receiver.IsReceiving(fullPath));
                out.Int("rcv_unfin", receiver.UnfinishedBytes("", userDir));
                int32_t progR = 0, progT = 0;
                if (!receiver.files.empty())
                {
                    progR = receiver.files.back().received;
                    progT = static_cast<int32_t>(receiver.files.back().data.size());
                }
                out.Int("rcv_prog_r", progR);
                out.Int("rcv_prog_t", progT);
                break;
            }
            case 3:
            {
                std::string prefixRaw, userDirRaw;
                int32_t totSize;
                int64_t maxCustom;
                bool hasDir;
                if (!c.Bytes(prefixRaw) || !c.Bytes(userDirRaw) || !c.I32(totSize) || !c.I64(maxCustom) ||
                    !c.Bool(hasDir))
                    return;
                const std::string prefix = UntilNul(prefixRaw);
                const std::string userDir = UntilNul(userDirRaw);
                out.Int("unfin_before", receiver.UnfinishedBytes(prefix, userDir));
                const bool isRcv = receiver.IsReceiving(prefix);
                const int64_t unfin = receiver.UnfinishedBytes(prefix, userDir);
                maxCustom = std::clamp<int64_t>(maxCustom, 0, 1000000000);
                const bool allowed = isRcv || !hasDir || (unfin + totSize <= int64_t(64) * maxCustom);
                B(out, "srv_up_ok", allowed);
                receiver.DropUnfinished(prefix, userDir);
                out.Int("unfin_after", receiver.UnfinishedBytes(prefix, userDir));
                break;
            }
            case 4:
            {
                int32_t totSize, totSeg, seg, off, first, cnt;
                uint32_t now, t0, tLast, tReq;
                std::string pathRaw, payload;
                if (!c.I32(totSize) || !c.I32(totSeg) || !c.I32(seg) || !c.I32(off) || !c.I32(first) || !c.I32(cnt) ||
                    !c.U32(now) || !c.U32(t0) || !c.U32(tLast) || !c.U32(tReq) || !c.Bytes(pathRaw) ||
                    !c.Bytes(payload))
                    return;
                const std::string path = UntilNul(pathRaw);
                const int32_t maxSeg = off <= 0 ? 1024 : std::min(off, 4096);
                const int32_t sc = Poseidon::GetNetworkFileTransferSegmentCount(totSize, maxSeg);
                out.Int("seg_cnt", sc);
                if (sc > 0 && seg >= 0 && seg < sc)
                {
                    const int32_t so = seg * maxSeg;
                    const int32_t ss = std::min(maxSeg, totSize - so);
                    out.Int("seg_off", so);
                    out.Int("seg_sz", ss);
                    bool got = false;
                    int rcvB = 0;
                    int rem = 2;
                    const bool done = Poseidon::ApplyReceivedNetworkFileTransferSegment(got, ss, rcvB, rem);
                    B(out, "seg_app_done", done);
                    out.Int("seg_app_b", rcvB);
                    out.Int("seg_app_rem", rem);
                }
                struct SegMsg
                {
                    RString path;
                    int totSize;
                    int totSegments;
                    int curSegment;
                    int offset;
                    AutoArray<char> data;
                } sm{RString(path.c_str()), totSize, totSeg, seg, off, {}};
                sm.data.Resize(static_cast<int>(payload.size()));
                if (!payload.empty())
                {
                    memcpy(sm.data.Data(), payload.data(), payload.size());
                }
                AutoArray<char> enc;
                if (Poseidon::EncodeNetworkMissionBulkRawSegment(sm, enc))
                {
                    T(out, "bulk_enc", enc.Data(), static_cast<size_t>(enc.Size()));
                    Poseidon::NetworkMissionBulkRawPacket dec;
                    if (Poseidon::DecodeNetworkMissionBulkRawPayload(enc.Data(), enc.Size(), dec))
                    {
                        out.Int("bulk_dec_kind", static_cast<int>(dec.kind));
                        out.Int("bulk_dec_tot", dec.totalSize);
                        out.Int("bulk_dec_seg", dec.curSegment);
                        T(out, "bulk_dec_path", dec.transferPath);
                    }
                }
                else
                {
                    B(out, "bulk_enc_none", true);
                }
                AutoArray<char> req;
                if (Poseidon::EncodeNetworkMissionBulkRawRequest(first, cnt, totSize, req))
                {
                    T(out, "bulk_req", req.Data(), static_cast<size_t>(req.Size()));
                }
                out.Int("bulk_delay", Poseidon::GetNetworkMissionBulkRetransmitDelayMs(first, cnt, seg, 4));
                B(out, "bulk_wait", Poseidon::ShouldWaitForNetworkMissionBulkRetransmit(now, t0, tReq, tLast, 150));
                out.Int("bulk_scan",
                        Poseidon::GetNetworkMissionBulkMissingScanLimit(totSeg, seg, now, tLast, 150, 1000));
                out.Int("bulk_lim", Poseidon::GetNetworkMissionBulkRetransmitSegmentLimit(now, tLast, 150));
                const int boundedTot = std::clamp(totSeg, 0, 64);
                out.Int("bulk_marked",
                        Poseidon::MarkNetworkMissionBulkRequestedRange(requested, boundedTot, first, cnt));
                B(out, "bulk_was_req", Poseidon::WasNetworkMissionBulkSegmentRequested(requested, first));
                B(out, "bulk_seen", Poseidon::MarkNetworkMissionBulkSegmentSeen(seen, boundedTot, seg));
                const int scanLimit =
                    Poseidon::GetNetworkMissionBulkMissingScanLimit(seen.Size(), seg, now, tLast, 150, 1000);
                if (scanLimit >= 0)
                {
                    const int limit = Poseidon::GetNetworkMissionBulkRetransmitSegmentLimit(now, tLast, 150);
                    int missFirst = -1, missing = 0;
                    for (int i = 0; i <= scanLimit && i < seen.Size(); ++i)
                    {
                        if (seen[i])
                        {
                            if (missFirst >= 0)
                                break;
                            continue;
                        }
                        if (missFirst < 0)
                            missFirst = i;
                        ++missing;
                        if (missing >= limit)
                            break;
                    }
                    if (missFirst >= 0)
                    {
                        const DWORD delay =
                            Poseidon::GetNetworkMissionBulkRetransmitDelayMs(missFirst, missing, first, cnt);
                        if (!Poseidon::ShouldWaitForNetworkMissionBulkRetransmit(now, t0, tReq, tLast, delay))
                        {
                            out.Int("miss_first", missFirst);
                            out.Int("miss_cnt", missing);
                            out.Int("miss_delay", delay);
                        }
                    }
                }
                const int totalSegs = Poseidon::GetNetworkFileTransferSegmentCount(
                    totSize, Poseidon::NetworkMissionBulkTransferSegmentSize);
                if (totSize < 0 || first < 0 || cnt <= 0 || first >= totalSegs)
                {
                    out.Int("resend_start", 0);
                    out.Int("resend_end", 0);
                }
                else
                {
                    out.Int("resend_start", first);
                    out.Int(
                        "resend_end",
                        std::min(totalSegs, first + std::min(cnt, Poseidon::NetworkMissionBulkRetransmitMaxSegments)));
                }
                break;
            }
            case 5:
            {
                std::string id, val;
                float thr;
                int32_t player;
                bool sel;
                uint8_t idCount;
                if (!c.Bytes(id) || !c.F32(thr) || !c.I32(player) || !c.Bytes(val) || !c.Bool(sel) || !c.U8(idCount))
                    return;
                const int count = std::min(int(idCount), 16);
                std::vector<int32_t> ids;
                for (int i = 0; i < count; ++i)
                {
                    int32_t p = 0;
                    if (!c.I32(p))
                        return;
                    ids.push_back(p);
                }
                int idx = -1;
                for (int i = 0; i < static_cast<int>(votings.size()); ++i)
                {
                    if (votings[i].id == id)
                    {
                        idx = i;
                        break;
                    }
                }
                if (idx < 0)
                {
                    VotingEntry ve;
                    ve.id = id;
                    ve.threshold = thr;
                    ve.selection = sel;
                    votings.push_back(std::move(ve));
                    idx = static_cast<int>(votings.size()) - 1;
                }
                votings[idx].Add(player, val);
                if (votings[idx].Check(ids))
                {
                    VotingEntry copy = votings[idx];
                    votings.erase(votings.begin() + idx);
                    const std::string* best = copy.GetValue(nullptr, nullptr);
                    DumpApplied(out, "vadd", true, copy.id, best ? *best : std::string());
                }
                else
                {
                    DumpApplied(out, "vadd", false, "", "");
                }
                break;
            }
            case 6:
            {
                bool clearOnApply;
                uint8_t idCount;
                if (!c.Bool(clearOnApply) || !c.U8(idCount))
                    return;
                const int count = std::min(int(idCount), 16);
                std::vector<int32_t> ids;
                for (int i = 0; i < count; ++i)
                {
                    int32_t p = 0;
                    if (!c.I32(p))
                        return;
                    ids.push_back(p);
                }
                for (size_t i = 0; i < votings.size();)
                {
                    if (votings[i].Check(ids))
                    {
                        VotingEntry copy = votings[i];
                        votings.erase(votings.begin() + static_cast<ptrdiff_t>(i));
                        const std::string* best = copy.GetValue(nullptr, nullptr);
                        DumpApplied(out, "vchk", true, copy.id, best ? *best : std::string());
                        if (clearOnApply)
                        {
                            votings.clear();
                        }
                    }
                    else
                    {
                        ++i;
                    }
                }
                out.Int("v_rem", static_cast<int64_t>(votings.size()));
                break;
            }
            case 7:
            {
                int32_t fsL, fsH, crc, off, scalar, dpnid, owner;
                std::string e1Raw, e2Raw;
                if (!c.I32(fsL) || !c.I32(fsH) || !c.I32(crc) || !c.I32(off) || !c.I32(scalar) || !c.I32(dpnid) ||
                    !c.I32(owner) || !c.Bytes(e1Raw) || !c.Bytes(e2Raw))
                    return;
                const std::string e1 = UntilNul(e1Raw);
                const std::string e2 = UntilNul(e2Raw);
                const uint64_t fileSize = (uint64_t(uint32_t(fsH)) << 32) | uint32_t(fsL);
                B(out, "m_match", Poseidon::DoesNetworkMissionFileMatchHeader(fileSize, crc, fsL, fsH, crc));
                B(out, "m_mismatch_sz", Poseidon::DoesNetworkMissionFileMatchHeader(fileSize + 1, crc, fsL, fsH, crc));
                B(out, "m_mismatch_crc", Poseidon::DoesNetworkMissionFileMatchHeader(fileSize, crc + 1, fsL, fsH, crc));
                out.Int("m_size", Poseidon::NetworkMissionHeaderTransferSize(fsL, fsH));
                B(out, "m_reset", Poseidon::ShouldResetNetworkMissionTransferBank(off));
                Poseidon::RemoteExecTargetSelector selScalar;
                selScalar.kind = Poseidon::RemoteExecTargetKind::Scalar;
                selScalar.scalar = scalar;
                B(out, "m_re_scalar",
                  Poseidon::RemoteExecTargetSelectorReplaysTo(selScalar, dpnid,
                                                              [owner](const NetworkId&) { return owner; }));
                Poseidon::RemoteExecTargetSelector selObj;
                selObj.kind = Poseidon::RemoteExecTargetKind::Object;
                selObj.id = NetworkId(scalar, 0);
                B(out, "m_re_obj",
                  Poseidon::RemoteExecTargetSelectorReplaysTo(selObj, dpnid,
                                                              [owner](const NetworkId&) { return owner; }));
                Poseidon::RemoteExecTargetSelector selGrp;
                selGrp.kind = Poseidon::RemoteExecTargetKind::Group;
                selGrp.id = NetworkId(scalar, 0);
                B(out, "m_re_grp",
                  Poseidon::RemoteExecTargetSelectorReplaysTo(selGrp, dpnid,
                                                              [owner](const NetworkId&) { return owner; }));
                Poseidon::RemoteExecTargetSelector selArr;
                selArr.kind = Poseidon::RemoteExecTargetKind::Array;
                Poseidon::RemoteExecTargetSelector selSkip;
                selSkip.kind = Poseidon::RemoteExecTargetKind::Scalar;
                selSkip.scalar = 2;
                selArr.items.Add(selSkip);
                selArr.items.Add(selGrp);
                B(out, "m_re_arr",
                  Poseidon::RemoteExecTargetSelectorReplaysTo(selArr, dpnid,
                                                              [owner](const NetworkId&) { return owner; }));
                T(out, "m_brief", Poseidon::BuildNetworkMissionBriefingErrorMessage(e1.c_str(), e2.c_str()));
                FindArrayRStringCI missing;
                missing.Add(RString(e2.c_str()));
                T(out, "m_miss", Poseidon::BuildNetworkMissionMissingAddonMessage(e1.c_str(), missing));
                const SimplePlayer players[3] = {
                    {1, 2, false, true},
                    {2, 3, true, true},
                    {3, 1, false, false},
                };
                int recN = 0;
                Poseidon::CollectNetworkMissionFileRecipients(
                    3, [&players](int i) -> const SimplePlayer& { return players[i]; }, 1, 2, [&recN](int) { ++recN; });
                out.Int("m_rec_n", recN);
                int tracked = 0;
                const bool allOk = Poseidon::AreTrackedNetworkMissionFilesValid(
                    3, [&players](int i) -> const SimplePlayer& { return players[i]; }, 1, 2,
                    [&players](int dpid)
                    {
                        for (const auto& p : players)
                            if (p.dpid == dpid)
                                return p.hasRole;
                        return false;
                    },
                    tracked);
                B(out, "m_trk_ok", allOk);
                out.Int("m_trk_n", tracked);
                break;
            }
            case 8:
            {
                bool isBot, ded, hasInfo;
                int32_t nPlayers, mq, bq, mg, bg, lat, thr;
                float dur;
                if (!c.Bool(isBot) || !c.Bool(ded) || !c.I32(nPlayers) || !c.I32(mq) || !c.I32(bq) || !c.I32(mg) ||
                    !c.I32(bg) || !c.Bool(hasInfo) || !c.I32(lat) || !c.I32(thr) || !c.F32(dur))
                    return;
                nPlayers = std::clamp(nPlayers, 0, 128);
                dur = std::isfinite(dur) ? std::clamp(dur, 0.0f, 1000.0f) : 16.0f;
                int sm = 0, sb = 0;
                if (isBot)
                {
                    sm = INT_MAX;
                    sb = INT_MAX;
                }
                else
                {
                    int nMsg = mq, nBytes = bq;
                    if (mg > 0)
                    {
                        nMsg += mg;
                        nBytes += bg;
                    }
                    sm = ded ? 256 : 128;
                    int minBw = ded ? 262144 : 131072;
                    int bw = 1024;
                    if (hasInfo)
                    {
                        bw += thr;
                        bw += thr >> 2;
                    }
                    if (nPlayers > 0)
                    {
                        bw = std::clamp(bw, minBw / (8 * nPlayers), 10485760 / 8);
                    }
                    sb = ToIntRound(0.001 * dur * bw) - nBytes;
                    sm -= nMsg;
                }
                out.Int("bw_srv_m", sm);
                out.Int("bw_srv_b", sb);
                int cm = 0, cb = 0;
                bool poor = false;
                if (isBot)
                {
                    cm = INT_MAX;
                    cb = INT_MAX;
                }
                else
                {
                    cm = 128;
                    cb = 1024;
                    if (hasInfo)
                    {
                        cb += thr;
                        cb += thr >> 2;
                        if (lat >= 500)
                            poor = true;
                    }
                    if (nPlayers > 0)
                    {
                        cb = std::clamp(cb, 131072 / 8, 10485760 / 8);
                    }
                }
                out.Int("bw_cli_m", cm);
                out.Int("bw_cli_b", cb);
                B(out, "bw_cli_poor", poor);
                break;
            }
            default:
            {
                int32_t t = 0;
                if (!c.I32(t))
                    return;
                NetworkMessageType mapped = NMTN;
                switch (t)
                {
                    case 1:
                        mapped = NMTPlayer;
                        break;
                    case 2:
                        mapped = NMTLogout;
                        break;
                    case 3:
                        mapped = NMTSquad;
                        break;
                    case 4:
                        mapped = NMTIntegrityQuestion;
                        break;
                    case 5:
                        mapped = NMTPlayerState;
                        break;
                    case 6:
                        mapped = NMTChangeOwner;
                        break;
                    default:
                        mapped = (t >= 0 && t < 20) ? NMTLogin : NMTN;
                        break;
                }
                const auto* desc = Poseidon::LookupMsgDescriptor(mapped);
                out.Int("disp", desc ? static_cast<int>(desc->auth) : -1);
                break;
            }
        }
    }
}
