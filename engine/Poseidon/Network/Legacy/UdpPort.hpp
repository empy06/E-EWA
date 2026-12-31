#pragma once

#if POSEIDON_USE_RUST

#include <Poseidon/Foundation/Containers/Bitmask.hpp>
#include <Poseidon/Foundation/Threads/PoCritical.hpp>
#include <Poseidon/Foundation/Threads/PoThread.hpp>
#include <Poseidon/Network/Legacy/PeerFactory.hpp>
#include <PoseidonRs/NetChannel.h>

#include <memory>

namespace Poseidon::Rust
{
// What poseidon_net::channel needs from C++: the socket and the two threads of a peer, as
// PeerChannelFactoryUDP and NetPeerUDP make them.
class UdpPort
{
  public:
    // Takes the first of the ports that is free. Null if there is none.
    static std::unique_ptr<UdpPort> Open(Foundation::BitMask& ports);
    ~UdpPort();
    UdpPort(const UdpPort&) = delete;
    UdpPort& operator=(const UdpPort&) = delete;

    uint16_t Port() const { return _port; }
    // For Rust. Good as long as this exists.
    prs_net_udp Calls();

  private:
    UdpPort() = default;
    static bool Receive(void* port, uint8_t* buffer, size_t capacity, size_t* size, prs_net_address* from);
    static bool Send(void* port, prs_net_address to, const uint8_t* packet, size_t size);
    static void Start(void* port, void (*listen)(void*), void (*sendAll)(void*), void* peer);
    static void Finish(void* port);
    static THREAD_PROC_RETURN THREAD_PROC_MODE Listen(void* port);
    static THREAD_PROC_RETURN THREAD_PROC_MODE SendAll(void* port);
#ifdef _WIN32
    void Reconnect();
#endif

    // Windows wants to be told before its sockets are used.
    Foundation::Ref<PeerChannelFactoryUDP> _startup = new PeerChannelFactoryUDP;
    Foundation::PoCriticalSection _lock; // for the socket
    Foundation::SOCKET _socket = INVALID_SOCKET;
    uint16_t _port = 0;

    void (*_listen)(void*) = nullptr;
    void (*_sendAll)(void*) = nullptr;
    void* _peer = nullptr;
    Foundation::ThreadId _listener{};
    Foundation::ThreadId _sender{};
    bool _hasListener = false;
    bool _hasSender = false;
};
} // namespace Poseidon::Rust

#endif
