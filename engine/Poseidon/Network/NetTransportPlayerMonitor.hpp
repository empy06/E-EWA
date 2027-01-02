#pragma once

#include <Poseidon/Network/NetTransportUserIteration.hpp>
#include <Poseidon/Foundation/platform.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif
#include <utility>
using Poseidon::Foundation::IteratorState;

namespace Poseidon
{

inline bool ShouldNetTransportDestroyDroppedPlayer(int player, int botId, bool dropped)
{
#if POSEIDON_USE_RUST
    return prs_net_transport_should_destroy_dropped_player(player, botId, dropped);
#else
    return player != botId && dropped;
#endif
}

template <class UserMapT, class Callback>
void ForEachNetTransportNonBotPlayer(UserMapT& users, int botId, Callback&& callback)
{
    ForEachNetTransportUserPlayerChannel(users,
                                         [botId, &callback](int player, NetChannel* channel)
                                         {
                                             if (player != botId)
                                             {
                                                 callback(player, channel);
                                             }
                                         });
}

} // namespace Poseidon
