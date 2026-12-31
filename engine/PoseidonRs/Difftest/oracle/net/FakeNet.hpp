#pragma once

// Sockets, clock, sleeping and threads for the network code, all made up, so that a run is the
// same every time. The linker puts them below C++ and Rust alike (ORACLE_NET_FAKED in
// ../CMakeLists.txt).
//
// Threads are real, but only one runs at a time. Another gets its turn only where the running one
// waits: in select(), sleep, join, at a pthread mutex that another holds, or when it ends. Time
// passes only when all of them wait, and a little with every packet that is sent. A lock that is not a pthread mutex,
// such as Rust's, must not be held while waiting; the process would hang and count as crashed.

#include "../Oracle.hpp"

#include <cstdint>
#include <string>
#include <string_view>
#include <vector>

namespace FakeNet
{
// Chances are in 1/256.
struct Conditions
{
    uint64_t seed = 0;
    int lost = 0;
    int doubled = 0;
    int damaged = 0;        // a wrong byte, so that the checksum no longer fits
    int forged = 0;         // damage with a checksum that fits, or another packet that comes along
    int unsent = 0;         // sendto() fails
    int late = 0;           // comes much later than those sent after it
    uint32_t latency = 0;   // microseconds
    uint32_t jitter = 0;    // microseconds more, at most
    uint32_t bandwidth = 0; // bytes per second in each direction, 0 for no limit
    uint32_t stall = 0;     // microseconds that a thread may wake up too late
};

// Starts the fake for the calling thread. Until then everything is real.
void Start(Oracle::Dump& out, uint64_t time);
Conditions& Now();
uint64_t Time(); // microseconds
void Wait(uint64_t microseconds);

// Everything a computer does while this exists: sockets opened by this thread, its name, and the
// threads that it starts. Computers are numbered from 0; the address is 10.0.0.<number + 1>.
class On
{
    int _before;

  public:
    explicit On(int computer);
    ~On();
};
// Pulls the network cable of a computer, or puts it back.
void Cut(int computer, bool cut);
// Gives a computer another address, as a router does that has been restarted.
void Readdress(int computer, uint8_t last);
// Takes a port, so that nobody else gets it.
void Occupy(int computer, int port);
// A packet that no program has sent. Addresses are in the order of the computer.
void Inject(uint32_t from, uint16_t fromPort, uint32_t to, uint16_t toPort, std::string packet);
uint32_t Address(int computer);

// A line in the result, with the time before it.
void Note(const std::string& text);
std::string Describe(const void* data, size_t size); // length and hash
uint64_t Hash(uint64_t a, uint64_t b = 0, uint64_t c = 0);

// Gives a packet the length and the checksum that belong in its header.
std::string Sign(std::string packet);
// One packet as it could come from somebody with bad intentions.
std::string Forge(uint64_t random);
} // namespace FakeNet
