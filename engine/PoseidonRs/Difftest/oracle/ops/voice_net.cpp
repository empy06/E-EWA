#include "audio_script.hpp"

#include <Poseidon/Audio/Voice/VonApp.hpp>
#include <Poseidon/Audio/Voice/VonCodec.hpp>
#include <Poseidon/Audio/Voice/VonNet.hpp>
#include <Poseidon/Core/PlayerMuteIgnore.hpp>

#include <algorithm>
#include <chrono>
#include <cstring>
#include <string>
#include <vector>

using namespace Poseidon;

namespace
{
constexpr int kFrame = 8;
constexpr int kRate = 16000;

class TestCodec final : public VoNCodec
{
  public:
    int encode(const int16_t* pcm, int samples, uint8_t* out, int outCapacity) override
    {
        if (samples != kFrame || outCapacity < kFrame * 2)
            return 0;
        if (samples > 0 && pcm[0] == -32768)
            return 0;
        for (int i = 0; i < samples; ++i)
        {
            const uint16_t v = static_cast<uint16_t>(pcm[i]);
            out[i * 2] = static_cast<uint8_t>(v & 0xff);
            out[i * 2 + 1] = static_cast<uint8_t>(v >> 8);
        }
        return samples * 2;
    }

    int decode(const uint8_t* data, int size, int16_t* out, int outCapacity) override
    {
        if (outCapacity < kFrame)
            return 0;
        if (size == 1 && data[0] == 0xee)
            return 0;
        if (size >= kFrame * 2)
        {
            for (int i = 0; i < kFrame; ++i)
            {
                const uint16_t v = static_cast<uint16_t>(data[i * 2]) | (static_cast<uint16_t>(data[i * 2 + 1]) << 8);
                out[i] = static_cast<int16_t>(v);
            }
        }
        else
        {
            std::memset(out, 0, static_cast<size_t>(kFrame) * sizeof(int16_t));
        }
        return kFrame;
    }

    int frameSize() const override { return kFrame; }
    int sampleRate() const override { return kRate; }
    int maxEncodedSize() const override { return kFrame * 2; }
    void getInfo(std::vector<uint8_t>& out) const override { out.clear(); }
};

std::string HexBytes(const uint8_t* data, size_t size)
{
    static const char kHex[] = "0123456789abcdef";
    std::string out;
    out.reserve(size * 2);
    for (size_t i = 0; i < size; ++i)
    {
        out.push_back(kHex[data[i] >> 4]);
        out.push_back(kHex[data[i] & 0x0f]);
    }
    return out;
}

std::string Samples(const int16_t* samples, int count)
{
    std::string text;
    for (int i = 0; i < count; ++i)
    {
        if (i > 0)
            text.push_back(' ');
        text += std::to_string(samples[i]);
    }
    return text;
}

std::vector<uint8_t> MakePacket(uint32_t sender, uint8_t chat, uint64_t origin, uint16_t samples,
                                const std::vector<uint8_t>& payload)
{
    std::vector<uint8_t> raw(VoNDataPacket::HEADER_SIZE + payload.size());
    VoNDataPacket hdr;
    hdr.init(sender, static_cast<VoNChatChannel>(chat), origin, samples, static_cast<uint16_t>(payload.size()));
    std::memcpy(raw.data(), &hdr, VoNDataPacket::HEADER_SIZE);
    if (!payload.empty())
        std::memcpy(raw.data() + VoNDataPacket::HEADER_SIZE, payload.data(), payload.size());
    return raw;
}

std::string DumpHeader(const VoNDataPacket& hdr)
{
    return std::to_string(hdr.magic) + " " + std::to_string(hdr.channel) + " " +
           std::to_string(static_cast<int>(hdr.chatChan)) + " " + std::to_string(hdr.origin) + " " +
           std::to_string(hdr.samples) + " " + std::to_string(hdr.size);
}

std::string JoinU32(std::vector<uint32_t> values)
{
    std::sort(values.begin(), values.end());
    std::string out;
    for (size_t i = 0; i < values.size(); ++i)
    {
        if (i > 0)
            out.push_back(',');
        out += std::to_string(values[i]);
    }
    return out;
}

void DumpClientChannels(Oracle::Dump& out, const VoNClient& client)
{
    out.Text("ch", JoinU32(client.activeChannels()));
}
} // namespace

ORACLE_OP(voice_net)
{
    Script script(in.data);
    ClearMuteIgnore();

    VoNServer server;
    std::vector<std::pair<uint32_t, std::vector<uint8_t>>> forwarded;
    server.setForwarder(
        [&](uint32_t target, const void* data, int size)
        {
            const auto* bytes = static_cast<const uint8_t*>(data);
            forwarded.emplace_back(target, std::vector<uint8_t>(bytes, bytes + size));
        });
    bool hasForwarder = true;

    VoNClient client;
    std::vector<std::vector<uint8_t>> sent;
    bool hasFactory = false;
    bool hasSink = false;
    int rxCallbacks = 0;
    uint32_t lastRxCh = 0;
    gVonReceiveCallback = [&](uint32_t ch, int count)
    {
        rxCallbacks += count;
        lastRxCh = ch;
    };

    VoNReplayer replayer(std::make_unique<TestCodec>(), 4);
    uint64_t nextOrigin = 0;
    uint32_t nextFloodCh = 1;

    while (!script.Done())
    {
        const int op = script.Below(25);
        switch (op)
        {
            case 0: // packet helpers
            {
                const int kind = script.Below(5);
                const int len = script.Below(42);
                std::vector<uint8_t> raw(static_cast<size_t>(len));
                for (int i = 0; i < len; ++i)
                    raw[i] = static_cast<uint8_t>(script.Byte());
                if (kind == 1 && len >= 4)
                {
                    const uint32_t m = VON_MAGIC_DATA;
                    std::memcpy(raw.data(), &m, 4);
                }
                else if (kind == 2 && len >= 4)
                {
                    const uint32_t m = VON_MAGIC_CTRL;
                    std::memcpy(raw.data(), &m, 4);
                }
                else if (kind == 3 && len >= VoNDataPacket::HEADER_SIZE)
                {
                    const uint16_t sz = static_cast<uint16_t>(script.Below(32));
                    raw = MakePacket(static_cast<uint32_t>(script.Below(8)), static_cast<uint8_t>(script.Below(7)),
                                     static_cast<uint64_t>(script.Bits()), kFrame, std::vector<uint8_t>(sz, 0x5a));
                }
                VoNDataPacket hdr{};
                const bool ok = vonReadDataPacket(raw.data(), static_cast<int>(raw.size()), hdr);
                out.Text("pkt", std::to_string(vonIsDataPacket(raw.data(), static_cast<int>(raw.size()))) + " " +
                                    std::to_string(vonIsControlPacket(raw.data(), static_cast<int>(raw.size()))) + " " +
                                    std::to_string(ok) + (ok ? " " + DumpHeader(hdr) : ""));
                break;
            }
            case 1: // server setForwarder
            {
                hasForwarder = script.Flag();
                if (hasForwarder)
                {
                    server.setForwarder(
                        [&](uint32_t target, const void* data, int size)
                        {
                            const auto* bytes = static_cast<const uint8_t*>(data);
                            forwarded.emplace_back(target, std::vector<uint8_t>(bytes, bytes + size));
                        });
                }
                else
                {
                    server.setForwarder(nullptr);
                }
                out.Int("sfwd_on", hasForwarder);
                break;
            }
            case 2: // server setRouting
            {
                const uint32_t sender = static_cast<uint32_t>(script.Below(6));
                const uint8_t chat = static_cast<uint8_t>(script.Below(5));
                const int n = script.Below(5);
                std::vector<uint32_t> targets;
                for (int i = 0; i < n; ++i)
                    targets.push_back(static_cast<uint32_t>(script.Below(6)));
                forwarded.clear();
                server.setRouting(sender, static_cast<VoNChatChannel>(chat), targets);
                out.Int("sroute_n", static_cast<int>(forwarded.size()));
                for (const auto& [t, p] : forwarded)
                    out.Text("sfwd", std::to_string(t) + " " + HexBytes(p.data(), p.size()));
                break;
            }
            case 3: // server onDataPacket (valid)
            case 4:
            {
                const uint32_t sender = static_cast<uint32_t>(script.Below(6));
                const uint8_t chat = static_cast<uint8_t>(script.Below(5));
                const int sz = 1 + script.Below(16);
                std::vector<uint8_t> payload(static_cast<size_t>(sz));
                for (int i = 0; i < sz; ++i)
                    payload[i] = static_cast<uint8_t>(script.Byte());
                const auto raw = MakePacket(sender, chat, nextOrigin, kFrame, payload);
                nextOrigin += kFrame;
                forwarded.clear();
                server.onDataPacket(raw.data(), static_cast<int>(raw.size()));
                out.Int("sdata_n", static_cast<int>(forwarded.size()));
                for (const auto& [t, p] : forwarded)
                    out.Text("sfwd", std::to_string(t) + " " + HexBytes(p.data(), p.size()));
                break;
            }
            case 5: // server onDataPacket (invalid/short/bad magic)
            {
                const int len = script.Below(28);
                std::vector<uint8_t> raw(static_cast<size_t>(len));
                for (int i = 0; i < len; ++i)
                    raw[i] = static_cast<uint8_t>(script.Byte());
                forwarded.clear();
                server.onDataPacket(raw.data(), static_cast<int>(raw.size()));
                out.Int("sbad_n", static_cast<int>(forwarded.size()));
                break;
            }
            case 6: // server pending overflow (55 packets for one sender)
            {
                const uint32_t sender = static_cast<uint32_t>(script.Below(4));
                const uint8_t chat = static_cast<uint8_t>(script.Below(5));
                for (int i = 0; i < 55; ++i)
                {
                    const auto raw =
                        MakePacket(sender, chat, static_cast<uint64_t>(i) * kFrame, kFrame, {static_cast<uint8_t>(i)});
                    server.onDataPacket(raw.data(), static_cast<int>(raw.size()));
                }
                out.Int("spend_burst", 55);
                break;
            }
            case 7: // server removePlayer
            {
                const uint32_t sender = static_cast<uint32_t>(script.Below(6));
                server.removePlayer(sender);
                out.Int("srem", static_cast<int>(sender));
                break;
            }
            case 8: // client setCodecFactory
            {
                hasFactory = script.Flag();
                if (hasFactory)
                    client.setCodecFactory([] { return std::make_unique<TestCodec>(); });
                else
                    client.setCodecFactory(nullptr);
                out.Int("cfac", hasFactory);
                break;
            }
            case 9: // client setSenderId / setChatChannel / setPacketSink
            {
                const uint32_t sid = static_cast<uint32_t>(script.Below(5));
                const uint8_t chat = static_cast<uint8_t>(script.Below(5));
                hasSink = script.Flag();
                client.setSenderId(sid);
                client.setChatChannel(static_cast<VoNChatChannel>(chat));
                if (hasSink)
                    client.setPacketSink([&](const std::vector<uint8_t>& pkt) { sent.push_back(pkt); });
                else
                    client.setPacketSink(nullptr);
                out.Text("ccfg", std::to_string(sid) + " " + std::to_string(chat) + " " + std::to_string(hasSink));
                break;
            }
            case 10: // client onDataPacket
            case 11:
            {
                const uint32_t ch = static_cast<uint32_t>(script.Below(6));
                const uint8_t chat = static_cast<uint8_t>(script.Below(5));
                const bool failDec = script.Below(10) == 0;
                const std::vector<uint8_t> payload =
                    failDec ? std::vector<uint8_t>{0xee}
                            : std::vector<uint8_t>(kFrame * 2, static_cast<uint8_t>(script.Byte()));
                const uint64_t orig = script.Below(6) == 0 ? 0 : nextOrigin;
                nextOrigin += kFrame;
                VoNDataPacket hdr;
                hdr.init(ch, static_cast<VoNChatChannel>(chat), orig, kFrame, static_cast<uint16_t>(payload.size()));
                rxCallbacks = 0;
                client.onDataPacket(hdr, payload.data());
                out.Text("crx", std::to_string(rxCallbacks) + " " + std::to_string(lastRxCh));
                DumpClientChannels(out, client);
                break;
            }
            case 12: // client pullSpeaker
            {
                const uint32_t ch = static_cast<uint32_t>(script.Below(6));
                int16_t pcm[kFrame + 2] = {};
                const int got = client.pullSpeaker(ch, pcm, script.Below(kFrame + 3));
                out.Text("cpull", std::to_string(got) + " " + Samples(pcm, kFrame));
                break;
            }
            case 13: // client createChannel
            {
                const uint32_t ch = static_cast<uint32_t>(script.Below(6));
                client.createChannel(ch, {});
                out.Int("chas", client.hasChannel(ch));
                DumpClientChannels(out, client);
                break;
            }
            case 14: // client removeChannel
            {
                const uint32_t ch = static_cast<uint32_t>(script.Below(6));
                client.removeChannel(ch);
                out.Int("chas", client.hasChannel(ch));
                DumpClientChannels(out, client);
                break;
            }
            case 15: // client MAX_CHANNELS cap test
            {
                for (int i = 0; i < 30; ++i)
                    client.createChannel(nextFloodCh++, {});
                out.Int("ccount", static_cast<int>(client.activeChannels().size()));
                break;
            }
            case 16: // client sendTestTone
            {
                const int frames = script.Below(5) - 1;
                const int amp = script.Byte() * 200;
                sent.clear();
                const int count = client.sendTestTone(frames, amp);
                out.Int("ctone", count);
                for (const auto& p : sent)
                    out.Text("csent", HexBytes(p.data(), p.size()));
                break;
            }
            case 17: // client setTransmit + transmitHealthAt
            {
                const bool on = script.Flag();
                client.setTransmit(on);
                const auto base = std::chrono::steady_clock::now();
                const int deltaMs = script.Below(3) == 0 ? 0 : (script.Below(2) == 0 ? 400 : 700);
                const auto health = client.transmitHealthAt(base + std::chrono::milliseconds(deltaMs));
                out.Text("ctx",
                         std::to_string(client.isTransmitting()) + " " + std::to_string(static_cast<int>(health)));
                break;
            }
            case 18: // standalone replayer push
            case 19:
            {
                const uint32_t ch = static_cast<uint32_t>(script.Below(4));
                const bool failDec = script.Below(8) == 0;
                std::vector<uint8_t> payload;
                if (failDec)
                {
                    payload = {0xee};
                }
                else
                {
                    const int v = script.Byte();
                    payload.resize(kFrame * 2);
                    for (int i = 0; i < kFrame; ++i)
                    {
                        const uint16_t s = static_cast<uint16_t>(v * 10 + i);
                        payload[i * 2] = static_cast<uint8_t>(s & 0xff);
                        payload[i * 2 + 1] = static_cast<uint8_t>(s >> 8);
                    }
                }
                const uint64_t orig = script.Below(5) == 0 ? 0 : nextOrigin;
                nextOrigin += (script.Below(4) == 0 ? 2 : 1) * kFrame;
                VoNDataPacket hdr;
                hdr.init(ch, VoNChatChannel::Direct, orig, kFrame, static_cast<uint16_t>(payload.size()));
                const bool ok = replayer.pushPacket(hdr, payload.data());
                out.Text("rpush", std::to_string(ok) + " " + std::to_string(replayer.isPlaying()) + " " +
                                      std::to_string(replayer.buffered()));
                break;
            }
            case 20: // standalone replayer pull
            case 21:
            {
                int16_t pcm[kFrame + 2] = {};
                const int got = replayer.pull(pcm, script.Below(kFrame + 3));
                out.Text("rpull", std::to_string(got) + " " + std::to_string(replayer.isPlaying()) + " " +
                                      std::to_string(replayer.buffered()) + " " + Samples(pcm, kFrame));
                break;
            }
            case 22: // standalone replayer reset
            {
                replayer.reset();
                out.Text("rreset", std::to_string(replayer.isPlaying()) + " " + std::to_string(replayer.buffered()));
                break;
            }
            case 23: // SetVoiceMuted
            {
                const int ch = script.Below(6);
                const bool muted = script.Flag();
                SetVoiceMuted(ch, muted);
                out.Text("cmute", std::to_string(ch) + " " + std::to_string(muted));
                break;
            }
            default: // client removeChannel on flood channels
            {
                if (nextFloodCh > 1)
                    client.removeChannel(--nextFloodCh);
                out.Int("ccount", static_cast<int>(client.activeChannels().size()));
                break;
            }
        }
    }

    ClearMuteIgnore();
    gVonReceiveCallback = nullptr;
}
