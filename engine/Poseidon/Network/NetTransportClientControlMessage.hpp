#pragma once

#include <Poseidon/Network/NetTransportClientHandshake.hpp>
#include <Poseidon/Network/NetTransportTermination.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

inline bool TryHandleNetTransportClientControlMessage(unsigned32 magic, const void* data, size_t length, int& ackPlayer,
                                                      int& playerNo, bool& sessionTerminated,
                                                      NetTerminationReason& whySessionTerminated)
{
#if POSEIDON_USE_RUST
    int32_t why = static_cast<int32_t>(whySessionTerminated);
    const bool handled =
        prs_net_try_handle_client_control_message(static_cast<uint32_t>(magic), static_cast<const uint8_t*>(data),
                                                  length, &ackPlayer, &playerNo, &sessionTerminated, &why);
    whySessionTerminated = static_cast<NetTerminationReason>(why);
    return handled;
#else
    switch (magic)
    {
        case MAGIC_ACK_PLAYER:
            if (length != sizeof(AckPlayerPacket))
            {
                return false;
            }
            return TryApplyNetTransportAckPlayer(*static_cast<const AckPlayerPacket*>(data), ackPlayer, playerNo);

        case MAGIC_TERMINATE_SESSION:
            ApplyNetTransportTermination(sessionTerminated, whySessionTerminated,
                                         ParseNetTransportTerminateReason(data, length));
            return true;

        default:
            return false;
    }
#endif
}

} // namespace Poseidon
