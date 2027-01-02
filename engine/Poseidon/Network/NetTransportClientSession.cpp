#include <Poseidon/Network/NetTransportClientSession.hpp>

#include <Poseidon/Network/Legacy/netpch.hpp>
#include <Poseidon/Network/NetTransportMessageAge.hpp>
#include <Poseidon/Network/NetTransportTermination.hpp>
#include <Poseidon/Foundation/Common/Global.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

DestroyPlayerPacket BuildNetTransportDestroyPlayerPacket()
{
    DestroyPlayerPacket packet{};
    packet.magic = MAGIC_DESTROY_PLAYER;
    return packet;
}

void ResetNetTransportClientTerminationState(bool& sessionTerminated, NetTerminationReason& whySessionTerminated)
{
    sessionTerminated = false;
    whySessionTerminated = NTROther;
}

float ReadNetTransportClientLastMsgAge(unsigned64 now, const NetChannel* channel)
{
    if (channel == nullptr)
    {
        return 1.0f;
    }

    return ComputeNetTransportMessageAge(now, channel->getLastMessageArrival(), "NetClient::GetLastMsgAge",
                                         "NetClient::GetLastMsgAge");
}

float ReadNetTransportClientLastMsgAgeReported(unsigned64 now, unsigned64 lastMsgReported)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_read_client_last_msg_age_reported(now, lastMsgReported);
#else
    return 1.e-6f * static_cast<float>(now - lastMsgReported);
#endif
}

void RecordNetTransportClientLastMsgAgeReported(unsigned64 now, unsigned64& lastMsgReported)
{
    lastMsgReported = now;
}

bool UpdateNetTransportClientDroppedState(bool amIBot, bool channelDropped, bool& sessionTerminated,
                                          NetTerminationReason& whySessionTerminated)
{
#if POSEIDON_USE_RUST
    int32_t why = static_cast<int32_t>(whySessionTerminated);
    const bool result = poseidon_net_world_update_client_dropped_state(amIBot, channelDropped, &sessionTerminated, &why,
                                                                       static_cast<int32_t>(NTRTimeout));
    whySessionTerminated = static_cast<NetTerminationReason>(why);
    return result;
#else
    if (!amIBot && channelDropped)
    {
        ApplyNetTransportTermination(sessionTerminated, whySessionTerminated, NTRTimeout);
    }
    return sessionTerminated;
#endif
}

bool ReadNetTransportClientSessionTerminated(bool hasChannel, bool amIBot, bool channelDropped, bool& sessionTerminated,
                                             NetTerminationReason& whySessionTerminated)
{
#if POSEIDON_USE_RUST
    int32_t why = static_cast<int32_t>(whySessionTerminated);
    const bool result = poseidon_net_world_read_client_session_terminated(
        hasChannel, amIBot, channelDropped, &sessionTerminated, &why, static_cast<int32_t>(NTRTimeout));
    whySessionTerminated = static_cast<NetTerminationReason>(why);
    return result;
#else
    if (!hasChannel)
    {
        return true;
    }

    return UpdateNetTransportClientDroppedState(amIBot, channelDropped, sessionTerminated, whySessionTerminated);
#endif
}

} // namespace Poseidon
