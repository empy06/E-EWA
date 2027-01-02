#include <Poseidon/Network/NetTransportEnumRequest.hpp>
#include <stddef.h>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#include <string.h>
#endif

namespace Poseidon
{

bool NetTransportNeedsEnumRequest(const NetTransportSessionCatalog& sessions, unsigned32 ip, unsigned16 port,
                                  unsigned32 now)
{
    return !sessions.HasRecentPortCandidate(ip, port, NetTransportEnumPortInterval, NetTransportEnumPortsToTry, now,
                                            NetTransportMinEnumRetryMs);
}

NetTransportEnumPortList BuildNetTransportEnumPortList(unsigned16 firstPort)
{
    NetTransportEnumPortList ports{};
#if POSEIDON_USE_RUST
    poseidon_net_world_build_enum_port_list(firstPort, ports.data(), ports.size());
#else
    for (int i = 0; i < NetTransportEnumPortsToTry; ++i)
    {
        ports[static_cast<size_t>(i)] = firstPort + i * NetTransportEnumPortInterval;
    }
#endif
    return ports;
}

EnumPacket BuildNetTransportEnumRequest(int32 magicApp)
{
    EnumPacket request{};
#if POSEIDON_USE_RUST
    uint8_t bytes[sizeof(EnumPacket)];
    static_assert(sizeof(EnumPacket) == 8, "EnumPacket layout mismatch");
    poseidon_net_world_build_enum_request(magicApp, bytes);
    memcpy(&request, bytes, sizeof(bytes));
#else
    request.magic = MAGIC_ENUM_REQUEST;
    request.magicApplication = magicApp;
#endif
    return request;
}

} // namespace Poseidon
