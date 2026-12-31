#include "FakeNet.hpp"

#include <Poseidon/Foundation/Algorithms/Crc32.h>
#include <Poseidon/Foundation/Common/NetGlobal.hpp>

#include <algorithm>
#include <arpa/inet.h>
#include <cerrno>
#include <chrono>
#include <cstdlib>
#include <cstring>
#include <map>
#include <memory>
#include <tuple>
#include <type_traits>
#include <netdb.h>
#include <netinet/in.h>
#include <pthread.h>
#include <sched.h>
#include <semaphore.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <unistd.h>

extern "C"
{
    int __real_select(int, fd_set*, fd_set*, fd_set*, timeval*);
    int __real_close(int);
    int __real_clock_gettime(clockid_t, timespec*);
    int __real_nanosleep(const timespec*, timespec*);
    time_t __real_time(time_t*);
    int __real_pthread_create(pthread_t*, const pthread_attr_t*, void* (*)(void*), void*);
    int __real_pthread_join(pthread_t, void**);
    int __real_pthread_mutex_lock(pthread_mutex_t*);
    int __real_pthread_mutex_unlock(pthread_mutex_t*);
}

namespace FakeNet
{
namespace
{
constexpr uint64_t Never = UINT64_MAX;
constexpr int FirstSocket = 900;  // below FD_SETSIZE, above what the process opens
constexpr uint64_t SendTime = 20; // microseconds
constexpr size_t SocketBuffer = 65536;

struct Packet
{
    uint64_t arrival;
    uint64_t order;
    uint32_t from;
    uint16_t fromPort;
    std::string data;
};

struct Socket
{
    int computer;
    uint16_t port = 0;
    uint64_t sent = 0;
    uint64_t lineFree = 0; // when what has been sent is through
    std::vector<Packet> queue;

    uint64_t NextArrival() const
    {
        uint64_t next = Never;
        for (const Packet& packet : queue)
            next = std::min(next, packet.arrival);
        return next;
    }
};

struct Thread
{
    int index;
    int computer;
    sem_t turn;
    uint64_t wake = 0;
    const Socket* socket = nullptr; // also wakes when something arrives here
    const void* mutex = nullptr;    // that it waits for
    const Thread* join = nullptr;   // that it waits for
    bool done = false;
    pthread_t id{};
    void* (*start)(void*) = nullptr;
    void* argument = nullptr;
    void* result = nullptr;
};

struct Computer
{
    uint8_t last;
    bool cut = false;
    std::vector<int> occupied;
};

struct Net
{
    Oracle::Dump* out = nullptr;
    Conditions conditions;
    uint64_t time = 0;
    uint64_t order = 0;
    int nextSocket = FirstSocket;
    int nextPort = 40000;
    std::map<int, std::unique_ptr<Socket>> sockets;
    std::vector<std::unique_ptr<Thread>> threads;
    std::map<int, Computer> computers;
};

Net* net = nullptr;
thread_local Thread* self = nullptr;

bool Active()
{
    return net && self;
}

Computer& ComputerAt(int number)
{
    return net->computers.try_emplace(number, Computer{static_cast<uint8_t>(number + 1)}).first->second;
}

// Lets the thread run that wakes up first. The caller has set up what it waits for.
void Yield()
{
    Thread* next = nullptr;
    uint64_t when = Never, rank = 0;
    for (const auto& thread : net->threads)
    {
        if (thread->done || (thread->join && !thread->join->done))
            continue;
        uint64_t wake = thread->mutex ? Never : thread->wake;
        if (thread->socket)
            wake = std::min(wake, thread->socket->NextArrival());
        if (wake == Never)
            continue;
        wake = std::max(wake, net->time);
        const uint64_t order = Hash(net->conditions.seed, wake, thread->index);
        if (!next || wake < when || (wake == when && order < rank))
        {
            next = thread.get();
            when = wake;
            rank = order;
        }
    }
    if (!next)
        abort(); // all wait for each other
    net->time = when;
    if (next != self)
    {
        sem_post(&next->turn);
        if (!self->done)
        {
            while (sem_wait(&self->turn) != 0)
            {
            }
        }
    }
    self->socket = nullptr;
    self->join = nullptr;
}

void SleepUntil(uint64_t time)
{
    const uint32_t stall = net->conditions.stall;
    if (stall)
    {
        // Mostly a little too late, sometimes a lot.
        const uint64_t random = Hash(net->conditions.seed ^ 0x57a11, time, self->index);
        time += random % 64 == 0 ? random / 64 % stall : random / 64 % (stall / 32 + 1);
    }
    self->wake = time;
    Yield();
}

void* Run(void* argument)
{
    self = static_cast<Thread*>(argument);
    while (sem_wait(&self->turn) != 0)
    {
    }
    self->result = self->start(self->argument);
    self->done = true;
    Yield();
    return nullptr;
}

Socket* Find(int socket)
{
    if (!Active())
        return nullptr;
    const auto found = net->sockets.find(socket);
    return found == net->sockets.end() ? nullptr : found->second.get();
}

std::string Text(uint32_t address, uint16_t port)
{
    char text[32];
    snprintf(text, sizeof(text), "%u.%u.%u.%u:%u", address >> 24, address >> 16 & 255, address >> 8 & 255,
             address & 255, port);
    return text;
}

void Arrive(Socket& to, uint64_t arrival, uint32_t from, uint16_t fromPort, std::string data)
{
    size_t waiting = data.size();
    for (const Packet& packet : to.queue)
        waiting += packet.data.size();
    // In flight counts as well, but that much is never in flight.
    if (waiting <= 4 * SocketBuffer)
        to.queue.push_back({arrival, net->order++, from, fromPort, std::move(data)});
}

// The sockets that get what is sent to this address.
std::vector<Socket*> Reached(int computer, uint32_t address, uint16_t port)
{
    std::vector<Socket*> reached;
    for (const auto& [number, socket] : net->sockets)
    {
        const Computer& there = ComputerAt(socket->computer);
        const bool local = socket->computer == computer;
        const bool reaches =
            address == INADDR_BROADCAST || (address >> 24 == 127 && local) || address == Address(socket->computer);
        if (reaches && socket->port == port && (local || !there.cut))
            reached.push_back(socket.get());
    }
    return reached;
}

void Transmit(Socket& from, const sockaddr_in& address, std::string data)
{
    const Conditions& now = net->conditions;
    const uint32_t to = ntohl(address.sin_addr.s_addr);
    const uint16_t toPort = ntohs(address.sin_port);
    const bool local = to >> 24 == 127;
    const uint32_t me = local ? to : Address(from.computer);
    uint64_t random = Hash(now.seed, me ^ static_cast<uint64_t>(from.port) << 32, from.sent++);
    const auto chance = [&](int of256)
    {
        random = Hash(random);
        return static_cast<int>(random >> 8 & 255) < of256;
    };
    const uint64_t start = std::max(net->time, from.lineFree);
    const uint64_t takes = now.bandwidth ? data.size() * 1000000ull / now.bandwidth : 0;
    if (start - net->time > 2000000)
        return; // the router's queue is full
    from.lineFree = start + takes;
    if (ComputerAt(from.computer).cut && !local)
        return;
    for (Socket* socket : Reached(from.computer, to, toPort))
    {
        if (chance(now.lost))
            continue;
        const int copies = chance(now.doubled) ? 2 : 1;
        for (int i = 0; i < copies; i++)
        {
            uint64_t arrival = start + takes + now.latency;
            random = Hash(random);
            if (now.jitter)
                arrival += random % now.jitter;
            if (chance(now.late))
                arrival += random % 3000000;
            std::string packet = data;
            if (chance(now.damaged) && !packet.empty())
            {
                random = Hash(random);
                packet[random % packet.size()] ^= static_cast<char>(1 + (random >> 32) % 255);
                if (random >> 60 == 0)
                    packet.resize(random % packet.size());
            }
            if (chance(now.forged))
            {
                if (chance(128))
                {
                    random = Hash(random);
                    Arrive(*socket, arrival, chance(200) ? me : random | 1, from.port, Forge(random));
                }
                else if (!packet.empty())
                {
                    for (int damage = static_cast<int>(random >> 20 & 3); damage >= 0; damage--)
                    {
                        random = Hash(random);
                        // Mostly the header and what comes right after it.
                        const size_t area = chance(180) ? std::min<size_t>(packet.size(), 40) : packet.size();
                        packet[random % area] = static_cast<char>(chance(90) ? 0 : chance(90) ? 0xff : random >> 32);
                    }
                    if (chance(40))
                        packet.resize(random % packet.size());
                    packet = Sign(std::move(packet));
                }
            }
            Arrive(*socket, arrival, me, from.port, std::move(packet));
        }
    }
}
} // namespace

uint64_t Hash(uint64_t a, uint64_t b, uint64_t c)
{
    const auto mix = [](uint64_t x)
    {
        x += 0x9e3779b97f4a7c15;
        x = (x ^ x >> 30) * 0xbf58476d1ce4e5b9;
        x = (x ^ x >> 27) * 0x94d049bb133111eb;
        return x ^ x >> 31;
    };
    return mix(mix(mix(a) ^ b) ^ c);
}

void Start(Oracle::Dump& out, uint64_t time)
{
    // Threads that take turns do so much faster on one processor.
    cpu_set_t one;
    CPU_ZERO(&one);
    CPU_SET(sched_getcpu(), &one);
    sched_setaffinity(0, sizeof(one), &one);

    net = new Net;
    net->out = &out;
    net->time = time;
    net->threads.push_back(std::make_unique<Thread>());
    self = net->threads.back().get();
    self->index = 0;
    self->computer = 0;
    sem_init(&self->turn, 0, 0);
}

Conditions& Now()
{
    return net->conditions;
}

uint64_t Time()
{
    return net->time;
}

void Wait(uint64_t microseconds)
{
    self->wake = net->time + microseconds;
    Yield();
}

On::On(int computer) : _before(self->computer)
{
    self->computer = computer;
}

On::~On()
{
    self->computer = _before;
}

void Cut(int computer, bool cut)
{
    ComputerAt(computer).cut = cut;
}

void Readdress(int computer, uint8_t last)
{
    ComputerAt(computer).last = last;
}

void Occupy(int computer, int port)
{
    ComputerAt(computer).occupied.push_back(port);
}

uint32_t Address(int computer)
{
    return 10u << 24 | ComputerAt(computer).last;
}

void Inject(uint32_t from, uint16_t fromPort, uint32_t to, uint16_t toPort, std::string packet)
{
    for (Socket* socket : Reached(-1, to, toPort))
        Arrive(*socket, net->time, from, fromPort, packet);
}

void Note(const std::string& text)
{
    static const uint64_t start = net->time;
    char time[32];
    snprintf(time, sizeof(time), "%llu", static_cast<unsigned long long>(net->time - start));
    net->out->Text(time, text);
}

std::string Describe(const void* data, size_t size)
{
    uint64_t hash = 0xcbf29ce484222325; // FNV-1a
    for (size_t i = 0; i < size; i++)
        hash = (hash ^ static_cast<const unsigned char*>(data)[i]) * 0x100000001b3;
    char text[48];
    snprintf(text, sizeof(text), "%zu bytes %016llx", size, static_cast<unsigned long long>(hash));
    return text;
}

std::string Sign(std::string packet)
{
    using namespace Poseidon::Foundation;
    if (packet.size() < MSG_HEADER_LEN)
        return packet;
    const auto length = static_cast<uint16_t>(packet.size());
    memcpy(packet.data(), &length, sizeof(length));
    memset(packet.data() + offsetof(MsgHeader, crc), 0, 4);
    const uint32_t crc = crc32(0, reinterpret_cast<const unsigned8*>(packet.data()), packet.size());
    memcpy(packet.data() + offsetof(MsgHeader, crc), &crc, sizeof(crc));
    return packet;
}

std::string Forge(uint64_t random)
{
    using namespace Poseidon::Foundation;
    const auto next = [&](uint64_t limit)
    {
        random = Hash(random);
        return random % limit;
    };
    // Control messages by their first number, with the lengths that they have, and others.
    static const uint32_t magics[] = {0xeee191ae, 0xfff1e8ac, 0xfff4fe12, 0xccca1e12, 0xaaa51a7e,
                                      0x111044ec, 0x777814a1, 0xddd15072, 0xc1c1a027, 0xdada8fc1};
    static const int lengths[] = {0, 1, 3, 4, 8, 12, 24, 28, 172, 200, 230, 254, 256, 280, 1438};
    std::string packet(MSG_HEADER_LEN, 0);
    size_t length = next(3) ? lengths[next(std::size(lengths))] : next(1466);
    for (size_t i = 0; i < length; i++)
        packet += static_cast<char>(next(4) ? random >> 32 : 0);
    if (length >= 4 && next(4))
        memcpy(packet.data() + MSG_HEADER_LEN, &magics[next(std::size(magics))], 4);
    MsgHeader header{};
    static const int flags[] = {MSG_TO_BCAST_FLAG | 1,
                                MSG_FROM_BCAST_FLAG | 1,
                                MSG_VIM_FLAG | 1,
                                1,
                                MSG_VIM_FLAG | MSG_PART_FLAG,
                                MSG_VIM_FLAG | MSG_PART_FLAG | MSG_CLOSING_FLAG,
                                MSG_DUMMY_FLAG,
                                MSG_DELAY_FLAG,
                                MSG_INSTANT_FLAG,
                                MSG_BANDWIDTH_FLAG,
                                MSG_VIM_FLAG | MSG_ORDERED_FLAG,
                                MSG_VIM_FLAG | MSG_URGENT_FLAG | MSG_PART_FLAG};
    header.flags = static_cast<uint16_t>(next(8) ? flags[next(std::size(flags))] : next(65536));
    const auto number = [&]() -> uint32_t
    {
        switch (next(5))
        {
            case 0:
                return static_cast<uint32_t>(random >> 32);
            case 1:
                return 0xffffffff - static_cast<uint32_t>(next(70));
            default:
                return static_cast<uint32_t>(next(200));
        }
    };
    header.serial = number();
    header.ackOrigin = number();
    header.c.control1 = number();
    header.c.control2 = number();
    if (next(8) == 0)
    {
        // An acknowledgement of many packets: a bandwidth, the newest, the oldest, and the bits.
        packet.resize(MSG_HEADER_LEN + 16 + 4 * next(40), static_cast<char>(random >> 32));
        const uint32_t head[] = {0xb18ac212, number(), number(), number()};
        memcpy(packet.data() + MSG_HEADER_LEN, head, sizeof(head));
        header.flags = MSG_DUMMY_FLAG;
    }
    memcpy(packet.data(), &header, sizeof(header));
    packet = Sign(std::move(packet));
    if (next(20) == 0)
        packet.resize(next(packet.size())); // the length in the header is then wrong
    return packet;
}
} // namespace FakeNet

using namespace FakeNet;

// What the code calls instead of the functions of the system.
extern "C"
{
    int __wrap_socket(int, int, int)
    {
        const int number = net->nextSocket;
        net->nextSocket = number + 1 < FD_SETSIZE ? number + 1 : FirstSocket;
        auto socket = std::make_unique<Socket>();
        socket->computer = self->computer;
        net->sockets[number] = std::move(socket);
        return number;
    }

    int __wrap_bind(int number, const sockaddr* address, socklen_t)
    {
        Socket* socket = Find(number);
        int port = ntohs(reinterpret_cast<const sockaddr_in*>(address)->sin_port);
        if (port == 0)
            port = net->nextPort++;
        const auto& occupied = ComputerAt(socket->computer).occupied;
        bool taken = std::find(occupied.begin(), occupied.end(), port) != occupied.end();
        for (const auto& [_, other] : net->sockets)
            taken = taken || (other->computer == socket->computer && other->port == port);
        Note("bind " + Text(Address(socket->computer), static_cast<uint16_t>(port)) + (taken ? " taken" : ""));
        if (taken)
        {
            errno = EADDRINUSE;
            return -1;
        }
        socket->port = static_cast<uint16_t>(port);
        return 0;
    }

    int __wrap_getsockname(int number, sockaddr* address, socklen_t* length)
    {
        sockaddr_in result{};
        result.sin_family = AF_INET;
        result.sin_port = htons(Find(number)->port);
        *length = sizeof(result);
        memcpy(address, &result, sizeof(result));
        return 0;
    }

    int __wrap_setsockopt(int, int, int, const void*, socklen_t)
    {
        return 0;
    }

    int __wrap_getsockopt(int, int, int, void* value, socklen_t* length)
    {
        memset(value, 0, *length);
        return 0;
    }

    int __wrap_close(int number)
    {
        Socket* socket = Find(number);
        if (!socket)
            return __real_close(number);
        Note("close " + Text(Address(socket->computer), socket->port));
        net->sockets.erase(number);
        return 0;
    }

    ssize_t __wrap_sendto(int number, const void* data, size_t size, int, const sockaddr* address, socklen_t)
    {
        Socket* socket = Find(number);
        if (!socket)
        {
            errno = EBADF;
            return -1;
        }
        const sockaddr_in& to = *reinterpret_cast<const sockaddr_in*>(address);
        // The header is written out, because it is what tells why two runs differ.
        const auto& header = *static_cast<const Poseidon::Foundation::MsgHeader*>(data);
        char text[160];
        snprintf(text, sizeof(text), " flags %04x serial %u ack %u %016llx: ", header.flags, header.serial,
                 header.ackOrigin, static_cast<unsigned long long>(header.ackBitmask));
        const bool fails = static_cast<int>(Hash(net->conditions.seed ^ 0xfa115, net->time, socket->sent) & 255) <
                           net->conditions.unsent;
        Note((fails ? "unsent " : "send ") + Text(Address(socket->computer), socket->port) + " to " +
             Text(ntohl(to.sin_addr.s_addr), ntohs(to.sin_port)) + text + Describe(data, size));
        // The code expects that sending takes time; it goes on until the clock has moved.
        net->time += SendTime;
        if (fails)
        {
            socket->sent++;
            errno = ENETUNREACH;
            return -1;
        }
        Transmit(*socket, to, std::string(static_cast<const char*>(data), size));
        return static_cast<ssize_t>(size);
    }

    ssize_t __wrap_recvfrom(int number, void* data, size_t size, int, sockaddr* address, socklen_t* length)
    {
        Socket* socket = Find(number);
        if (!socket)
        {
            errno = EBADF;
            return -1;
        }
        auto& queue = socket->queue;
        const auto first = std::min_element(queue.begin(), queue.end(), [](const Packet& a, const Packet& b)
                                            { return std::tie(a.arrival, a.order) < std::tie(b.arrival, b.order); });
        if (first == queue.end() || first->arrival > net->time)
        {
            errno = EWOULDBLOCK;
            return -1;
        }
        const size_t copied = std::min(size, first->data.size());
        memcpy(data, first->data.data(), copied);
        sockaddr_in from{};
        from.sin_family = AF_INET;
        from.sin_addr.s_addr = htonl(first->from);
        from.sin_port = htons(first->fromPort);
        memcpy(address, &from, sizeof(from));
        *length = sizeof(from);
        queue.erase(first);
        return static_cast<ssize_t>(copied);
    }

    int __wrap_select(int count, fd_set* read, fd_set* write, fd_set* error, timeval* timeout)
    {
        if (!Active())
            return __real_select(count, read, write, error, timeout);
        const uint64_t end = net->time + timeout->tv_sec * 1000000ull + timeout->tv_usec;
        if (!read)
        {
            SleepUntil(end);
            return 0;
        }
        for (int number = FirstSocket; number < count; number++)
        {
            Socket* socket = FD_ISSET(number, read) ? Find(number) : nullptr;
            if (!socket)
                continue;
            self->socket = socket;
            SleepUntil(end);
            // Closed in the meantime, or something is there.
            const bool ready = Find(number) == socket && socket->NextArrival() <= net->time;
            if (!ready)
                FD_CLR(number, read);
            return ready;
        }
        errno = EBADF;
        return -1;
    }

    int __wrap_nanosleep(const timespec* time, timespec* left)
    {
        if (!Active())
            return __real_nanosleep(time, left);
        SleepUntil(net->time + time->tv_sec * 1000000ull + time->tv_nsec / 1000);
        return 0;
    }

    int __wrap_clock_gettime(clockid_t clock, timespec* time)
    {
        if (!Active())
            return __real_clock_gettime(clock, time);
        time->tv_sec = static_cast<time_t>(net->time / 1000000);
        time->tv_nsec = static_cast<long>(net->time % 1000000 * 1000);
        return 0;
    }

    time_t __wrap_time(time_t* result)
    {
        if (!Active())
            return __real_time(result);
        const auto time = static_cast<time_t>(net->time / 1000000);
        if (result)
            *result = time;
        return time;
    }

    int __wrap_gethostname(char* name, size_t size)
    {
        snprintf(name, size, "computer%d", self->computer);
        return 0;
    }

    hostent* __wrap_gethostbyname(const char* name)
    {
        static in_addr address;
        static char* addresses[] = {reinterpret_cast<char*>(&address), nullptr};
        static char known[32];
        static hostent host{known, nullptr, AF_INET, 4, addresses};
        int number;
        if (sscanf(name, "computer%d", &number) != 1)
            return nullptr;
        snprintf(known, sizeof(known), "computer%d.lan", number);
        address.s_addr = htonl(Address(number));
        return &host;
    }

    int __wrap_pthread_create(pthread_t* id, const pthread_attr_t* attributes, void* (*start)(void*), void* argument)
    {
        if (!Active())
            return __real_pthread_create(id, attributes, start, argument);
        auto thread = std::make_unique<Thread>();
        thread->index = static_cast<int>(net->threads.size());
        thread->computer = self->computer;
        sem_init(&thread->turn, 0, 0);
        thread->start = start;
        thread->argument = argument;
        const int error = __real_pthread_create(&thread->id, attributes, Run, thread.get());
        *id = thread->id;
        net->threads.push_back(std::move(thread));
        return error;
    }

    int __wrap_pthread_join(pthread_t id, void** result)
    {
        if (!Active())
            return __real_pthread_join(id, result);
        // The newest, because the system uses numbers again.
        const auto found = std::find_if(net->threads.rbegin(), net->threads.rend(),
                                        [&](const auto& thread) { return thread->id == id; });
        Thread* thread = found->get();
        self->join = thread;
        self->wake = 0;
        Yield();
        if (result)
            *result = thread->result;
        return __real_pthread_join(id, nullptr);
    }

    int __wrap_pthread_mutex_lock(pthread_mutex_t* mutex)
    {
        if (!Active())
            return __real_pthread_mutex_lock(mutex);
        int error;
        while ((error = pthread_mutex_trylock(mutex)) == EBUSY)
        {
            self->mutex = mutex;
            self->wake = 0;
            Yield();
        }
        return error;
    }

    int __wrap_pthread_mutex_unlock(pthread_mutex_t* mutex)
    {
        if (Active())
        {
            for (const auto& thread : net->threads)
            {
                if (thread->mutex == mutex)
                    thread->mutex = nullptr;
            }
        }
        return __real_pthread_mutex_unlock(mutex);
    }
}

// libstdc++'s clocks, which ask the system without going through the functions above.
template <class Clock>
static typename Clock::time_point ClockNow()
{
    timespec time;
    __wrap_clock_gettime(std::is_same_v<Clock, std::chrono::system_clock> ? CLOCK_REALTIME : CLOCK_MONOTONIC, &time);
    return typename Clock::time_point(std::chrono::duration_cast<typename Clock::duration>(
        std::chrono::seconds(time.tv_sec) + std::chrono::nanoseconds(time.tv_nsec)));
}

std::chrono::steady_clock::time_point SteadyNow() __asm__("__wrap__ZNSt6chrono3_V212steady_clock3nowEv");
std::chrono::steady_clock::time_point SteadyNow()
{
    return ClockNow<std::chrono::steady_clock>();
}

std::chrono::system_clock::time_point SystemNow() __asm__("__wrap__ZNSt6chrono3_V212system_clock3nowEv");
std::chrono::system_clock::time_point SystemNow()
{
    return ClockNow<std::chrono::system_clock>();
}
