#pragma once

#include <Poseidon/Network/NetTransport.hpp>
#include <Poseidon/Network/NetTransportSessionPolicy.hpp>
#include <Poseidon/Network/Legacy/NetApi.hpp>
#include <Poseidon/Foundation/platform.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

struct NetTransportCreatePlayerAllocationResult
{
    int player = 0;
    ConnectResult result = CROK;
};

template <class UserMapT>
NetTransportCreatePlayerAllocationResult FindNetTransportCreatePlayerSlot(UserMapT& users, int maxPlayers, int uniqueID,
                                                                          int uniqueToTry)
{
    RefD<NetChannel> channel;
    int player = uniqueID;
#if POSEIDON_USE_RUST
    const int playerEnd = prs_net_transport_create_player_slot_end(player, uniqueToTry);
    while (player != playerEnd && users.get(player, channel))
    {
        ++player;
    }

    return {
        .player = player,
        .result = static_cast<ConnectResult>(
            prs_net_transport_evaluate_create_player_slot(player, playerEnd, maxPlayers, users.card())),
    };
#else
    const int playerEnd = player + uniqueToTry;
    while (player != playerEnd && users.get(player, channel))
    {
        ++player;
    }

    if (player == playerEnd || IsNetTransportSessionFull(maxPlayers, users.card()))
    {
        return {
            .player = player,
            .result = CRSessionFull,
        };
    }

    return {
        .player = player,
        .result = CROK,
    };
#endif
}

} // namespace Poseidon
