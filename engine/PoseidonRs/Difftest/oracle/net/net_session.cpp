// A server, a client and a list of servers as the game uses them, over the fake network. Further
// players are made of the original C++ classes in both programs, so that they also show whether
// C++ and Rust understand each other.

#include "FakeNet.hpp"

#include "../ops/audio_script.hpp"

#include <Poseidon/Audio/Voice/VonNet.hpp>
#include <Poseidon/Core/Application.hpp>
#include <Poseidon/Core/Config/EngineConfig.hpp>
#include <Poseidon/Foundation/Containers/Bitmask.hpp>
#include <Poseidon/Foundation/Logging/Logging.hpp>
#include <Poseidon/Network/Legacy/NetChannel.hpp>
#include <Poseidon/Network/Legacy/NetMessage.hpp>
#include <Poseidon/Network/Legacy/NetPeer.hpp>
#include <Poseidon/Network/Legacy/PeerFactory.hpp>
#include <Poseidon/Network/NetTransport.hpp>
#include <Poseidon/Network/NetTransportNetDecls.hpp>
#include <Poseidon/Network/NetworkConfig.hpp>

#include <algorithm>
#include <arpa/inet.h>
#include <cstdarg>
#include <memory>
#include <unistd.h>
#include <unordered_map>
#include <vector>

using namespace Poseidon;
using FakeNet::Describe;
using FakeNet::Hash;
using FakeNet::Note;

namespace
{
constexpr int Port = 2302;
constexpr int Magic = 0x4f465031;
constexpr int ServerComputer = 0, ClientComputer = 1, FirstGuest = 2;
constexpr uint64_t Millisecond = 1000, Second = 1000000;

struct StageApplication : Application
{
    StageApplication() : Application(CLIENT) {}
    int Run(const char*) override { return 0; }
    bool InitializeMemorySystem() override { return true; }
    bool ParseCommandLine(const char*) override { return true; }
    bool ReadConfiguration() override { return true; }
    bool InitializeSubsystems() override { return true; }
    void RunMainLoop() override {}
    void ShutdownSubsystems() override {}
};

__attribute__((format(printf, 1, 2))) std::string Text(const char* format, ...)
{
    char text[1024];
    va_list arguments;
    va_start(arguments, format);
    vsnprintf(text, sizeof(text), format, arguments);
    va_end(arguments);
    return text;
}

// Settings of the group "sockets" in the game's settings file.
struct Settings
{
    ParamFile file;

    explicit Settings(Script& script)
    {
        static const struct
        {
            const char* name;
            int values[4];
        } known[] = {
            {"maxPacketSize", {1400, 600, 300, 1490}},
            {"initBandwidth", {4000, 20000, 500, 200000}},
            {"minBandwidth", {600, 100, 4000, 20000}},
            {"maxBandwidth", {2000000, 8000, 50000, 100000000}},
            {"dropGap", {90, 10, 20, 30}},
            {"ackTimeoutA", {3, 1, 2, 6}},
            {"ackTimeoutB", {400000, 50000, 1000, 900000}},
            {"ackRedundancy", {2, 0, 1, 5}},
            {"outWindow", {3000000, 500000, 100000, 9000000}},
            {"ackWindow", {3000000, 500000, 100000, 9000000}},
            {"maxChannelBitMask", {65536, 64, 256, 1024}},
            {"maxOutputAckMask", {400, 32, 64, 1000}},
            {"minAckHistory", {15, 1, 5, 60}},
            {"minLatencyUpdate", {6000000, 100000, 1000000, 0}},
        };
        const int count = script.Flag() ? script.Below(6) : 0;
        if (count == 0)
            return;
        ParamClass* sockets = file.AddClass("sockets");
        for (int i = 0; i < count; i++)
        {
            const auto& setting = known[script.Below(std::size(known))];
            sockets->Add(setting.name, setting.values[script.Below(4)]);
        }
    }
};

// Another player.
class Guest
{
  public:
    Guest(int number, const std::string& password, Script& script)
        : _computer(FirstGuest + number), _name(Text("guest%d", number))
    {
        FakeNet::On on(_computer);
        BitMask ports;
        ports.on(Port + 2);
        _pool = new NetPool(new PeerChannelFactoryUDP, nullptr, nullptr);
        _peer = _pool->createPeer(&ports);
        sockaddr_in server{};
        server.sin_family = AF_INET;
        server.sin_addr.s_addr = htonl(FakeNet::Address(ServerComputer));
        server.sin_port = htons(Port);
        _channel = _pool->createChannel(server, _peer);
        _channel->setProcessRoutine(Receive, this);
        CreatePlayerPacket packet{};
        packet.magic = MAGIC_CREATE_PLAYER;
        packet.magicApplication = script.Below(16) ? Magic : 1;
        strcpy(packet.name, _name.c_str());
        strcpy(packet.password, script.Below(16) ? password.c_str() : "wrong");
        packet.actualVersion = script.Below(16) ? 200 : 100;
        packet.requiredVersion = script.Below(16) ? 196 : 300;
        strcpy(packet.versionTag, "tag");
        // Sometimes the same as another one's.
        packet.uniqueID = static_cast<int32>(1000 + 5 * script.Below(4));
        _create.assign(reinterpret_cast<const char*>(&packet), sizeof(packet));
    }
    ~Guest()
    {
        FakeNet::On on(_computer);
        _pool->deleteChannel(_channel);
        _pool->deletePeer(_peer);
    }

    void Step()
    {
        FakeNet::On on(_computer);
        if (_id < 0 && FakeNet::Time() >= _again)
        {
            Send(_create, MSG_TO_BCAST_FLAG | MSG_MAGIC_FLAG, true);
            _again = FakeNet::Time() + 2 * Second;
        }
    }
    void Send(const std::string& data, int flags, bool urgent)
    {
        FakeNet::On on(_computer);
        Ref<NetMessage> message = NetMessagePool::pool()->newMessage(static_cast<unsigned>(data.size()), _channel);
        message->setFlags(MSG_ALL_FLAGS, static_cast<unsigned16>(flags));
        message->setData(reinterpret_cast<unsigned8*>(const_cast<char*>(data.data())), data.size());
        if (flags & MSG_VIM_FLAG)
            message->setOrderedPrevious();
        message->send(urgent);
    }
    void Goodbye()
    {
        const unsigned32 magic = MAGIC_DESTROY_PLAYER;
        Send(std::string(reinterpret_cast<const char*>(&magic), 4), MSG_MAGIC_FLAG, true);
    }
    void ComesBack(uint8_t address)
    {
        FakeNet::Readdress(_computer, address);
        ReconnectPlayerPacket packet;
        packet.magic = MAGIC_RECONNECT_PLAYER;
        packet.playerNo = _id;
        Send(std::string(reinterpret_cast<const char*>(&packet), sizeof(packet)), MSG_TO_BCAST_FLAG | MSG_MAGIC_FLAG,
             true);
    }
    int Id() const { return _id; }
    int Computer() const { return _computer; }

  private:
    static NetStatus Receive(NetMessage* message, NetStatus, void* data)
    {
        auto& guest = *static_cast<Guest*>(data);
        const unsigned size = message->getLength();
        const bool magic = message->getFlags() & MSG_MAGIC_FLAG;
        Note(guest._name + Text(" gets %04x ", message->getFlags()) + Describe(message->getData(), size));
        if (magic && size == sizeof(AckPlayerPacket))
        {
            const auto& answer = *static_cast<const AckPlayerPacket*>(message->getData());
            if (answer.magic == MAGIC_ACK_PLAYER && answer.result == CROK)
                guest._id = answer.playerNo;
        }
        return nsNoMoreCallbacks;
    }

    int _computer;
    std::string _name;
    RefD<NetPool> _pool;
    RefD<NetPeer> _peer;
    NetChannel* _channel = nullptr;
    std::string _create;
    uint64_t _again = 0;
    int _id = -1;
};

struct Stage
{
    Script& script;
    std::unique_ptr<NetTranspServer> server;
    std::unique_ptr<NetTranspClient> client;
    std::unique_ptr<NetTranspSessionEnum> sessions;
    std::vector<int> players;
    std::vector<std::unique_ptr<Guest>> guests;
    int guestsSoFar = 0;
    // Where the client and the list are. Most often not where the server is, as in a game with
    // others.
    const int home;
    uint32_t contents = 0;
    std::string password;
    std::unordered_map<uint64_t, unsigned> idSeq;
    unsigned nextIdSeq = 0;

    unsigned Seq(bool isServer, DWORD id)
    {
        const uint64_t key = (static_cast<uint64_t>(isServer ? 1 : 0) << 32) | static_cast<uint32_t>(id);
        auto [it, inserted] = idSeq.emplace(key, 0);
        if (inserted)
            it->second = ++nextIdSeq;
        return it->second;
    }

    explicit Stage(Script& s) : script(s), home(s.Below(4) ? ClientComputer : ServerComputer) {}

    // Any player, or one that there is not.
    int Player()
    {
        const int pick = 1 + script.Byte(); // 0 are all
        return players.empty() || pick >= 240 ? pick : players[pick % players.size()];
    }

    std::string Message(int largest = 0)
    {
        size_t size = 0;
        const int kind = script.Byte();
        if (kind < 150)
            size = 1 + kind % 60;
        else if (kind < 220)
            size = 1 + script.Byte() * 2;
        else if (kind < 245)
            size = 480 + script.Byte() * 4; // around the size of a part
        else
            size = 1 + script.Byte() * 50;
        if (largest)
            size = std::min<size_t>(size, largest);
        std::string data;
        for (uint64_t bits = ++contents; data.size() < size;)
        {
            bits = Hash(bits);
            data.append(reinterpret_cast<const char*>(&bits), std::min<size_t>(8, size - data.size()));
        }
        return data;
    }

    // Not a real voice, but the server does not look.
    std::string Voice(int from)
    {
        const std::string sound = Message(300);
        std::string packet(VoNDataPacket::HEADER_SIZE + sound.size(), 0);
        reinterpret_cast<VoNDataPacket*>(packet.data())
            ->init(static_cast<uint32_t>(from), static_cast<VoNChatChannel>(script.Below(5)), contents * 320, 320,
                   static_cast<uint16_t>(sound.size()));
        memcpy(packet.data() + VoNDataPacket::HEADER_SIZE, sound.data(), sound.size());
        const int damage = script.Byte();
        if (damage < 40)
            packet[4 + damage % (packet.size() - 4)] ^= static_cast<char>(damage + 1);
        else if (damage < 60)
            packet.resize(damage % packet.size());
        return packet;
    }

    static MPVersionInfo Version(int actual, int required)
    {
        MPVersionInfo version{};
        version.versionActual = actual;
        version.versionRequired = required;
        strcpy(version.mod, "@one;@two");
        strcpy(version.versionTag, "tag");
        return version;
    }

    // Like the game, which deletes a server or client that could not start, and never has one
    // without a list of servers.
    void MakeServer()
    {
        FakeNet::On on(ServerComputer);
        const Settings settings(script);
        server.reset(CreateNetServer(settings.file));
        server->SetNetworkParams(settings.file);
        MPVersionInfo version = Version(200, 196);
        char host[64] = "";
        if (script.Flag())
            strcpy(host, script.Flag() ? "The %s server" : "Host");
        static const int most[] = {0, 0, 0, 0, 10, 100, 4, 2};
        password = script.Below(3) ? "secret" : "";
        const bool made = server->Init(Port, password.c_str(), host, most[script.Below(8)], "Session", "%s on %s",
                                       script.Flag() ? "Player" : "", version, script.Below(8) == 0, Magic);
        Note(
            Text("server %d port %d name '%s'", made, server->GetSessionPort(), (const char*)server->GetSessionName()));
        if (!made)
        {
            server.reset();
            return;
        }
        if (script.Below(8))
            Note(Text("server voice %d", server->InitVoice()));
        char url[128] = "";
        Note(Text("url %d '%s'", server->GetURL(url, sizeof(url)), url));
    }

    void MakeSessions()
    {
        FakeNet::On on(home);
        const Settings settings(script);
        sessions.reset(CreateNetSessionEnum(settings.file)); // the old one goes after the new one is there
        Note(Text("browser %d", sessions->Init(script.Below(8) ? Magic : 1)));
    }

    void MakeClient()
    {
        if (!sessions)
            MakeSessions();
        const bool here = home == ServerComputer;
        FakeNet::On on(home);
        const Settings settings(script);
        client.reset(CreateNetClient(settings.file));
        client->SetNetworkParams(settings.file);
        int port = script.Below(32) ? server ? server->GetSessionPort() : Port : Port + 1;
        MPVersionInfo version = Version(script.Below(16) ? 200 : 190, script.Below(16) ? 196 : 201);
        const char* address = here ? "" : script.Below(4) ? "10.0.0.1" : script.Below(4) ? "computer0" : "nowhere";
        const uint64_t start = FakeNet::Time();
        const ConnectResult result =
            client->Init(address, script.Below(16) ? password.c_str() : "wrong", here && script.Flag(), port,
                         script.Below(8) ? "Player" : "A player whose name is much longer than the packet has room for",
                         version, script.Below(16) ? Magic : 7);
        Note(Text("client %d port %d after %llu", result, port,
                  static_cast<unsigned long long>(FakeNet::Time() - start)));
        if (result != CROK)
            client.reset();
        else if (script.Below(4))
            Note(Text("client voice %d", client->InitVoice()));
    }

    static void ServerMessage(int from, char* data, int size, void*)
    {
        Note(Text("server gets from %d ", from) + Describe(data, size));
    }
    static void ServerRaw(int from, int magic, const char* data, int size, void*)
    {
        Note(Text("server gets raw %x from %d ", magic, from) + Describe(data, size));
    }
    static void ClientMessage(char* data, int size, void*) { Note("client gets " + Describe(data, size)); }
    static void ClientRaw(int magic, const char* data, int size, void*)
    {
        Note(Text("client gets raw %x ", magic) + Describe(data, size));
    }
    // The numbers of messages are only good for being compared with those that sending gave.
    static void Sent(DWORD id, bool arrived, void* who)
    {
        auto& ctx = *static_cast<std::pair<Stage*, const char*>*>(who);
        const bool isServer = ctx.second[0] == 's';
        Note(Text("%s sent %u: %d", ctx.second, ctx.first->Seq(isServer, id), arrived));
    }
    static void NewPlayer(int player, bool bot, const char* name, const char* mod, void* stage)
    {
        Note(Text("new player %d %d '%s' '%s'", player, bot, name, mod));
        static_cast<Stage*>(stage)->players.push_back(player);
    }
    static void PlayerGone(int player, void* stage)
    {
        Note(Text("player gone %d", player));
        std::erase(static_cast<Stage*>(stage)->players, player);
    }

    // What the game does in every picture.
    void Frame()
    {
        if (server)
        {
            server->ProcessPlayers(NewPlayer, PlayerGone, this);
            std::pair<Stage*, const char*> serverTag{this, "server"};
            server->ProcessSendComplete(Sent, &serverTag);
            server->ProcessRawMagicMessages(ServerRaw, nullptr);
            server->ProcessUserMessages(ServerMessage, nullptr);
        }
        if (client)
        {
            std::pair<Stage*, const char*> clientTag{this, "client"};
            client->ProcessSendComplete(Sent, &clientTag);
            client->ProcessRawMagicMessages(ClientRaw, nullptr);
            client->ProcessUserMessages(ClientMessage, nullptr);
        }
        for (const auto& guest : guests)
            guest->Step();
    }

    void Wait()
    {
        const int kind = script.Byte();
        const int frames = kind < 160 ? 1 + kind % 8 : kind < 250 ? 10 + kind % 32 : 400;
        const uint64_t length = (5 + script.Below(60)) * Millisecond;
        for (int i = 0; i < frames; i++)
        {
            FakeNet::Wait(length);
            Frame();
        }
    }

    void ServerSends()
    {
        // C++ does not survive sending to all when there is nobody.
        const bool all = script.Below(8) == 0 && !players.empty();
        const int to = all ? DPNID_ALL_PLAYERS_GROUP : Player();
        std::string data = Message();
        DWORD id = 0;
        const auto flags = static_cast<NetMsgFlags>(script.Below(8));
        const bool sent =
            server->SendMsg(to, reinterpret_cast<BYTE*>(data.data()), static_cast<int>(data.size()), id, flags);
        Note(Text("server sends %d %zu %d: %d %u", to, data.size(), flags, sent, sent ? Seq(true, id) : 0u));
    }

    void ClientSends()
    {
        std::string data = Message();
        DWORD id = 0;
        const auto flags = static_cast<NetMsgFlags>(script.Below(8));
        const bool sent =
            client->SendMsg(reinterpret_cast<BYTE*>(data.data()), static_cast<int>(data.size()), id, flags);
        Note(Text("client sends %zu %d: %d %u", data.size(), flags, sent, sent ? Seq(false, id) : 0u));
    }

    void GuestDoes()
    {
        const int what = script.Byte();
        if (guests.empty() || (what < 30 && guests.size() < 5))
        {
            if (server && guestsSoFar < 40)
                guests.push_back(std::make_unique<Guest>(guestsSoFar++, password, script));
            return;
        }
        const size_t which = script.Below(static_cast<int>(guests.size()));
        Guest& guest = *guests[which];
        if (what < 190)
        {
            static const int flags[] = {0, MSG_VIM_FLAG, MSG_VIM_FLAG, MSG_URGENT_FLAG | MSG_VIM_FLAG};
            if (guest.Id() >= 0)
                guest.Send(Message(1400), flags[what % 4], what % 8 == 0);
        }
        else if (what < 215)
        {
            if (guest.Id() >= 0)
                guest.Send(Voice(what % 5 ? guest.Id() : Player()), 0, true);
        }
        else if (what < 225)
            guest.ComesBack(static_cast<uint8_t>(100 + script.Below(100)));
        else if (what < 235)
            FakeNet::Cut(guest.Computer(), what % 2);
        else if (what < 245)
            guest.Goodbye();
        else
            guests.erase(guests.begin() + static_cast<int>(which));
    }

    void ServerDoes()
    {
        const int what = script.Below(24);
        const int player = Player();
        if (what < 6)
        {
            Note(Text("statistics %d '%s'", player, (const char*)server->GetStatistics(player)));
            int latency = -1, throughput = -1, count = -1, bytes = -1, sureCount = -1, sureBytes = -1;
            const bool known = server->GetConnectionInfo(player, latency, throughput);
            server->GetSendQueueInfo(player, count, bytes, sureCount, sureBytes);
            Note(Text("connection %d %d %d queue %d %d %d %d age %a", known, latency, throughput, count, bytes,
                      sureCount, sureBytes, server->GetLastMsgAgeReliable(player)));
        }
        else if (what < 9)
        {
            AutoArray<int, MemAllocSA> to;
            for (int i = script.Below(5); i > 0; i--)
                to.Add(Player());
            server->SetTransmitTargets(player, to, script.Below(6));
        }
        else if (what < 11)
        {
            AutoArray<int, MemAllocSA> to;
            server->GetTransmitTargets(player, to);
            std::string text = "voice goes to";
            for (int i = 0; i < to.Size(); i++)
                text += Text(" %d", to[i]);
            Note(text);
        }
        else if (what < 13)
            server->UpdateSessionDescription(script.Below(12), script.Flag() ? "A mission" : Message(80).c_str());
        else if (what < 14)
            server->KickOff(player, static_cast<NetTerminationReason>(script.Below(7)));
        else if (what < 16)
        {
            char address[64] = "";
            const bool known = server->GetPlayerHostIP(player, address, 4 + script.Below(60));
            Note(
                Text("host of %d: '%s' %d '%s'", player, (const char*)server->GetPlayerHostIP(player), known, address));
        }
        else if (what < 19)
        {
            std::string data = Message(1500);
            const bool sent = server->SendRawMagic(player, static_cast<int>(script.Bits()),
                                                   reinterpret_cast<BYTE*>(data.data()), static_cast<int>(data.size()));
            Note(Text("server sends raw %d", sent));
        }
        else if (what < 20)
            server->CancelAllMessages();
        else if (what < 21)
            server->RemoveUserMessages();
        else if (what < 22)
            server->RemoveSendComplete();
        else if (what < 23)
            server->ProcessVoicePlayers(
                [](int from, void*)
                {
                    Note(Text("voice player %d", from));
                    return true;
                },
                nullptr);
        else
            server->RemoveVoicePlayers();
    }

    void ClientDoes()
    {
        const int what = script.Below(28);
        if (what < 8)
        {
            Note(Text("client statistics '%s'", (const char*)client->GetStatistics()));
            int latency = -1, throughput = -1, count = -1, bytes = -1, sureCount = -1, sureBytes = -1;
            const bool known = client->GetConnectionInfo(latency, throughput);
            client->GetSendQueueInfo(count, bytes, sureCount, sureBytes);
            Note(Text("client connection %d %d %d queue %d %d %d %d age %a %a", known, latency, throughput, count,
                      bytes, sureCount, sureBytes, client->GetLastMsgAge(), client->GetLastMsgAgeReported()));
        }
        else if (what < 10)
            client->LastMsgAgeReported();
        else if (what < 14)
            Note(Text("client ended %d %d", client->IsSessionTerminated(), client->GetWhySessionTerminated()));
        else if (what < 17)
        {
            std::string data = Message(1500);
            const bool sent = client->SendRawMagic(static_cast<int>(script.Bits()),
                                                   reinterpret_cast<BYTE*>(data.data()), static_cast<int>(data.size()));
            Note(Text("client sends raw %d", sent));
        }
        else if (what < 21)
        {
            std::string data = Voice(Player());
            DWORD id;
            client->SendMsg(reinterpret_cast<BYTE*>(data.data()), static_cast<int>(data.size()), id, NMFHighPriority);
        }
        else if (what < 22)
            client->RemoveUserMessages();
        else if (what < 23)
            client->RemoveSendComplete();
        else if (what < 24)
            client->FreeMemory();
        else if (what < 25)
            client->SetVoiceChannel(script.Below(6));
        else if (what < 26)
            client->SetVoiceTransmit(script.Flag());
        else if (what < 27)
            Note(Text("test tone %d", client->SendVoiceTestTone(script.Below(12), 100 * script.Byte())));
        else
        {
            AutoArray<NetVoiceSpeakerInfo, MemAllocSA> speakers;
            client->GetVoiceSpeakers(speakers);
            Note(Text("recording %d health %d playing %d speakers %d", client->IsVoiceRecording(),
                      client->GetVoiceTransmitHealth(), client->IsVoicePlaying(Player()), speakers.Size()));
        }
    }

    void Browse()
    {
        const int what = script.Below(16);
        if (!sessions || what == 0)
        {
            MakeSessions();
            return;
        }
        FakeNet::On on(home);
        if (what < 6)
        {
            AutoArray<RemoteHostAddress> hosts;
            for (int i = script.Below(3); i > 0; i--)
            {
                RemoteHostAddress& host = hosts[hosts.Add()];
                host.ip = script.Flag() ? "10.0.0.1" : "10.0.0.77:2310";
                host.port = Port;
            }
            static const char* const where[] = {"", "", "10.0.0.1", "computer0:2302", "nowhere"};
            const bool asked = sessions->StartEnumHosts(where[script.Below(5)], Port, script.Flag() ? &hosts : nullptr);
            Note(Text("asks %d running %d", asked, sessions->RunningEnumHosts()));
        }
        else if (what < 7)
            sessions->StopEnumHosts();
        else if (what < 11)
        {
            // A server that somebody else has written.
            SessionPacket packet{};
            const uint64_t random = Hash(script.Bits());
            for (size_t i = 0; i < sizeof(packet); i++)
                reinterpret_cast<uint8_t*>(&packet)[i] = static_cast<uint8_t>(Hash(random, i) % 96 + 32);
            packet.magic = MAGIC_ENUM_RESPONSE;
            packet.request = script.Below(30);
            // With a text that has no end now and then.
            if (random % 4)
                packet.name[random / 4 % 200] = packet.mission[7] = packet.mod[9] = packet.versionTag[3] = 0;
            static const size_t sizes[] = {SESSION_PACKET_4, SESSION_PACKET_3, SESSION_PACKET_2, SESSION_PACKET_1, 9};
            std::string data(sizeof(MsgHeader), 0);
            auto& header = *reinterpret_cast<MsgHeader*>(data.data());
            header.flags = MSG_TO_BCAST_FLAG | MSG_MAGIC_FLAG;
            header.serial = script.Byte();
            data.append(reinterpret_cast<const char*>(&packet), sizes[script.Below(5)]);
            FakeNet::Inject(FakeNet::Address(100) + script.Below(40), Port, FakeNet::Address(home), Port + 2,
                            FakeNet::Sign(data));
        }
        else
        {
            Note(Text("knows %d", sessions->NSessions()));
            AutoArray<SessionInfo> found;
            sessions->GetSessions(found);
            for (int i = 0; i < found.Size(); i++)
            {
                const SessionInfo& info = found[i];
                Note(Text("'%s' '%s' %u %d %d %d '%s' %d %d %d/%d '%s' %d '%s'", (const char*)info.guid,
                          (const char*)info.name, static_cast<unsigned>(info.lastTime), info.actualVersion,
                          info.requiredVersion, info.password, (const char*)info.mission, info.gameState, info.ping,
                          info.numPlayers, info.maxPlayers, (const char*)info.mod, info.equalModRequired,
                          (const char*)info.versionTag));
            }
        }
    }

    void Weather(bool rough, bool hostile)
    {
        FakeNet::Conditions& now = FakeNet::Now();
        static const uint32_t latencies[] = {0, 200, 5000, 20000, 60000, 150000, 400000, 1500000};
        now.latency = latencies[script.Below(rough ? 8 : 6)];
        if (!rough)
            return;
        static const int chances[] = {0, 0, 2, 10, 30, 100, 200, 256};
        static const uint32_t bandwidths[] = {0, 0, 0, 2000, 7000, 30000, 100000, 1000000};
        now.lost = chances[script.Below(8)];
        now.doubled = chances[script.Below(7)];
        now.damaged = chances[script.Below(5)];
        now.late = chances[script.Below(5)];
        now.unsent = chances[script.Below(4)];
        now.jitter = latencies[script.Below(7)];
        now.bandwidth = bandwidths[script.Below(8)];
        now.stall = script.Below(3) ? 0 : 300000;
        if (hostile)
            now.forged = chances[1 + script.Below(5)];
    }

    // Somebody who sends what he likes.
    void Attack()
    {
        const uint64_t random = Hash(script.Bits());
        const int from[] = {ServerComputer, home, FirstGuest, FirstGuest + 1, 60};
        const int count = 1 + script.Below(20);
        const uint32_t sender = FakeNet::Address(from[script.Below(5)]);
        const uint16_t port = script.Flag() ? Port : Port + 2;
        for (int i = 0; i < count; i++)
        {
            const bool toServer = Hash(random, i, 1) % 2;
            FakeNet::Inject(sender, port, FakeNet::Address(toServer ? ServerComputer : home),
                            toServer ? Port : Port + 2, FakeNet::Forge(Hash(random, i)));
        }
    }

    void Step(bool rough, bool hostile)
    {
        const int step = script.Byte();
        if (step < 60)
            Wait();
        else if (step < 100 && server)
            ServerSends();
        else if (step < 140 && client)
            ClientSends();
        else if (step < 175)
            GuestDoes();
        else if (step < 200 && server)
            ServerDoes();
        else if (step < 225 && client)
            ClientDoes();
        else if (step < 238)
            Browse();
        else if (step < 243)
            Weather(rough, hostile);
        else if (step < 246)
            FakeNet::Cut(home, step == 243);
        else if (step < 248)
        {
            Note("client away");
            client.reset();
            if (step == 247)
                MakeClient();
        }
        else if (step == 248)
        {
            Note("server away");
            players.clear();
            server.reset();
            MakeServer();
        }
        else if (hostile)
            Attack();
        else
            Wait();
    }
};

void Play(const Oracle::Input& in, Oracle::Dump& out, bool rough, bool hostile)
{
    setenv("POSEIDON_TEST", "1", 1); // no log on the screen
    static Foundation::LoggingSystem logging;
    logging.Initialize();
    static StageApplication app;
    SetNetworkPort(Port);

    Script script(in.data);
    // Also where numbers of 32 bits start again, which happens every 49 days and every 71 minutes.
    static const uint64_t starts[] = {1790000000ull * Second, 408000ull * (1ull << 32) * Millisecond - 9 * Second,
                                      500000ull * (1ull << 32) - 7 * Second};
    FakeNet::Start(out, starts[script.Below(3)]);
    FakeNet::Now().seed = script.Bits();
    ENGINE_CONFIG.doCreateDedicatedServer = script.Below(4) == 0;
    for (int i = script.Below(8) ? 0 : script.Below(16); i > 0; i--)
        FakeNet::Occupy(ServerComputer, Port + 12 * (i - 1));

    Stage stage(script);
    if (script.Below(4) == 0)
        stage.Weather(rough, hostile);
    if (script.Below(16))
        stage.MakeServer();
    if (script.Below(8))
        stage.MakeClient();
    stage.Weather(rough, hostile);
    const uint64_t end = FakeNet::Time() + 120 * Second;
    while (!script.Done() && FakeNet::Time() < end)
    {
        stage.Step(rough, hostile);
        stage.Frame();
    }
    Note("the end");
    stage.guests.clear();
    if (script.Flag())
        stage.server.reset();
    stage.client.reset();
    stage.server.reset();
    stage.sessions.reset();
    Note(Text("errors %d", Foundation::LoggingSystem::GetErrorCount() > 0));
}
} // namespace

ORACLE_OP(net_calm)
{
    Play(in, out, false, false);
}

ORACLE_OP(net_rough)
{
    Play(in, out, true, false);
}

ORACLE_OP(net_hostile)
{
    Play(in, out, true, true);
}
