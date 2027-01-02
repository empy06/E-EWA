#include <Poseidon/Network/NetTransportTermination.hpp>
#include <Poseidon/Foundation/Common/Global.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#include <string.h>
#endif

namespace Poseidon
{

TerminateSessionPacket BuildNetTransportTerminateSessionPacket(NetTerminationReason reason)
{
    TerminateSessionPacket packet{};
#if POSEIDON_USE_RUST
    uint8_t bytes[8];
    poseidon_net_world_build_terminate_packet(static_cast<uint32_t>(reason), bytes);
    memcpy(&packet, bytes, sizeof(bytes));
#else
    packet.magic = MAGIC_TERMINATE_SESSION;
    packet.reason = static_cast<unsigned32>(reason);
#endif
    return packet;
}

NetTerminationReason ParseNetTransportTerminateReason(const void* data, size_t length)
{
#if POSEIDON_USE_RUST
    return static_cast<NetTerminationReason>(
        poseidon_net_world_parse_terminate_reason(static_cast<const uint8_t*>(data), length));
#else
    if (data == nullptr || length < sizeof(TerminateSessionPacket))
    {
        return NTROther;
    }

    const auto* packet = static_cast<const TerminateSessionPacket*>(data);
    return static_cast<NetTerminationReason>(packet->reason);
#endif
}

void ApplyNetTransportTermination(bool& sessionTerminated, NetTerminationReason& whySessionTerminated,
                                  NetTerminationReason reason)
{
    sessionTerminated = true;
    whySessionTerminated = reason;
}

} // namespace Poseidon
