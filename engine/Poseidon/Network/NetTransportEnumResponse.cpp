#include <Poseidon/Network/NetTransportEnumResponse.hpp>
#include <string.h>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

SessionPacket BuildNetTransportEnumResponse(const SessionPacket& session, unsigned32 magic, MsgSerial request,
                                            int32 numPlayers)
{
#if POSEIDON_USE_RUST
    static_assert(sizeof(SessionPacket) == 434, "SessionPacket layout mismatch");
    SessionPacket response{};
    poseidon_net_world_build_enum_response(reinterpret_cast<const uint8_t*>(&session), magic, request, numPlayers,
                                           reinterpret_cast<uint8_t*>(&response));
    return response;
#else
    SessionPacket response = session;
    response.magic = magic;
    response.request = request;
    response.numPlayers = numPlayers;
    return response;
#endif
}

bool IsNetTransportEnumResponseSize(size_t length)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_is_enum_response_size(length);
#else
    return length == SESSION_PACKET_2 || length == SESSION_PACKET_3 || length == SESSION_PACKET_4;
#endif
}

bool TryParseNetTransportEnumResponse(const void* data, size_t length, NetTransportEnumResponseData& response)
{
#if POSEIDON_USE_RUST
    static_assert(sizeof(SessionPacket) == 434, "SessionPacket layout mismatch");
    return poseidon_net_world_try_parse_enum_response(static_cast<const uint8_t*>(data), length,
                                                      reinterpret_cast<uint8_t*>(&response.packet), response.mod,
                                                      response.versionTag, &response.equalModRequired);
#else
    if (!IsNetTransportEnumResponseSize(length) || data == nullptr)
    {
        return false;
    }

    Zero(response.packet);
    memset(response.mod, 0, sizeof(response.mod));
    memset(response.versionTag, 0, sizeof(response.versionTag));
    response.equalModRequired = false;

    memcpy(&response.packet, data, length);
    if (length >= SESSION_PACKET_3)
    {
        strncpy(response.mod, response.packet.mod, sizeof(response.mod));
        response.mod[sizeof(response.mod) - 1] = 0;
        response.equalModRequired = (response.packet.equalModRequired & 1) != 0;
    }
    if (length >= SESSION_PACKET_4)
    {
        strncpy(response.versionTag, response.packet.versionTag, sizeof(response.versionTag));
        response.versionTag[sizeof(response.versionTag) - 1] = 0;
    }
    return true;
#endif
}

unsigned ComputeNetTransportEnumPingMs(unsigned64 receiveTime, unsigned64 requestTime)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_compute_enum_ping_ms(receiveTime, requestTime);
#else
    return requestTime != 0 ? static_cast<unsigned>((receiveTime - requestTime) / 1000) : 0;
#endif
}

} // namespace Poseidon
