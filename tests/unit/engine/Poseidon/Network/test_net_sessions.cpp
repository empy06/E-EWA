// A server as the game makes it, and players that are plain sockets on this computer.

#include <catch2/catch_test_macros.hpp>
#include <catch2/generators/catch_generators.hpp>

#include <Poseidon/Core/Application.hpp>
#include <Poseidon/Network/NetworkImpl.hpp>
#include <Poseidon/Network/NetTransportNetDecls.hpp>
#include <Poseidon/Network/NetworkConfig.hpp>

#include <algorithm>
#include <chrono>
#include <cstring>
#include <memory>
#include <set>
#include <string>
#include <thread>
#include <utility>
#include <vector>

using namespace Poseidon;

namespace
{
using Clock = std::chrono::steady_clock;
using std::chrono::milliseconds;

constexpr int ServerPort = 24302;
constexpr int Magic = 0x4f465031;
constexpr unsigned LongestMessage = 0xffff - sizeof(MsgHeader);

#ifdef _WIN32
using Socket = ::SOCKET;
using Length = int;
void Close(Socket socket)
{
    closesocket(socket);
}
#else
using Socket = int;
using Length = socklen_t;
void Close(Socket socket)
{
    close(socket);
}
#endif

sockaddr_in Local(int port)
{
    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    address.sin_port = htons(static_cast<unsigned short>(port));
    return address;
}

// One address from which a player sends.
class Place
{
  public:
    Place() : _socket(socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP))
    {
        const sockaddr_in any = Local(0);
        REQUIRE(bind(_socket, reinterpret_cast<const sockaddr*>(&any), sizeof(any)) == 0);
    }
    ~Place() { Close(_socket); }
    Place(const Place&) = delete;
    Place& operator=(const Place&) = delete;

    void Send(int flags, MsgSerial serial, const std::string& data) const
    {
        MsgHeader header{};
        header.length = static_cast<unsigned16>(sizeof(header) + data.size());
        header.flags = static_cast<unsigned16>(flags);
        header.serial = serial;
        header.ackOrigin = Poseidon::Foundation::MSG_SERIAL_NULL + 1;
        std::string packet(reinterpret_cast<const char*>(&header), sizeof(header));
        packet += data;
        header.crc =
            Poseidon::Foundation::crc32(0, reinterpret_cast<const unsigned8*>(packet.data()), (unsigned)packet.size());
        memcpy(packet.data(), &header, sizeof(header));
        const sockaddr_in server = Local(ServerPort);
        sendto(_socket, packet.data(), static_cast<Length>(packet.size()), 0,
               reinterpret_cast<const sockaddr*>(&server), sizeof(server));
    }

    // Sends a request to the server until it is answered.
    template <class Packet>
    AckPlayerPacket Ask(const Packet& request) const
    {
        for (int attempt = 0; attempt < 5; attempt++)
        {
            Send(MSG_TO_BCAST_FLAG | MSG_MAGIC_FLAG, 1, {reinterpret_cast<const char*>(&request), sizeof(request)});
            const auto end = Clock::now() + milliseconds(1000);
            while (Clock::now() < end)
            {
                fd_set set;
                FD_ZERO(&set);
                FD_SET(_socket, &set);
                timeval wait{0, 50000};
                if (select(static_cast<int>(_socket) + 1, &set, nullptr, nullptr, &wait) != 1)
                {
                    continue;
                }
                char packet[2000];
                const auto size = recv(_socket, packet, sizeof(packet), 0);
                AckPlayerPacket answer;
                if (size == static_cast<int>(sizeof(MsgHeader) + sizeof(answer)))
                {
                    memcpy(&answer, packet + sizeof(MsgHeader), sizeof(answer));
                    if (answer.magic == MAGIC_ACK_PLAYER)
                    {
                        return answer;
                    }
                }
            }
        }
        FAIL("no answer from the server");
        return {};
    }

  private:
    Socket _socket;
};

class Player
{
  public:
    explicit Player(int id)
    {
        CreatePlayerPacket packet{};
        packet.magic = MAGIC_CREATE_PLAYER;
        packet.magicApplication = Magic;
        strcpy(packet.name, "Player");
        packet.actualVersion = 200;
        packet.requiredVersion = 196;
        strcpy(packet.versionTag, "tag");
        packet.uniqueID = id;
        const AckPlayerPacket answer = place->Ask(packet);
        REQUIRE(answer.result == CROK);
        number = answer.playerNo;
    }

    // Asks to go on from another address.
    int Reconnect(const Place& from) const
    {
        ReconnectPlayerPacket packet{};
        packet.magic = MAGIC_RECONNECT_PLAYER;
        packet.playerNo = number;
        return from.Ask(packet).result;
    }

    void Send(const std::string& data, int flags = 0) { place->Send(MSG_VIM_FLAG | flags, ++_serial, data); }

    // Sends a message in parts, slowly enough for the buffers of the sockets.
    void SendParts(const std::string& data, int flags = 0)
    {
        for (size_t at = 0; at < data.size(); at += 512)
        {
            const bool last = at + 512 >= data.size();
            Send(data.substr(at, 512), flags | MSG_PART_FLAG | (last ? MSG_CLOSING_FLAG : 0));
            if (at / 512 % 16 == 15)
            {
                std::this_thread::sleep_for(milliseconds(3));
            }
        }
    }

    std::unique_ptr<Place> place = std::make_unique<Place>();
    int number = 0;

  private:
    MsgSerial _serial = 0;
};

class Session
{
  public:
    Session() : _portBefore(GetNetworkPort())
    {
        SetNetworkPort(ServerPort);
        ParamFile settings;
        server.reset(CreateNetServer(settings));
        MPVersionInfo version{};
        version.versionActual = 200;
        version.versionRequired = 196;
        strcpy(version.versionTag, "tag");
        char host[] = "Host";
        REQUIRE(server->Init(ServerPort, "", host, 0, "Session", "%s on %s", "", version, false, Magic));
        REQUIRE(server->GetSessionPort() == ServerPort);
    }
    ~Session()
    {
        server.reset();
        SetNetworkPort(_portBefore);
    }

    // Plays until so many messages have arrived, or for some seconds.
    void Wait(size_t count)
    {
        const auto end = Clock::now() + milliseconds(3000);
        while (got.size() < count && Clock::now() < end)
        {
            server->ProcessPlayers([](int, bool, const char*, const char*, void*) {}, [](int, void*) {}, nullptr);
            server->ProcessUserMessages(Take, this);
            std::this_thread::sleep_for(milliseconds(2));
        }
    }

    std::unique_ptr<NetTranspServer> server;
    std::vector<std::pair<int, std::string>> got; // player and message

  private:
    static void Take(int from, char* data, int size, void* session)
    {
        static_cast<Session*>(session)->got.emplace_back(from, size < 0 ? "wrong size " + std::to_string(size)
                                                                        : std::string(data, static_cast<size_t>(size)));
    }

    int _portBefore;
};

using Messages = std::vector<std::pair<int, std::string>>;

std::string Text(size_t size)
{
    std::string text(size, 0);
    for (size_t i = 0; i < size; i++)
    {
        text[i] = static_cast<char>('a' + (i * 7 + i / 512) % 26);
    }
    return text;
}
} // namespace

TEST_CASE("messages in parts arrive whole up to the longest there is", "[network][session]")
{
    Session session;
    Player player(1000);
    const int flags = GENERATE(0, MSG_URGENT_FLAG);

    const std::string longest = Text(LongestMessage);
    player.SendParts(longest, flags);
    player.Send("next", flags);
    session.Wait(2);
    CHECK(session.got == Messages{{player.number, longest}, {player.number, "next"}});

    // Longer ones do not arrive, and do not disturb those that follow.
    session.got.clear();
    for (const size_t size : {size_t{LongestMessage} + 1, size_t{70000}, size_t{200000}})
    {
        player.SendParts(Text(size), flags);
        player.SendParts(Text(1000), flags);
    }
    session.Wait(3);
    CHECK(session.got == Messages(3, {player.number, Text(1000)}));
}

TEST_CASE("a player goes on from another address", "[network][session]")
{
    Session session;
    Player player(1000);
    player.Send("before");
    player.Send(Text(512), MSG_PART_FLAG);
    session.Wait(1);

    auto place = std::make_unique<Place>();
    CHECK(player.Reconnect(*place) != CROK); // can still be heard
    std::this_thread::sleep_for(milliseconds(RECONNECT_SILENCE + 100));
    REQUIRE(player.Reconnect(*place) == CROK);
    player.place = std::move(place);
    player.Send("rest", MSG_PART_FLAG | MSG_CLOSING_FLAG);
    player.SendParts(Text(3000));
    session.Wait(3);
    CHECK(session.got ==
          Messages{{player.number, "before"}, {player.number, Text(512) + "rest"}, {player.number, Text(3000)}});

    // Somebody else may use the address that is free now.
    Player other(2000);
    other.SendParts(Text(2000));
    session.Wait(4);
    REQUIRE(session.got.size() == 4);
    CHECK(session.got[3] == std::pair{other.number, Text(2000)});
}

TEST_CASE("an address belongs to one player", "[network][session]")
{
    Session session;
    Player first(1000);
    Player second(2000);
    REQUIRE(first.number != second.number);
    CHECK(first.Reconnect(*second.place) != CROK);
    CHECK(first.Reconnect(*first.place) == CROK);

    first.Send("from the first");
    session.Wait(1);
    second.Send("from the second");
    session.Wait(2);
    CHECK(session.got == Messages{{first.number, "from the first"}, {second.number, "from the second"}});

    // Both are gone with the server.
    session.server.reset();
}

TEST_CASE("a server that is gone leaves its port free", "[network][session]")
{
    struct TestApplication : Application
    {
        TestApplication() : Application(CLIENT) {}
        int Run(const char*) override { return 0; }
        bool InitializeMemorySystem() override { return true; }
        bool ParseCommandLine(const char*) override { return true; }
        bool ReadConfiguration() override { return true; }
        bool InitializeSubsystems() override { return true; }
        void RunMainLoop() override {}
        void ShutdownSubsystems() override {}
    } application;

    // A list of servers, as in the menu, keeps the rest of the network code alive.
    ParamFile settings;
    std::unique_ptr<NetTranspSessionEnum> list(CreateNetSessionEnum(settings));
    {
        Session session;
        Player player(1000);
        player.Send("hello");
        session.Wait(1);
        CHECK(session.got.size() == 1);
    }
    const Socket socket = ::socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    sockaddr_in address = Local(ServerPort);
    address.sin_addr.s_addr = htonl(INADDR_ANY);
    CHECK(bind(socket, reinterpret_cast<const sockaddr*>(&address), sizeof(address)) == 0);
    Close(socket);
}

TEST_CASE("messages are used again and again", "[network][session]")
{
    NetMessagePool* pool = NetMessagePool::pool();
    std::set<const NetMessage*> different;
    for (int i = 0; i < 20000; i++)
    {
        different.insert(pool->newMessage(700, nullptr).GetRef());
    }
    CHECK(different.size() < 5000);
}

TEST_CASE("long lists of messages are freed one by one", "[network][session]")
{
    constexpr int Count = 300000;
    NetMessagePool* pool = NetMessagePool::pool();
    std::vector<Ref<NetMessage>> messages;
    messages.reserve(Count);
    for (int i = 0; i < Count; i++)
    {
        messages.push_back(pool->newMessage(40, nullptr));
    }
    for (Ref<NetMessage>& message : messages)
    {
        NetMessage* const last = message;
        pool->recycleMessage(last);
        message = nullptr;
    }
    CHECK(pool->freeMemory() > Count * 40u);

    // A list that nobody else holds.
    Ref<NetMessage> first;
    for (int i = 0; i < Count; i++)
    {
        Ref<NetMessage> message = new NetMessage(40);
        message->next = first;
        first = message;
    }
    first = nullptr;
}

TEST_CASE("a vote that is decided may end all others", "[network][session]")
{
    AutoArray<PlayerIdentity> identities;
    for (int i = 0; i < 3; i++)
    {
        identities[identities.Add()].dpnid = 10 + i;
    }
    struct Vote : Voting
    {
        Vote(char id, float threshold, int votes)
        {
            _id.Add(id);
            _threshold = threshold;
            _selection = false;
            for (int i = 0; i < votes; i++)
            {
                Add(10 + i, &id, 1);
            }
        }
    };
    const auto fill = [](Votings& votings)
    {
        votings.Clear();
        for (const Voting& vote : {Vote('a', 0.5f, 1), Vote('b', 0.5f, 2), Vote('c', 0.5f, 3), Vote('d', 0.9f, 2)})
        {
            static_cast<AutoArray<Voting>&>(votings).Add(vote);
        }
    };

    Votings votings;
    std::string decided;
    fill(votings);
    votings.Check(identities,
                  [&](const AutoArray<char>& id, const AutoArray<char>* value)
                  {
                      REQUIRE(value);
                      CHECK((*value)[0] == id[0]);
                      decided += id[0];
                  });
    CHECK(decided == "bc");
    CHECK(votings.Size() == 2);

    decided.clear();
    fill(votings);
    votings.Check(identities,
                  [&](const AutoArray<char>& id, const AutoArray<char>* value)
                  {
                      votings.Clear();
                      REQUIRE(value);
                      CHECK((*value)[0] == id[0]);
                      decided += id[0];
                  });
    CHECK(decided == "b");
    CHECK(votings.Size() == 0);
}
