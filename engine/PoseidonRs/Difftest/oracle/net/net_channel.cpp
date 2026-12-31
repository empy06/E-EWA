// Peers with their channels, without sessions, over the fake network. Up to four computers talk to
// each other. Built with POSEIDON_USE_RUST, some of them run poseidon_net::channel and the others
// the original C++, so that both also show whether they understand each other.

#include "FakeNet.hpp"

#include "../ops/audio_script.hpp"

#include <Poseidon/Foundation/Containers/Bitmask.hpp>
#include <Poseidon/Foundation/Logging/Logging.hpp>
#include <Poseidon/Network/Legacy/NetChannel.hpp>
#include <Poseidon/Network/Legacy/NetMessage.hpp>
#include <Poseidon/Network/Legacy/NetPeer.hpp>
#include <Poseidon/Network/Legacy/PeerFactory.hpp>
#if POSEIDON_USE_RUST
#include <Poseidon/Network/Legacy/UdpPort.hpp>
#endif

#include <algorithm>
#include <arpa/inet.h>
#include <cstdarg>
#include <deque>
#include <map>
#include <memory>
#include <vector>

using namespace Poseidon;
using namespace Poseidon::Foundation;
using FakeNet::Describe;
using FakeNet::Hash;
using FakeNet::Note;

namespace
{
constexpr int FirstPort = 2302;
constexpr uint64_t Second = 1000000;

__attribute__((format(printf, 1, 2))) std::string Text(const char* format, ...)
{
    char text[1024];
    va_list arguments;
    va_start(arguments, format);
    vsnprintf(text, sizeof(text), format, arguments);
    va_end(arguments);
    return text;
}

struct Place
{
    uint32_t ip = 0;
    uint16_t port = 0;
};

struct Outgoing
{
    std::string data;
    int flags = 0;
    Place to; // only on channel 0
    bool inOrder = false;
    bool urgent = false;
    uint64_t timeout = 0;
    uint64_t tag = 0; // 0 for none
};

// What a message that arrives makes its receiver do, by its first byte.
enum Reaction
{
    Answer = 1, // on a new channel, if there is none
    AnswerAll,  // on the channel for broadcasts
    ComeBack,   // the sender is somebody that we know already
    Check,
    Sleep,
    Leave,
    Reactions
};
// Tags from here on close the channel once the message is sent.
constexpr uint64_t LastWords = 1000000;

// One peer. Channels have numbers from 1 on; 0 is the one for broadcasts.
class End
{
  public:
    explicit End(int computer) : _name(1, static_cast<char>('a' + computer)) {}
    virtual ~End() = default;

    virtual uint16_t Port() const = 0;
    virtual unsigned MaxData() const = 0;
    virtual int Create(Place other) = 0; // 0 if there is one already
    virtual int Find(Place other) = 0;
    virtual bool Reconnect(int channel, Place other) = 0;
    virtual void Close(int channel) = 0;
    virtual void CheckChannel(int channel) = 0;
    virtual void Send(int channel, const Outgoing& message) = 0;
    virtual void CancelAll() = 0;
    virtual void Finish() = 0;
    virtual Place Other(int channel) = 0;
    virtual std::string State(int channel) = 0;
    virtual uint64_t TimeOf(int channel, uint32_t serial) = 0;
    virtual std::string LateStatus() = 0; // of the messages that were reported last

    std::vector<int> channels; // that are open, without 0

    void Forget(int channel) { std::erase(channels, channel); }
    int Open(Place other)
    {
        const int channel = Create(other);
        if (channel)
            channels.push_back(channel);
        Note(_name + Text(" opens %08x:%d: %d", other.ip, other.port, channel));
        return channel;
    }

    // Closes everything. The peer does not know channels that lost their place to another, so they
    // stay open. Half of them are closed afterwards, and the others when this is deleted.
    void Shut()
    {
        std::vector<int> lost;
        for (const int channel : channels)
        {
            if (Find(Other(channel)) != channel)
                lost.push_back(channel);
        }
        Finish();
        Note(_name + Text(" has %d channels left", static_cast<int>(lost.size())));
        for (size_t i = 0; i < lost.size(); i++)
        {
            Note(_name + Text(" %d ", lost[i]) + State(lost[i]));
            Outgoing message;
            message.data = "late";
            message.tag = LastWords - 1;
            Send(lost[i], message);
            if (i % 2 == 0)
                Close(lost[i]);
        }
        channels.clear();
    }

    uint64_t lastSent[2] = {}; // when the last message with a tag was sent: with channel 0, others

  protected:
    void Received(int channel, Place from, unsigned flags, unsigned serial, uint64_t time, const void* data,
                  size_t size)
    {
        Note(_name +
             Text(" gets on %d from %08x:%d: %04x %u at %llu ", channel, from.ip, from.port, flags, serial,
                  static_cast<unsigned long long>(time)) +
             Describe(data, size));
        if (size < 2)
            return;
        const auto* bytes = static_cast<const uint8_t*>(data);
        Outgoing answer;
        answer.data = Text("%c%c for %u", 0, bytes[1], serial);
        answer.to = from;
        switch (bytes[0])
        {
            case Answer:
                if (!channel)
                {
                    channel = Find(from);
                    if (!channel)
                        channel = Open(from);
                }
                answer.flags = bytes[1] % 2 ? MSG_VIM_FLAG : 0;
                answer.inOrder = bytes[1] % 4 == 1;
                answer.urgent = bytes[1] % 8 < 3;
                if (channel)
                    Send(channel, answer);
                break;
            case AnswerAll:
                answer.flags = bytes[1] % 2 ? MSG_FROM_BCAST_FLAG : MSG_TO_BCAST_FLAG;
                Send(0, answer);
                break;
            case ComeBack:
                if (!channels.empty())
                {
                    channel = channels[bytes[1] % channels.size()];
                    Note(_name + Text(" reconnects %d: %d", channel, Reconnect(channel, from)));
                    CheckChannel(channel);
                }
                break;
            case Check:
                if (channel)
                    CheckChannel(channel);
                break;
            case Sleep:
                sleepMs(bytes[1] % 100);
                break;
            case Leave:
                if (channel)
                {
                    Forget(channel);
                    Close(channel);
                }
                break;
        }
    }
    void Sent(int channel, uint64_t tag, int status, bool wasSent, unsigned serial)
    {
        const uint64_t time = status >= 2 && status <= 4 ? TimeOf(channel, serial) : 0;
        if (time)
            lastSent[channel != 0] = time;
        Note(_name + Text(" sent %llu on %d: %d %d %u at %llu", static_cast<unsigned long long>(tag), channel, status,
                          wasSent, serial, static_cast<unsigned long long>(time)));
        if (tag >= LastWords && status != 7)
        {
            Forget(channel);
            Close(channel);
        }
    }
    static std::string Describe(const void* data, size_t size) { return FakeNet::Describe(data, size); }

    std::string _name;
};

class LegacyEnd : public End
{
    struct Hook
    {
        LegacyEnd* end;
        int channel;
        uint64_t tag;
    };

  public:
    LegacyEnd(int computer, BitMask& ports) : End(computer)
    {
        _pool = new NetPool(new PeerChannelFactoryUDP, nullptr, nullptr);
        _peer = _pool->createPeer(&ports);
        if (_peer)
        {
            _port = _peer->getPort();
            Add(0, _peer->getBroadcastChannel());
        }
    }
    ~LegacyEnd() override
    {
        if (!_peer)
            return;
        LegacyEnd::Finish();
        // As deleting them does, but in a certain order, and while there still is a peer.
        for (const auto& [number, channel] : _channels)
            channel->close();
    }

    bool Good() const { return _peer.NotNull(); }
    uint16_t Port() const override { return _port; }
    unsigned MaxData() const override { return _peer->maxMessageData(); }
    int Create(Place other) override
    {
        sockaddr_in address = Address(other);
        NetChannel* channel = _pool->createChannel(address, _peer);
        if (!channel)
            return 0;
        Add(++_last, channel);
        return _last;
    }
    int Find(Place other) override
    {
        NetChannel* found = _peer->findChannel(Address(other));
        for (const auto& [number, channel] : _channels)
        {
            if (found && channel.GetRef() == found)
                return number;
        }
        return 0;
    }
    bool Reconnect(int channel, Place other) override
    {
        sockaddr_in address = Address(other);
        return _channels[channel]->reconnect(address) == nsOK;
    }
    void Close(int channel) override
    {
        const RefD<NetChannel> gone = _channels[channel];
        _channels.erase(channel);
        _pool->deleteChannel(gone);
    }
    void CheckChannel(int channel) override
    {
        if (const auto found = _channels.find(channel); found != _channels.end())
            found->second->checkConnectivity(0);
    }
    void Send(int channel, const Outgoing& out) override
    {
        if (!_channels.count(channel))
            return;
        const unsigned size = static_cast<unsigned>(out.data.size());
        Ref<NetMessage> message = NetMessagePool::pool()->newMessage(size, _channels[channel]);
        message->setFlags(MSG_ALL_FLAGS, static_cast<unsigned16>(out.flags));
        if (out.inOrder)
            message->setOrderedPrevious();
        if (out.tag)
        {
            _hooks.push_back({this, channel, out.tag});
            message->setCallback(OnSent, nsOutputSent, &_hooks.back());
        }
        if (out.timeout)
            message->setSendTimeout(out.timeout);
        message->setData(reinterpret_cast<unsigned8*>(const_cast<char*>(out.data.data())), size);
        if (!channel)
        {
            sockaddr_in to = Address(out.to);
            message->setDistant(to);
        }
        message->send(out.urgent);
    }
    void CancelAll() override { _peer->cancelAllMessages(); }
    void Finish() override { _pool->deletePeer(_peer); }
    Place Other(int channel) override
    {
        sockaddr_in address;
        _channels[channel]->getDistantAddress(address);
        return {ADDR(address), PORT(address)};
    }
    std::string State(int number) override
    {
        NetChannel& channel = *_channels[number];
        const Place other = Other(number);
        unsigned last = 0, best = 0;
        const unsigned average = channel.getLatency(&last, &best);
        EnhancedBWInfo band{};
        const unsigned output = channel.getOutputBandWidth(&band);
        int count = 0, bytes = 0, sureCount = 0, sureBytes = 0;
        channel.getOutputQueueStatistics(count, bytes, sureCount, sureBytes);
        ChannelStatistics statistics{};
        channel.getInternalStatistics(statistics);
        return Text("%08x:%d latency %u %u %u band %u %u %u %u %u %u grow %d %d %d queue %d %d %d %d waiting %u %u %u "
                    "lost %u of %u last %llu dropped %d",
                    other.ip, other.port, average, last, best, output, band.actBW, band.goodBW, band.sentBW, band.outRB,
                    band.inRB, band.growMode, band.growModeLost, band.growModePing, count, bytes, sureCount, sureBytes,
                    statistics.revisitedNo, statistics.revisitedAveAge, statistics.revisitedMaxAge, statistics.ackLost,
                    statistics.ackTotal, static_cast<unsigned long long>(channel.getLastMessageArrival()),
                    channel.dropped());
    }
    uint64_t TimeOf(int channel, uint32_t serial) override { return _channels[channel]->getMessageTime(serial); }
    std::string LateStatus() override
    {
        std::string text;
        for (const auto& message : _sent)
            text += Text(" %d/%d/%u", Status(message->getStatus()), message->wasSent(), message->getSerial());
        return text;
    }

  private:
    static sockaddr_in Address(Place place)
    {
        sockaddr_in address{};
        address.sin_family = AF_INET;
        address.sin_addr.s_addr = htonl(place.ip);
        address.sin_port = htons(place.port);
        return address;
    }
    // As the numbers of poseidon_net::channel::Status.
    static int Status(NetStatus status)
    {
        static const std::map<NetStatus, int> numbers = {{nsInvalidMessage, 0}, {nsOutputPending, 1}, {nsOutputSent, 2},
                                                         {nsOutputTimeout, 3},  {nsError, 4},         {nsOutputAck, 5},
                                                         {nsOutputObsolete, 6}, {nsCancel, 7}};
        const auto found = numbers.find(status);
        return found == numbers.end() ? 100 + status : found->second;
    }
    void Add(int number, NetChannel* channel)
    {
        _hooks.push_back({this, number, 0});
        channel->setProcessRoutine(OnReceived, &_hooks.back());
        _channels[number] = channel;
    }
    static NetStatus OnReceived(NetMessage* message, NetStatus, void* data)
    {
        const Hook& hook = *static_cast<Hook*>(data);
        sockaddr_in from;
        message->getDistant(from);
        hook.end->Received(hook.channel, {ADDR(from), PORT(from)}, message->getFlags(), message->getSerial(),
                           message->getTime(), message->getData(), message->getLength());
        return nsNoMoreCallbacks;
    }
    static NetStatus OnSent(NetMessage* message, NetStatus status, void* data)
    {
        const Hook& hook = *static_cast<Hook*>(data);
        hook.end->_sent.push_back(message);
        if (hook.end->_sent.size() > 20)
            hook.end->_sent.pop_front();
        hook.end->Sent(hook.channel, hook.tag, Status(status), message->wasSent(), message->getSerial());
        return nsNoMoreCallbacks;
    }

    RefD<NetPool> _pool;
    RefD<NetPeer> _peer;
    uint16_t _port = 0;
    std::map<int, RefD<NetChannel>> _channels;
    int _last = 0;
    std::deque<Hook> _hooks; // stay where they are
    std::deque<Ref<NetMessage>> _sent;
};

#if POSEIDON_USE_RUST
class RustEnd : public End
{
    using Progress = std::unique_ptr<prs_net_progress, decltype(&prs_net_progress_free)>;

  public:
    RustEnd(int computer, BitMask& ports) : End(computer), _udp(Rust::UdpPort::Open(ports))
    {
        if (_udp)
        {
            const prs_net_udp udp = _udp->Calls();
            const prs_net_owner owner = {this, OnReceived, OnSent};
            _peer = prs_net_peer_open(&udp, &owner);
            prs_net_peer_start(_peer);
        }
    }
    ~RustEnd() override
    {
        if (_peer)
            prs_net_peer_free(_peer);
    }

    bool Good() const { return _peer; }
    uint16_t Port() const override { return _udp->Port(); }
    unsigned MaxData() const override { return prs_net_max_message_data(_peer); }
    int Create(Place other) override { return static_cast<int>(prs_net_create_channel(_peer, Address(other))); }
    int Find(Place other) override { return static_cast<int>(prs_net_find_channel(_peer, Address(other))); }
    bool Reconnect(int channel, Place other) override { return prs_net_reconnect(_peer, channel, Address(other)); }
    void Close(int channel) override { prs_net_close_channel(_peer, channel); }
    void CheckChannel(int channel) override { prs_net_check_channel(_peer, channel); }
    void Send(int channel, const Outgoing& out) override
    {
        const prs_net_outgoing message = {reinterpret_cast<const uint8_t*>(out.data.data()),
                                          out.data.size(),
                                          out.timeout,
                                          out.tag,
                                          Address(out.to),
                                          static_cast<uint16_t>(out.flags),
                                          out.inOrder,
                                          out.urgent,
                                          out.tag != 0};
        prs_net_send(_peer, channel, &message);
    }
    void CancelAll() override { prs_net_peer_cancel_all(_peer); }
    void Finish() override { prs_net_peer_close(_peer); }
    Place Other(int channel) override
    {
        prs_net_state state{};
        prs_net_channel_state(_peer, channel, &state);
        return {state.address.ip, state.address.port};
    }
    std::string State(int channel) override
    {
        prs_net_state s{};
        prs_net_channel_state(_peer, channel, &s);
        return Text("%08x:%d latency %u %u %u band %u %u %u %u %u %u grow %d %d %d queue %d %d %d %d waiting %u %u %u "
                    "lost %u of %u last %llu dropped %d",
                    s.address.ip, s.address.port, s.latency.average, s.latency.last, s.latency.best, s.bandwidth.output,
                    s.bandwidth.acknowledged, s.bandwidth.good, s.bandwidth.sent, s.bandwidth.measured_out,
                    s.bandwidth.measured_in, s.bandwidth.grow, s.bandwidth.grow_lost, s.bandwidth.grow_ping,
                    static_cast<int>(s.queue.messages), static_cast<int>(s.queue.bytes),
                    static_cast<int>(s.queue.vim_messages), static_cast<int>(s.queue.vim_bytes), s.statistics.waiting,
                    s.statistics.average_age, s.statistics.max_age, s.statistics.ack_lost, s.statistics.ack_total,
                    static_cast<unsigned long long>(s.last_arrival), s.dropped);
    }
    uint64_t TimeOf(int channel, uint32_t serial) override { return prs_net_time_of(_peer, channel, serial); }
    std::string LateStatus() override
    {
        std::string text;
        for (const auto& it : _sent)
            text += Text(" %d/%d/%u", prs_net_progress_status(it.get()), prs_net_progress_was_sent(it.get()),
                         prs_net_progress_serial(it.get()));
        return text;
    }

  private:
    static prs_net_address Address(Place place) { return {place.ip, place.port}; }
    static void OnReceived(void* context, uint32_t channel, const prs_net_message* it)
    {
        static_cast<RustEnd*>(context)->Received(static_cast<int>(channel), {it->from.ip, it->from.port}, it->flags,
                                                 it->serial, it->time, it->data, it->size);
    }
    static void OnSent(void* context, uint32_t channel, uint64_t tag, int32_t status, prs_net_progress* progress)
    {
        auto& self = *static_cast<RustEnd*>(context);
        const bool wasSent = prs_net_progress_was_sent(progress);
        const uint32_t serial = prs_net_progress_serial(progress);
        self._sent.emplace_back(progress, prs_net_progress_free);
        if (self._sent.size() > 20)
            self._sent.pop_front();
        self.Sent(static_cast<int>(channel), tag, status, wasSent, serial);
    }

    std::unique_ptr<Rust::UdpPort> _udp;
    prs_net_peer* _peer = nullptr;
    std::deque<Progress> _sent;
};
#endif

struct Stage
{
    Script& script;
    std::vector<std::unique_ptr<End>> ends;
    int inRust; // a bit for each computer
    uint32_t contents = 0;
    uint64_t tag = 0;
    uint32_t crowdSerial = 100, crowdCount = 0;
    int closed = 0;
    NetworkParams params = defaultNetworkParams;

    explicit Stage(Script& s) : script(s), ends(2 + s.Below(3)), inRust(s.Byte())
    {
        for (int i = script.Flag() ? script.Below(6) : 0; i > 0; i--)
            Tune();
        UseParams();
    }

    // Settings that the game's settings file can have, one at a time.
    void Tune()
    {
        static const struct
        {
            unsigned NetworkParams::*what;
            unsigned values[4];
        } numbers[] = {
            {&NetworkParams::maxPacketSize, {1400, 600, 300, 1490}},
            {&NetworkParams::initBandwidth, {4000, 20000, 500, 200000}},
            {&NetworkParams::minBandwidth, {600, 100, 4000, 20000}},
            {&NetworkParams::maxBandwidth, {2000000, 8000, 50000, 100000000}},
            {&NetworkParams::minActivity, {400, 0, 5000, 100000}},
            {&NetworkParams::initLatency, {0, 30000, 500000, 1}},
            {&NetworkParams::dropGap, {90, 10, 20, 5000}},
            {&NetworkParams::ackTimeoutA, {3, 1, 2, 6}},
            {&NetworkParams::ackTimeoutB, {400000, 50000, 1000, 900000}},
            {&NetworkParams::ackRedundancy, {2, 0, 1, 255}},
            {&NetworkParams::outWindow, {3000000, 500000, 100000, 9000000}},
            {&NetworkParams::ackWindow, {3000000, 500000, 100000, 9000000}},
            {&NetworkParams::ackWindow, {9000000, 20000000, 4000000, 6000000}},
            {&NetworkParams::maxChannelBitMask, {65536, 64, 4200, 5000}},
            {&NetworkParams::maxOutputAckMask, {400, 32, 64, 1000}},
            {&NetworkParams::minAckHistory, {15, 1, 5, 60}},
            {&NetworkParams::minLatencyUpdate, {6000000, 100000, 1000000, 0}},
        };
        static const struct
        {
            float NetworkParams::*what;
            float values[4];
        } factors[] = {
            {&NetworkParams::minLatencyMul, {1.04f, 1.5f, 1.0f, 0.5f}},
            {&NetworkParams::minLatencyAdd, {1000.f, 0.f, 50000.f, 1.5f}},
            {&NetworkParams::goodAckBandFade, {0.98f, 0.5f, 1.0f, 0.75f}},
            {&NetworkParams::lostLatencyMul, {2.5f, 1.0f, 0.0f, 9.0f}},
            {&NetworkParams::lostLatencyAdd, {150000.f, 0.f, 20000.f, 1000000.f}},
            {&NetworkParams::maxDropouts, {0.15f, 0.5f, 0.01f, 0.3f}},
            {&NetworkParams::latencyOverMul, {2.2f, 1.0f, 5.0f, 1.3f}},
            {&NetworkParams::latencyOkAdd, {10000.f, 0.f, 100000.f, 300.f}},
            {&NetworkParams::maxBandOverGood, {1.4f, 1.0f, 3.0f, 1.21f}},
            {&NetworkParams::safeMaxBandOverGood, {1.2f, 1.0f, 2.0f, 1.39f}},
        };
        const int which = script.Below(static_cast<int>(std::size(numbers) + std::size(factors)) + 2);
        const int value = script.Below(4);
        if (which < static_cast<int>(std::size(numbers)))
            params.*numbers[which].what = numbers[which].values[value];
        else if (const size_t rest = which - std::size(numbers); rest < std::size(factors))
            params.*factors[rest].what = factors[rest].values[value];
        else
            params.grow[script.Below(6)] = {0.8f + static_cast<float>(script.Below(8)) * 0.1f, 25.f * value};
    }

    // They are for all computers in this process, and for both languages.
    void UseParams()
    {
        NetChannelBasic::setGlobalNetworkParams(params);
#if POSEIDON_USE_RUST
        prs_net_set_params(&params);
#endif
    }

    void Open(int computer)
    {
        FakeNet::On on(computer);
        BitMask ports;
        const int kind = script.Below(8);
        if (kind == 0)
            ports.on(0);
        for (int i = 0; kind && i < 1 + kind % 3; i++)
            ports.on(FirstPort + 12 * i);
        std::unique_ptr<End>& end = ends[computer];
#if POSEIDON_USE_RUST
        if (inRust >> computer & 1)
        {
            auto made = std::make_unique<RustEnd>(computer, ports);
            if (made->Good())
                end = std::move(made);
        }
        else
#endif
        {
            auto made = std::make_unique<LegacyEnd>(computer, ports);
            if (made->Good())
                end = std::move(made);
        }
        Note(Text("%c is open: %d %u", 'a' + computer, end ? end->Port() : -1, end ? end->MaxData() : 0));
    }

    void Close(int computer)
    {
        if (!ends[computer])
            return;
        Note(Text("%c is closed", 'a' + computer));
        FakeNet::On on(computer);
        End& end = *ends[computer];
        if (++closed % 2 && end.channels.size() > 1)
        {
            // Some of them lose their place, with messages that are not sent yet.
            const Place taken = end.Other(end.channels[0]);
            for (size_t i = 0; i < end.channels.size(); i++)
            {
                if (i)
                    Note(Text("%d moves: %d", end.channels[i], end.Reconnect(end.channels[i], taken)));
                Outgoing message;
                message.data = "last";
                for (const int flags : {0, MSG_VIM_FLAG})
                {
                    message.flags = flags;
                    message.tag = ++tag;
                    end.Send(end.channels[i], message);
                }
            }
        }
        end.Shut();
        Note("late" + ends[computer]->LateStatus());
        ends[computer].reset();
    }

    Place Of(int computer) const
    {
        const uint16_t port = ends[computer] ? ends[computer]->Port() : FirstPort;
        return {FakeNet::Address(computer), port};
    }

    int Computer() { return script.Below(static_cast<int>(ends.size())); }

    std::string Data()
    {
        const int kind = script.Byte();
        size_t size = kind < 30    ? kind / 10
                      : kind < 180 ? kind - 30
                      : kind < 240 ? script.Byte() * 5
                                   : 1200 + script.Byte() * 2; // around the largest that there is
        std::string data;
        for (uint64_t bits = ++contents; data.size() < size;)
        {
            bits = Hash(bits);
            data.append(reinterpret_cast<const char*>(&bits), std::min<size_t>(8, size - data.size()));
        }
        if (!data.empty())
        {
            const int reaction = script.Byte();
            const bool rare = reaction >= Sleep && reaction < Reactions && script.Below(4);
            data[0] = static_cast<char>(reaction < 90 ? Answer : rare ? 0 : reaction - 90);
        }
        return data;
    }

    void Sends(End& end, int computer)
    {
        static const int kinds[] = {0,
                                    0,
                                    0,
                                    MSG_VIM_FLAG,
                                    MSG_VIM_FLAG,
                                    MSG_VIM_FLAG | MSG_URGENT_FLAG,
                                    MSG_URGENT_FLAG,
                                    MSG_VIM_FLAG | MSG_PART_FLAG | MSG_CLOSING_FLAG,
                                    MSG_TO_BCAST_FLAG | 1,
                                    MSG_VIM_FLAG | MSG_TO_BCAST_FLAG,
                                    MSG_FROM_BCAST_FLAG | 1,
                                    MSG_INSTANT_FLAG,
                                    MSG_VIM_FLAG | MSG_INSTANT_FLAG};
        const int kind = script.Byte();
        Outgoing message;
        message.flags = kind < 250 ? kinds[kind % std::size(kinds)] : static_cast<int>(script.Bits() & 0xffff);
        const int how = script.Byte();
        message.inOrder = message.flags & MSG_VIM_FLAG ? how % 8 != 0 : how % 8 == 0;
        message.urgent = how >> 3 & 1 && how >> 4 & 1;
        if (how >> 5 & 1)
            message.tag = ++tag + (how >> 5 == 7 && script.Below(4) == 0 ? LastWords : 0);
        if (!(message.flags & MSG_VIM_FLAG) && how >> 6 & 1)
            message.timeout = script.Below(4) ? 800000 : 1 + script.Byte() * 300;
        const bool all = end.channels.empty() || script.Below(12) == 0;
        if (all)
        {
            message.to = script.Below(16) ? Of(Computer()) : Place{INADDR_BROADCAST, FirstPort};
            if (message.tag > LastWords)
                message.tag -= LastWords;
        }
        const int channel = all ? 0 : end.channels[script.Byte() % end.channels.size()];
        // So many that they have to wait for each other.
        const int count = script.Below(12) ? 1 : 1 + script.Below(80);
        FakeNet::On on(computer);
        for (int i = 0; i < count; i++)
        {
            message.data = Data();
            end.Send(channel, message);
        }
        Note(Text("%c sends %d on %d: %04x %d %d %llu %llu", 'a' + computer, count, channel, message.flags,
                  message.inOrder, message.urgent, static_cast<unsigned long long>(message.timeout),
                  static_cast<unsigned long long>(message.tag)));
    }

    // Small messages one after the other, so that the tables of the last ones start again.
    void Streams(End& end, int computer)
    {
        if (end.channels.empty())
            return;
        const int channel = end.channels[script.Byte() % end.channels.size()];
        const int rounds = 20 + script.Byte() * 2, each = 1 + script.Below(8);
        const uint64_t pause = 1000 * (5 + script.Below(100));
        const int mix = script.Byte();
        Note(Text("%c streams %d times %d on %d", 'a' + computer, rounds, each, channel));
        FakeNet::On on(computer);
        for (int i = 0; i < rounds * each; i++)
        {
            Outgoing message;
            message.data = std::string(1 + i % 7, 0);
            message.flags = mix >> (i % 8) & 1 ? MSG_VIM_FLAG : 0;
            message.inOrder = message.flags;
            // The other one may have closed it meanwhile.
            if (std::find(end.channels.begin(), end.channels.end(), channel) != end.channels.end())
                end.Send(channel, message);
            if (i % each == 0)
                FakeNet::Wait(pause);
        }
    }

    // Good packets, but with other numbers than the next ones.
    void Skips()
    {
        static const uint32_t steps[] = {1, 2, 33, 700, 1023, 1024, 1025, 4096, 30000, 65535, 65536, 65537};
        static const int kinds[] = {MSG_VIM_FLAG, MSG_VIM_FLAG | MSG_ORDERED_FLAG, MSG_BUNCH_FLAG, 0, MSG_INSTANT_FLAG};
        const Place from = Of(Computer()), to = Of(Computer());
        const uint32_t step = steps[script.Below(static_cast<int>(std::size(steps)))];
        const int flags = kinds[script.Below(5)];
        // Where a message waits for the one before it, the first one may be missing for a while.
        const int first = script.Below(3) - 1;
        const int count = 1 + script.Below(30);
        uint32_t serial = script.Byte();
        for (int i = 0; i <= count; i++, serial += step)
        {
            if (i == first)
                continue;
            MsgHeader header{};
            header.flags = static_cast<unsigned16>(flags);
            header.serial = i < count ? serial : script.Bits() % 2000;
            header.ackOrigin = script.Byte();
            header.c.control1 = 0x5555ff0f;
            header.c.control2 = serial - step;
            std::string packet(reinterpret_cast<const char*>(&header), sizeof(header));
            packet.append(static_cast<size_t>(1 + i % 3), 0);
            FakeNet::Inject(from.ip, from.port, to.ip, to.port, FakeNet::Sign(packet));
        }
    }

    // More messages from b to a than usual, up to the limits of what a channel takes.
    void Crowd()
    {
        static const int flags[] = {MSG_VIM_FLAG, MSG_VIM_FLAG | MSG_BUNCH_FLAG, MSG_VIM_FLAG | MSG_ORDERED_FLAG, 0};
        const Place from = Of(1), to = Of(0);
        const uint32_t first = crowdSerial;
        const int kind = script.Below(4), more = script.Byte();
        const auto give = [&](int how, uint32_t serial, uint32_t before, size_t size)
        {
            MsgHeader header{};
            header.flags = static_cast<unsigned16>(how);
            header.serial = serial;
            header.ackOrigin = 1;
            header.c.control1 = 0x5555ff0f;
            header.c.control2 = before;
            std::string packet(reinterpret_cast<const char*>(&header), sizeof(header));
            packet.append(size, 0);
            FakeNet::Inject(from.ip, from.port, to.ip, to.port, FakeNet::Sign(packet));
            if (++crowdCount % 20 == 0)
                FakeNet::Wait(1000);
        };
        const int ordered = MSG_VIM_FLAG | MSG_ORDERED_FLAG;
        Note(Text("crowd %d %d from %u", kind, more, first));
        uint32_t last = first;
        if (kind == 0)
        {
            const uint32_t step = std::min(params.maxChannelBitMask, 65536u) - more % 2;
            const uint32_t steps = step > 60000 ? UINT32_MAX : 1000; // to the end
            for (uint32_t i = 0; i < steps && last < 0x80000000u + 3 * step; i++, last += step)
                give(flags[more >> 1 & 3], last, last - step, 0);
            for (int i = 0; i < 20; i++)
                give(MSG_VIM_FLAG, 0x7f000000u - 10 + i, 0, 1);
        }
        else if (kind == 1)
        {
            // All wait for the first one, or for some that came before them.
            const size_t size = 1000 + more;
            for (int i = 1; i < 6000 + 10 * more; i++)
                give(ordered, ++last, more % 2 ? first : first + i / 3, size);
            give(MSG_VIM_FLAG, first, 0, 1);
            for (uint32_t serial = last - 200; serial <= last; serial++)
                give(ordered, serial, serial - 1, size);
        }
        else if (kind == 2)
        {
            for (int i = 1; i < 100 * more; i++, last++)
                give(ordered, last + 1, last - i % 3, more % 5);
            give(MSG_VIM_FLAG, first, 0, 1);
        }
        else
        {
            for (int i = 0; i < 4000 + 5 * more; i++)
                give(MSG_INSTANT_FLAG | (i % 50 ? 0 : MSG_VIM_FLAG), last++, 0, more % 2);
        }
        crowdSerial = last + 1;
    }

    void Manages(End& end, int computer)
    {
        FakeNet::On on(computer);
        const int what = script.Below(20);
        if (what < 5 || end.channels.empty())
        {
            const int other = Computer();
            end.Open(Of(other));
            if (what % 2 && ends[other])
            {
                FakeNet::On there(other);
                ends[other]->Open(Of(computer));
            }
            return;
        }
        const int channel = end.channels[script.Byte() % end.channels.size()];
        if (what < 12)
            Note(Text("%c %d ", 'a' + computer, channel) + end.State(channel));
        else if (what < 14)
        {
            const uint32_t serial = script.Below(50);
            Note(Text("%c %d %u at %llu", 'a' + computer, channel, serial,
                      static_cast<unsigned long long>(end.TimeOf(script.Flag() ? channel : 0, serial))));
        }
        else if (what < 15)
            Note(Text("%c late", 'a' + computer) + end.LateStatus());
        else if (what < 16)
            end.CheckChannel(channel);
        else if (what < 17)
            end.CancelAll();
        else if (what < 18)
        {
            end.Forget(channel);
            end.Close(channel);
            Note(Text("%c closes %d", 'a' + computer, channel));
        }
        else
        {
            // Often to where there is a channel already.
            const Place other = script.Flag() ? Of(Computer()) : Place{FakeNet::Address(100 + script.Below(5)), 2302};
            const bool good = end.Reconnect(channel, other);
            Note(Text("%c moves %d to %08x:%d: %d", 'a' + computer, channel, other.ip, other.port, good));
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
        now.lost = chances[script.Below(7)];
        now.doubled = chances[script.Below(7)];
        now.damaged = chances[script.Below(5)];
        now.late = chances[script.Below(5)];
        now.unsent = chances[script.Below(5)];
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
        const int count = 1 + script.Below(30);
        const Place from = script.Below(8) ? Of(Computer()) : Place{FakeNet::Address(60), FirstPort};
        const Place to = Of(Computer());
        for (int i = 0; i < count; i++)
            FakeNet::Inject(from.ip, from.port, to.ip, to.port, FakeNet::Forge(Hash(random, i)));
    }

    // Messages that are exactly as far apart as the statistics keep them apart, or 20 us more or
    // less. One send takes 20 us, and the thread sleeps for 5 ms when there is nothing to send.
    void Beats()
    {
        int computer = Computer();
        for (int i = 0; i < static_cast<int>(ends.size()) && !(inRust >> computer & 1); i++)
            computer = (computer + 1) % static_cast<int>(ends.size());
        if (!ends[computer] || ends[computer]->channels.empty())
            return;
        End& end = *ends[computer];
        static const unsigned windows[] = {100000, 130000, 300000, 700000};
        params.outWindow = windows[script.Below(4)];
        UseParams();
        const int rounds = 20 + script.Byte() / 4;
        Note(Text("%c beats %d times", 'a' + computer, rounds));
        FakeNet::On on(computer);
        Outgoing beat, other; // to the channel, and to nobody, to make time pass
        beat.data = other.data = std::string(1, 0);
        other.to = {FakeNet::Address(200), FirstPort};
        for (int i = 0; i < rounds && !end.channels.empty(); i++)
        {
            const uint64_t before = end.lastSent[1];
            beat.tag = ++tag;
            end.Send(end.channels[0], beat);
            FakeNet::Wait(6000);
            if (end.channels.empty())
                break;
            Note(end.State(end.channels[0]));
            if (end.lastSent[1] == before)
                continue;
            other.tag = ++tag;
            end.Send(0, other);
            FakeNet::Wait(6000);
            other.tag = 0;
            const uint64_t next = end.lastSent[1] + 50000 + (i % 4 ? 0 : 20 * (i / 4 % 3 - 1));
            for (uint64_t missing = (next - end.lastSent[0] - 20) % 5000; missing >= 20; missing -= 20)
                end.Send(0, other);
            const uint64_t now = getSystemTime();
            if (next > now + 2500)
                FakeNet::Wait(next - now - 2500);
        }
    }

    void Wait()
    {
        const int kind = script.Byte();
        FakeNet::Wait(kind < 200 ? 1000 * (1 + kind % 100) : kind < 253 ? Second * (kind - 199) / 8 : 40 * Second);
    }

    void Step(bool rough, bool hostile)
    {
        const int step = script.Byte();
        const int computer = Computer();
        if (step < 70)
            Wait();
        else if (step < 235 && !ends[computer])
            Open(computer);
        else if (step < 185)
            Sends(*ends[computer], computer);
        else if (step < 190)
            Streams(*ends[computer], computer);
        else if (step < 235)
            Manages(*ends[computer], computer);
        else if (step < 240)
            Weather(rough, hostile);
        else if (step < 243)
            FakeNet::Cut(computer, step % 2);
        else if (step < 244)
            FakeNet::Readdress(computer, static_cast<uint8_t>(100 + script.Below(5)));
        else if (step < 246)
        {
            Tune();
            UseParams();
        }
        else if (step < 248)
            Close(computer);
        else if (hostile && step < 252)
            Skips();
        else if (hostile)
            Attack();
        else
            Wait();
    }
};
} // namespace

ORACLE_OP(net_channel)
{
    setenv("POSEIDON_TEST", "1", 1); // no log on the screen
    static LoggingSystem logging;
    logging.Initialize();

    Script script(in.data);
    // Also where numbers of 32 bits start again.
    static const uint64_t starts[] = {1790000000ull * Second, 408000ull * (1ull << 32) * 1000 - 9 * Second,
                                      500000ull * (1ull << 32) - 7 * Second};
    FakeNet::Start(out, starts[script.Below(3)]);
    FakeNet::Now().seed = script.Bits();
    const int kind = script.Below(3);
    const bool rough = kind > 0, hostile = kind > 1;
    if (script.Below(8) == 0)
        FakeNet::Occupy(0, FirstPort);

    Stage stage(script);
    stage.Weather(rough, hostile);
    const int count = static_cast<int>(stage.ends.size());
    for (int i = 0; i < count; i++)
        stage.Open(i);
    for (int i = 0; i < count; i++)
    {
        for (int j = 0; j < count; j++)
        {
            if (i != j && stage.ends[i] && script.Below(5))
            {
                FakeNet::On on(i);
                stage.ends[i]->Open(stage.Of(j));
            }
        }
    }
    if (script.Below(4) == 0)
        stage.Beats();
    const uint64_t end = FakeNet::Time() + 200 * Second;
    while (!script.Done() && FakeNet::Time() < end)
        stage.Step(rough, hostile);
    FakeNet::Wait(Second);
    for (int i = 0; i < count; i++)
    {
        if (!stage.ends[i])
            continue;
        for (const int channel : stage.ends[i]->channels)
            Note(Text("%c %d ", 'a' + i, channel) + stage.ends[i]->State(channel));
        stage.Close(i);
    }
}

// What happens to a channel that gets more than it takes.
ORACLE_OP(net_limits)
{
    setenv("POSEIDON_TEST", "1", 1);
    static LoggingSystem logging;
    logging.Initialize();

    Script script(in.data);
    FakeNet::Start(out, 1790000000ull * Second);
    FakeNet::Now().seed = script.Bits();
    Stage stage(script);
    stage.ends.resize(2);
    stage.inRust = 1;
    stage.Weather(false, false);
    stage.Open(0);
    stage.Open(1);
    for (int i = 0; i < 2 && stage.ends[0] && stage.ends[1]; i++)
    {
        FakeNet::On on(i);
        stage.ends[i]->Open(stage.Of(1 - i));
    }
    for (int i = 1 + script.Below(3); i > 0; i--)
    {
        stage.Crowd();
        for (int j = 0; j < 30 && !script.Done(); j++)
            stage.Step(false, false);
    }
    FakeNet::Wait(Second);
    for (int i = 0; i < 2; i++)
    {
        if (!stage.ends[i])
            continue;
        for (const int channel : stage.ends[i]->channels)
            Note(Text("%c %d ", 'a' + i, channel) + stage.ends[i]->State(channel));
        stage.Close(i);
    }
}
