#include "audio_openal.hpp"

#include <Poseidon/Audio/Voice/MicLoopback.hpp>
#include <Poseidon/Audio/Voice/PCMCodec.hpp>
#include <Poseidon/Audio/Voice/VoiceBackend.hpp>
#include <Poseidon/Audio/Voice/VonApp.hpp>
#include <Poseidon/Audio/Voice/VonBuffer.hpp>
#include <Poseidon/Audio/Voice/VonCapture.hpp>
#include <Poseidon/Audio/Voice/VonSpeaker.hpp>

#include <cstring>

using namespace Poseidon;

namespace
{
std::string Samples(const int16_t* samples, int count)
{
    std::string text;
    for (int i = 0; i < count; i++)
    {
        text += " " + std::to_string(samples[i]);
    }
    return text;
}

uint64_t ReadOrigin(Script& script, uint64_t next, int frame)
{
    const int kind = script.Below(8);
    const int distance = script.Byte();
    switch (kind)
    {
        case 0:
            return 0;
        case 1:
            return next + distance;
        case 2:
            return next - distance;
        case 3:
        {
            const uint64_t low = script.Bits();
            return low | static_cast<uint64_t>(script.Bits()) << 32;
        }
        // Only 32 bits of this distance count.
        case 4:
            return next + (static_cast<uint64_t>(distance) << 28) * frame;
        case 5:
            return next - (static_cast<uint64_t>(distance) << 28) * frame;
        case 6:
            return next - static_cast<uint64_t>(distance % 12 * frame);
        default:
            return next + static_cast<uint64_t>(distance % 12 * frame);
    }
}

constexpr int FRAME = 320;
constexpr uint32_t CHANNELS = 3;
} // namespace

ORACLE_OP(audio_jitter)
{
    Script script(in.data);
    const int capacity = script.Below(10);
    const int frame = 1 + script.Below(4);
    VoNJitterBuffer buffer(capacity, frame);
    while (!script.Done())
    {
        const int kind = script.Below(16);
        if (kind < 9)
        {
            const uint64_t origin = ReadOrigin(script, buffer.nextOrigin(), frame);
            const int16_t value = static_cast<int16_t>(script.Bits());
            const int16_t samples[6] = {value, 1, 2, 3, 4, 5};
            const int size = kind == 8 ? script.Below(6) : frame;
            out.Int("push", static_cast<int>(buffer.push(origin, samples, size)));
        }
        else if (kind < 15)
        {
            int16_t samples[6] = {-1, -1, -1, -1, -1, -1};
            const int count = buffer.pull(samples, kind == 9 ? script.Below(7) : frame);
            out.Text("pull", std::to_string(count) + Samples(samples, 6));
        }
        else
        {
            buffer.reset();
        }
        out.Text("buffer", std::to_string(buffer.buffered()) + " " + std::to_string(buffer.started()) + " " +
                               std::to_string(buffer.nextOrigin()) + " " + std::to_string(buffer.underrunGapFrames()));
    }
}

ORACLE_OP(audio_voice)
{
    FakeAl::Install();
    FakeAl::State& al = FakeAl::Get();
    // If they do, C++ has random numbers, or writes behind the end of the free buffers.
    al.queriesFail = false;
    RegisterOpenALVoiceBackend();

    Script script(in.data);
    VoNClient client;
    client.setCodecFactory([] { return std::make_unique<PCMCodec>(16000); });
    uint64_t origins[CHANNELS] = {};
    VoNSpeaker speaker;
    VoNCapture capture;
    MicLoopback loopback;

    while (!script.Done())
    {
        const int kind = script.Below(40);
        const uint32_t channel = script.Below(CHANNELS);
        if (kind < 9)
        {
            // Packets, some of them lost, late or twice.
            for (int count = script.Below(9); count >= 0; count--)
            {
                int16_t samples[FRAME];
                const int value = script.Byte() * 128;
                for (int i = 0; i < FRAME; i++)
                {
                    samples[i] = static_cast<int16_t>(value + i * 77);
                }
                uint8_t payload[sizeof(samples)];
                memcpy(payload, samples, sizeof(payload));
                const int where = script.Below(12);
                uint64_t& origin = origins[channel];
                origin += where == 0 ? 2 * FRAME : where == 1 ? 20 * FRAME : where == 2 ? 0 : FRAME;
                if (where == 3)
                {
                    origin = 0;
                }
                VoNDataPacket packet;
                packet.init(channel, VoNChatChannel::Global, where == 4 && origin > 0 ? origin - FRAME : origin, FRAME,
                            sizeof(payload));
                client.onDataPacket(packet, payload);
            }
            continue;
        }
        if (kind < 18)
        {
            out.Int("fed", speaker.feed(&client, channel));
        }
        else
        {
            switch (kind)
            {
                case 18:
                    speaker.init();
                    break;
                case 19:
                    speaker.destroy();
                    break;
                case 20:
                    speaker.stopStream();
                    break;
                case 21:
                    speaker.setChannel(static_cast<VoNChatChannel>(script.Below(5)));
                    break;
                case 22:
                {
                    const float x = script.Float(), y = script.Float(), z = script.Float();
                    speaker.setPosition(x, y, z);
                    break;
                }
                case 23:
                case 24:
                case 25:
                    FakeAl::Advance(script.Below(8), 0, 0);
                    break;
                case 26:
                    al.failIn = 1 + script.Below(8);
                    break;
                case 27:
                {
                    const int device = script.Below(3);
                    const std::string name = device == 1 ? "" : "device " + std::to_string(device);
                    out.Int("opened", capture.open(device == 0 ? nullptr : name.c_str(), 8000 + script.Byte(), 4000));
                    break;
                }
                case 28:
                    capture.close();
                    break;
                case 29:
                    capture.start();
                    break;
                case 30:
                    capture.stop();
                    break;
                case 31:
                {
                    const int count = script.Byte();
                    al.captured = count * 40 - 100;
                    if (count % 3 == 0)
                    {
                        al.nextSample = INT16_MIN;
                    }
                    break;
                }
                case 32:
                {
                    int16_t samples[300] = {};
                    const int count = capture.read(samples, script.Byte() - 3);
                    out.Text("read", std::to_string(count) + Samples(samples, 5));
                    break;
                }
                case 33:
                    loopback.close();
                    break;
                case 34:
                    al.devices = script.Below(3);
                    for (const std::string& name : VoNCapture::listDevices())
                    {
                        out.Text("device", name);
                    }
                    break;
                case 35:
                case 36:
                    out.Int("loopback", loopback.open(8000 + script.Byte()));
                    break;
                default:
                    loopback.tick(capture);
                    break;
            }
        }
        out.Text("speaker", std::to_string(speaker.active) + " " + Hex(speaker.level));
        out.Text("capture", std::to_string(capture.isOpen()) + " " + std::to_string(capture.isCapturing()) + " " +
                                std::to_string(capture.sampleRate()) + " " +
                                std::to_string(capture.availableSamples()) + " " + Hex(capture.lastFramePeak()));
        out.Int("loopback", loopback.isOpen());
        FakeAl::WriteLog(out);
    }
    speaker.destroy();
    capture.close();
    loopback.close();
    FakeAl::WriteLog(out);
}
