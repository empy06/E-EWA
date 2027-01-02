#pragma once

#include <cstring>

#include <Poseidon/Foundation/platform.hpp>
#include <Poseidon/Network/NetTransport.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

template <class SessionPacketT, class CreatePlayerPacketT>
bool IsNetTransportCreatePlayerVersionOrModMismatchPolicy(const SessionPacketT& session,
                                                          const CreatePlayerPacketT& request)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_is_version_or_mod_mismatch(
        session.requiredVersion, session.actualVersion, session.equalModRequired, session.mod, session.versionTag,
        request.requiredVersion, request.actualVersion, request.mod, request.versionTag);
#else
    return request.actualVersion < session.requiredVersion || session.actualVersion < request.requiredVersion ||
           ((session.equalModRequired & 1) != 0 && stricmp(session.mod, request.mod) != 0) ||
           stricmp(session.versionTag, request.versionTag) != 0;
#endif
}

template <class SessionPacketT, class CreatePlayerPacketT>
ConnectResult EvaluateNetTransportCreatePlayerRequest(const SessionPacketT& session, const char* serverPassword,
                                                      const CreatePlayerPacketT& request)
{
#if POSEIDON_USE_RUST
    return static_cast<ConnectResult>(poseidon_net_world_evaluate_create_player(
        session.requiredVersion, session.actualVersion, session.equalModRequired, session.mod, session.versionTag,
        serverPassword, request.requiredVersion, request.actualVersion, request.mod, request.versionTag,
        request.password, sizeof(request.password)));
#else
    if (IsNetTransportCreatePlayerVersionOrModMismatchPolicy(session, request))
    {
        return CRVersion;
    }

    if (std::strncmp(request.password, serverPassword != nullptr ? serverPassword : "", sizeof(request.password)) != 0)
    {
        return CRPassword;
    }

    return CROK;
#endif
}

} // namespace Poseidon
