#include <Poseidon/Network/NetTransportSessionPacketState.hpp>
#include <string.h>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

void ResetNetTransportSessionPacket(SessionPacket& session)
{
#if POSEIDON_USE_RUST
    poseidon_net_world_reset_session_packet(&session.actualVersion, &session.requiredVersion, &session.gameState,
                                            &session.maxPlayers, &session.numPlayers, &session.password, &session.port,
                                            &session.equalModRequired, session.name, sizeof(session.name),
                                            session.mission, sizeof(session.mission), session.mod, sizeof(session.mod),
                                            session.versionTag, sizeof(session.versionTag));
#else
    session.actualVersion = 0;
    session.requiredVersion = 0;
    session.gameState = 0;
    session.maxPlayers = 0;
    session.numPlayers = 0;
    session.password = false;
    session.port = 0;
    session.name[0] = 0;
    session.mission[0] = 0;
    session.mod[0] = 0;
    session.versionTag[0] = 0;
    session.equalModRequired = 0;
#endif
}

void InitializeNetTransportSessionPacket(SessionPacket& session, const MPVersionInfo& versionInfo,
                                         bool equalModRequired, int maxPlayers, bool passwordProtected,
                                         unsigned16 sessionPort, const char* sessionName)
{
#if POSEIDON_USE_RUST
    poseidon_net_world_init_session_packet(
        &session.actualVersion, &session.requiredVersion, &session.gameState, &session.maxPlayers, &session.numPlayers,
        &session.password, &session.port, &session.equalModRequired, session.name, sizeof(session.name),
        session.mission, sizeof(session.mission), session.mod, sizeof(session.mod), session.versionTag,
        sizeof(session.versionTag), versionInfo.versionActual, versionInfo.versionRequired, equalModRequired,
        maxPlayers, passwordProtected, sessionPort, sessionName, versionInfo.mod, versionInfo.versionTag);
#else
    session.actualVersion = versionInfo.versionActual;
    session.requiredVersion = versionInfo.versionRequired;
    session.equalModRequired = equalModRequired ? 1 : 0;
    session.maxPlayers = maxPlayers;
    session.numPlayers = 0;
    session.password = passwordProtected;
    session.port = sessionPort;
    strncpy(session.name, sessionName != nullptr ? sessionName : "", sizeof(session.name));
    session.name[sizeof(session.name) - 1] = 0;
    strncpy(session.mod, versionInfo.mod, sizeof(session.mod));
    session.mod[sizeof(session.mod) - 1] = 0;
    strncpy(session.versionTag, versionInfo.versionTag, sizeof(session.versionTag));
    session.versionTag[sizeof(session.versionTag) - 1] = 0;
    session.mission[0] = 0;
    session.gameState = 0;
#endif
}

void UpdateNetTransportSessionPacketDescription(SessionPacket& session, int state, const char* mission)
{
#if POSEIDON_USE_RUST
    poseidon_net_world_update_session_description(&session.gameState, session.mission, LEN_MISSION_NAME, state,
                                                  mission);
#else
    session.gameState = state;
    strncpy(session.mission, mission != nullptr ? mission : "", LEN_MISSION_NAME);
    session.mission[LEN_MISSION_NAME - 1] = 0;
#endif
}

void ApplyNetTransportSessionPlayerDelta(SessionPacket& session, int delta)
{
#if POSEIDON_USE_RUST
    poseidon_net_world_apply_session_player_delta(&session.numPlayers, delta);
#else
    session.numPlayers += delta;
    if (session.numPlayers < 0)
    {
        session.numPlayers = 0;
    }
#endif
}

} // namespace Poseidon
