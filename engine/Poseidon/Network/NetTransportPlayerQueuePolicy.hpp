#pragma once

#include <Poseidon/Network/NetTransport.hpp>
#include <Poseidon/Network/NetTransportPlayerQueue.hpp>
#include <Poseidon/Foundation/Common/Global.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

template <class Allocator>
int FindNetTransportPendingCreatePlayer(const AutoArray<CreatePlayerInfo, Allocator>& createPlayers, int player)
{
#if POSEIDON_USE_RUST
    const int n = createPlayers.Size();
    if (n <= 0)
    {
        return -1;
    }
    int32_t stackIds[64];
    int32_t* ids = stackIds;
    AutoArray<int32_t> heapIds;
    if (n > 64)
    {
        heapIds.Resize(n);
        ids = heapIds.Data();
    }
    for (int index = 0; index < n; ++index)
    {
        ids[index] = createPlayers[index].player;
    }
    return poseidon_net_world_find_pending_create_player(ids, static_cast<size_t>(n), player);
#else
    for (int index = 0; index < createPlayers.Size(); ++index)
    {
        if (createPlayers[index].player == player)
        {
            return index;
        }
    }
    return -1;
#endif
}

template <class Allocator>
bool CancelNetTransportPendingCreatePlayer(AutoArray<CreatePlayerInfo, Allocator>& createPlayers, int player)
{
    const int index = FindNetTransportPendingCreatePlayer(createPlayers, player);
    if (index < 0)
    {
        return false;
    }

    createPlayers.Delete(index);
    return true;
}

template <class Allocator>
DeletePlayerInfo& AppendNetTransportDeletePlayer(AutoArray<DeletePlayerInfo, Allocator>& deletePlayers, int player)
{
    const int index = deletePlayers.Add();
    deletePlayers[index] = BuildNetTransportDeletePlayerInfo(player);
    return deletePlayers[index];
}

} // namespace Poseidon
