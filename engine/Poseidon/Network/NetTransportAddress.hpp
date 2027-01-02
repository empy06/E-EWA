#pragma once

#include <Poseidon/Network/Legacy/netpch.hpp>
#include <Poseidon/Foundation/Common/Global.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

inline void DecodeNetTransportUrlAddress(RString address, RString& ip, int& port)
{
#if POSEIDON_USE_RUST
    const char* raw = (const char*)address;
    const size_t cap = static_cast<size_t>(address.GetLength()) + 1;
    char ipBuf[512];
    int32_t decodedPort = port;
    if (cap <= sizeof(ipBuf))
    {
        poseidon_net_world_decode_url_address(raw, port, ipBuf, sizeof(ipBuf), &decodedPort);
        ip = ipBuf;
        port = decodedPort;
        return;
    }
    const size_t fullLen = poseidon_net_world_decode_url_address(raw, port, nullptr, 0, &decodedPort);
    ip = address.Substring(0, static_cast<int>(fullLen));
    port = decodedPort;
#else
    const char* ptr = strrchr(address, ':');
    if (!ptr)
    {
        ip = address;
        return;
    }
    ip = address.Substring(0, ptr - address);
    port = atoi(ptr + 1);
#endif
}

template <class ResolveHostFn>
bool TryResolveNetTransportClientAddress(RString address, int& port, struct sockaddr_in& distant,
                                         ResolveHostFn&& resolveHost)
{
    if (address.GetLength() == 0)
    {
        char buf[64];
#if POSEIDON_USE_RUST
        poseidon_net_world_format_default_loopback_address(port, buf, sizeof(buf));
#else
        snprintf(buf, sizeof(buf), "127.0.0.1:%d", port);
#endif
        address = buf;
    }

    RString ip;
    DecodeNetTransportUrlAddress(address, ip, port);
    return resolveHost(distant, (const char*)ip, port);
}

inline void ApplyNetTransportClientHandshakeSuccess(NetChannel* channel, bool acknowledged, int* port)
{
    if (!acknowledged || !channel)
    {
        return;
    }

    channel->checkConnectivity(0);
    if (port)
    {
        struct sockaddr_in distant
        {
        };
        channel->getDistantAddress(distant);
        *port = ntohs(distant.sin_port);
    }
}

} // namespace Poseidon
