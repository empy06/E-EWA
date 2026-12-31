#include <Poseidon/Network/Legacy/netpch.hpp>

#if POSEIDON_USE_RUST

#include <Poseidon/Network/Legacy/UdpPort.hpp>
#include <Poseidon/Network/NetworkConfig.hpp>

#include <string.h>

namespace Poseidon::Rust
{
static_assert(sizeof(NetworkParams) == 49 * 4); // as in Ffi/src/net/channel.rs

namespace
{
bool Prepare(Foundation::SOCKET socket)
{
    int on = 1;
    if (setsockopt(socket, SOL_SOCKET, SO_BROADCAST, reinterpret_cast<char*>(&on), sizeof(on)) == SOCKET_ERROR)
    {
        return false;
    }
    NetworkParams params;
    prs_net_params(&params);
    int size = static_cast<int>(params.rcvBufSize);
    setsockopt(socket, SOL_SOCKET, SO_RCVBUF, reinterpret_cast<char*>(&size), sizeof(size));
    return true;
}

// Whether the address in the settings makes sense.
bool GetLocal(sockaddr_in& local)
{
    memset(&local, 0, sizeof(local));
    local.sin_family = AF_INET;
    local.sin_addr.s_addr = INADDR_ANY;
    const RString address = GetNetworkBindAddress();
    if (address.GetLength() > 0 && strcmp(address, "0.0.0.0") != 0)
    {
        local.sin_addr.s_addr = inet_addr(address);
    }
    return local.sin_addr.s_addr != INADDR_NONE;
}

bool Bind(Foundation::SOCKET socket, const sockaddr_in& local)
{
    return bind(socket, reinterpret_cast<const sockaddr*>(&local), sizeof(local)) != SOCKET_ERROR;
}

// Takes the error from the socket, so that it is not reported again.
void ForgetError(Foundation::SOCKET socket)
{
    int error = 0;
    socklen_t length = sizeof(error);
    getsockopt(socket, SOL_SOCKET, SO_ERROR, reinterpret_cast<char*>(&error), &length);
#ifdef _WIN32
    WSASetLastError(0);
#endif
}
} // namespace

std::unique_ptr<UdpPort> UdpPort::Open(Foundation::BitMask& ports)
{
    int port = ports.getFirst();
    sockaddr_in local;
    if (port == Foundation::BitMask::END)
    {
        return nullptr;
    }
    std::unique_ptr<UdpPort> result(new UdpPort);
    result->_socket = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    if (result->_socket == INVALID_SOCKET || !Prepare(result->_socket) || !GetLocal(local))
    {
        return nullptr;
    }
    for (;; port = ports.getNext(port))
    {
        if (port == Foundation::BitMask::END)
        {
            return nullptr;
        }
        local.sin_port = htons(static_cast<uint16_t>(port));
        if (Bind(result->_socket, local))
        {
            break;
        }
    }
    result->_port = static_cast<uint16_t>(port ? port : sockBoundPort(result->_socket));
    return result;
}

UdpPort::~UdpPort()
{
    Finish(this);
}

prs_net_udp UdpPort::Calls()
{
    const auto now = []() -> uint64_t { return Foundation::getSystemTime(); };
    const auto sleep = [](uint32_t milliseconds) { SLEEP_MS(milliseconds); };
    return {this, Receive, Send, Start, Finish, now, sleep};
}

bool UdpPort::Receive(void* port, uint8_t* buffer, size_t capacity, size_t* size, prs_net_address* from)
{
    auto& self = *static_cast<UdpPort*>(port);
    const Foundation::SOCKET socket = self._socket;
    fd_set set;
    FD_ZERO(&set);
    FD_SET(socket, &set);
    timeval timeout = {0, 5000};
    if (select(FD_SETSIZE, &set, nullptr, nullptr, &timeout) != 1)
    {
        return false;
    }
    sockaddr_in sender;
    socklen_t length = sizeof(sender);
    const auto received = recvfrom(socket, reinterpret_cast<char*>(buffer), static_cast<int>(capacity), 0,
                                   reinterpret_cast<sockaddr*>(&sender), &length);
    if (received >= 0)
    {
        *size = static_cast<size_t>(received);
        *from = {ADDR(sender), PORT(sender)};
        return true;
    }
#ifdef _WIN32
    const bool reset = WSAGetLastError() == WSAECONNRESET;
#endif
    ForgetError(socket);
#ifdef _WIN32
    if (reset)
    {
        self.Reconnect();
    }
#endif
    return false;
}

bool UdpPort::Send(void* port, prs_net_address to, const uint8_t* packet, size_t size)
{
    auto& self = *static_cast<UdpPort*>(port);
    sockaddr_in receiver;
    memset(&receiver, 0, sizeof(receiver));
    receiver.sin_family = AF_INET;
    receiver.sin_addr.s_addr = htonl(to.ip);
    receiver.sin_port = htons(to.port);
#ifdef _WIN32
    int retries = 12;
#endif
    ScopeLock<Foundation::PoCriticalSection> lock(self._lock);
    while (self._socket != INVALID_SOCKET)
    {
        if (sendto(self._socket, reinterpret_cast<const char*>(packet), static_cast<int>(size), 0,
                   reinterpret_cast<const sockaddr*>(&receiver), sizeof(receiver)) != SOCKET_ERROR)
        {
            return true;
        }
#ifdef _WIN32
        const bool reset = WSAGetLastError() == WSAECONNRESET;
#endif
        ForgetError(self._socket);
#ifdef _WIN32
        if (reset)
        {
            self.Reconnect();
            if (retries-- > 0)
            {
                continue;
            }
        }
#endif
        return false;
    }
    return false;
}

#ifdef _WIN32
// Windows refuses to use the socket after a computer has answered that it does not listen.
void UdpPort::Reconnect()
{
    ScopeLock<Foundation::PoCriticalSection> lock(_lock);
    if (_socket == INVALID_SOCKET)
    {
        return;
    }
    closesocket(_socket);
    _socket = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    if (_socket == INVALID_SOCKET)
    {
        return;
    }
    const bool prepared = Prepare(_socket);
    BOOL share = TRUE;
    setsockopt(_socket, SOL_SOCKET, SO_REUSEADDR, reinterpret_cast<char*>(&share), sizeof(share));
    sockaddr_in local;
    GetLocal(local);
    local.sin_port = htons(_port);
    if (!prepared || !Bind(_socket, local))
    {
        closesocket(_socket);
        _socket = INVALID_SOCKET;
    }
}
#endif

THREAD_PROC_RETURN THREAD_PROC_MODE UdpPort::Listen(void* port)
{
    const auto& self = *static_cast<UdpPort*>(port);
    self._listen(self._peer);
    return 0;
}

THREAD_PROC_RETURN THREAD_PROC_MODE UdpPort::SendAll(void* port)
{
    const auto& self = *static_cast<UdpPort*>(port);
    self._sendAll(self._peer);
    return 0;
}

void UdpPort::Start(void* port, void (*listen)(void*), void (*sendAll)(void*), void* peer)
{
    auto& self = *static_cast<UdpPort*>(port);
    self._listen = listen;
    self._sendAll = sendAll;
    self._peer = peer;
    self._hasListener = Foundation::poThreadCreate(&self._listener, 0, &Listen, port);
    if (self._hasListener)
    {
        Foundation::poSetPriority(self._listener, 2); // the highest priority
    }
    self._hasSender = Foundation::poThreadCreate(&self._sender, 0, &SendAll, port);
    if (self._hasSender)
    {
        Foundation::poSetPriority(self._sender, 2);
    }
}

void UdpPort::Finish(void* port)
{
    auto& self = *static_cast<UdpPort*>(port);
    if (self._hasSender)
    {
        Foundation::poThreadJoin(self._sender, nullptr);
    }
    if (self._hasListener)
    {
        Foundation::poThreadJoin(self._listener, nullptr);
    }
    self._hasSender = self._hasListener = false;
    ScopeLock<Foundation::PoCriticalSection> lock(self._lock);
    if (self._socket != INVALID_SOCKET)
    {
        closesocket(self._socket);
        self._socket = INVALID_SOCKET;
    }
}
} // namespace Poseidon::Rust

#endif
