#pragma once

#include <Poseidon/Network/NetTransport.hpp>
#include <Poseidon/Network/NetTransportPlayerHandshake.hpp>
#include <Poseidon/Network/Legacy/NetMessage.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

struct NetTransportPlayerAckResponseSetup
{
    AckPlayerPacket packet{};
    unsigned16 flags = MSG_MAGIC_FLAG;
    bool setDistant = false;
    struct sockaddr_in distant
    {
    };
    bool checkConnectivity = false;
};

inline NetTransportPlayerAckResponseSetup BuildNetTransportPlayerAckResponseSetup(ConnectResult result, int32 playerNo,
                                                                                  const struct sockaddr_in& distant,
                                                                                  bool success)
{
#if POSEIDON_USE_RUST
    const PoseidonNetPlayerAckResponseMeta meta =
        prs_net_build_player_ack_response_meta(success, MSG_MAGIC_FLAG, MSG_VIM_FLAG, MSG_FROM_BCAST_FLAG);
    return {
        .packet = BuildAckPlayerPacket(result, playerNo),
        .flags = meta.flags,
        .setDistant = meta.set_distant,
        .distant = distant,
        .checkConnectivity = meta.check_connectivity,
    };
#else
    return {
        .packet = BuildAckPlayerPacket(result, playerNo),
        .flags = (unsigned16)(MSG_MAGIC_FLAG | (success ? MSG_VIM_FLAG : MSG_FROM_BCAST_FLAG)),
        .setDistant = !success,
        .distant = distant,
        .checkConnectivity = success,
    };
#endif
}

inline void PrepareNetTransportPlayerAckResponse(NetMessage& message, const NetTransportPlayerAckResponseSetup& setup)
{
    if (setup.setDistant)
    {
        struct sockaddr_in distant = setup.distant;
        message.setDistant(distant);
    }

    message.setFlags(MSG_ALL_FLAGS, setup.flags);
    message.setData((unsigned8*)&setup.packet, sizeof(setup.packet));
}

} // namespace Poseidon
