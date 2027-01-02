#include <Poseidon/Network/NetTransportSessionPolicy.hpp>
#include <stdio.h>
#include <string.h>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

bool IsNetTransportSessionFull(int maxPlayers, unsigned userCount)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_is_session_full(maxPlayers, userCount);
#else
    return maxPlayers > 0 && userCount + 2 > static_cast<unsigned>(maxPlayers);
#endif
}

std::string BuildNetTransportSessionName(const char* sessionNameInit, const char* sessionNameFormat,
                                         const char* playerName, const char* hostname)
{
    char buffer[512];
#if POSEIDON_USE_RUST
    if (hostname != nullptr && hostname[0] != 0 && playerName != nullptr && playerName[0] != 0)
    {
        snprintf(buffer, sizeof(buffer), sessionNameFormat != nullptr ? sessionNameFormat : "%s", playerName, hostname);
    }
    else
    {
        poseidon_net_world_build_session_name_fallback(sessionNameInit, hostname, buffer, sizeof(buffer));
    }
#else
    if (hostname != nullptr && hostname[0] != 0)
    {
        if (playerName != nullptr && playerName[0] != 0)
        {
            snprintf(buffer, sizeof(buffer), sessionNameFormat != nullptr ? sessionNameFormat : "%s", playerName,
                     hostname);
        }
        else
        {
            strncpy(buffer, hostname, sizeof(buffer));
            buffer[sizeof(buffer) - 1] = 0;
        }
    }
    else
    {
        strncpy(buffer, sessionNameInit != nullptr ? sessionNameInit : "", sizeof(buffer));
        buffer[sizeof(buffer) - 1] = 0;
    }
#endif

    return buffer;
}

} // namespace Poseidon
