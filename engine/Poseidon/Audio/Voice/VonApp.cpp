#include <Poseidon/Audio/Voice/VonApp.hpp>
#include <Poseidon/Core/PlayerMuteIgnore.hpp>
#include <Poseidon/Foundation/Framework/Log.hpp>
#include <algorithm>
#include <cmath>
#include <cstring>
#include <string>
#include <vector>

namespace Poseidon
{
namespace
{
int DrainCapture(VoNCapture& capture)
{
    if (!capture.isCapturing())
        return 0;

    int drained = 0;
    std::vector<int16_t> discard(1024);
    while (capture.availableSamples() > 0)
    {
        int got = capture.read(discard.data(), static_cast<int>(discard.size()));
        if (got <= 0)
            break;
        drained += got;
    }
    return drained;
}

// Diagnostic rate limit for per-packet VoN# traps: log the first few packets
// of every stream/burst, then sample.
bool TrapSample(uint32_t n)
{
    return n <= 3 || n % 50 == 0;
}
} // namespace

// Default null; game sets this in GameApplication.cpp when harness is active.
std::function<void(uint32_t, int)> gVonReceiveCallback;

#if POSEIDON_USE_RUST
namespace
{
int32_t CodecEncode(void* codec, const int16_t* pcm, int32_t samples, uint8_t* out, int32_t room)
{
    return static_cast<VoNCodec*>(codec)->encode(pcm, samples, out, room);
}
int32_t CodecDecode(void* codec, const uint8_t* data, int32_t bytes, int16_t* pcm, int32_t room)
{
    return static_cast<VoNCodec*>(codec)->decode(data, bytes, pcm, room);
}
int32_t CodecFrameSize(void* codec)
{
    return static_cast<VoNCodec*>(codec)->frameSize();
}
int32_t CodecSampleRate(void* codec)
{
    return static_cast<VoNCodec*>(codec)->sampleRate();
}
int32_t CodecMaxEncoded(void* codec)
{
    return static_cast<VoNCodec*>(codec)->maxEncodedSize();
}
void CodecFree(void* codec)
{
    delete static_cast<VoNCodec*>(codec);
}

const prs_von_codec_fns kCodecFns = {
    CodecEncode, CodecDecode, CodecFrameSize, CodecSampleRate, CodecMaxEncoded, CodecFree,
};

bool MicOpen(void* mic, const char* device, int32_t sampleRate, int32_t bufferSamples)
{
    return static_cast<VoNCapture*>(mic)->open(device, sampleRate, bufferSamples);
}
void MicClose(void* mic)
{
    static_cast<VoNCapture*>(mic)->close();
}
void MicStart(void* mic)
{
    static_cast<VoNCapture*>(mic)->start();
}
bool MicIsOpen(void* mic)
{
    return static_cast<VoNCapture*>(mic)->isOpen();
}
bool MicIsCapturing(void* mic)
{
    return static_cast<VoNCapture*>(mic)->isCapturing();
}
int32_t MicAvailable(void* mic)
{
    return static_cast<VoNCapture*>(mic)->availableSamples();
}
int32_t MicRead(void* mic, int16_t* out, int32_t maxSamples)
{
    return static_cast<VoNCapture*>(mic)->read(out, maxSamples);
}

prs_von_mic MakeMic(VoNCapture& capture)
{
    return {&capture, MicOpen, MicClose, MicStart, MicIsOpen, MicIsCapturing, MicAvailable, MicRead};
}

int64_t NowNs(std::chrono::steady_clock::time_point now)
{
    return std::chrono::duration_cast<std::chrono::nanoseconds>(now.time_since_epoch()).count();
}

void SyncLogLevel(prs_von_notes* notes)
{
    auto* logger = LogDetail::Get(::Poseidon::Foundation::LogCategory::Audio);
    prs_von_notes_set_level(notes, static_cast<uint8_t>(logger->level()));
}

using NoteLine = std::pair<uint8_t, std::string>;

std::vector<NoteLine> DrainNotes(prs_von_notes* notes)
{
    std::vector<NoteLine> out;
    uint8_t level = 0;
    size_t size = 0;
    while (const uint8_t* line = prs_von_notes_next(notes, &level, &size))
    {
        out.emplace_back(level, std::string(reinterpret_cast<const char*>(line), size));
    }
    return out;
}

void EmitNotes(const std::vector<NoteLine>& lines)
{
    if (lines.empty())
        return;
    auto* logger = LogDetail::Get(::Poseidon::Foundation::LogCategory::Audio);
    for (const auto& [level, text] : lines)
    {
        auto spd = level <= 4 ? static_cast<spdlog::level::level_enum>(level) : spdlog::level::err;
        logger->log(spdlog::source_loc{}, spd, text);
    }
}

void FlushNotes(prs_von_notes* notes)
{
    EmitNotes(DrainNotes(notes));
}

void* MakeCodecFromFactory(void* context)
{
    auto* fn = static_cast<std::function<std::unique_ptr<VoNCodec>()>*>(context);
    if (!fn || !*fn)
        return nullptr;
    return (*fn)().release();
}
} // namespace

// --- VoNRecorder ---

VoNRecorder::VoNRecorder(VoNCodec* codec) : _rust(prs_von_recorder_new(codec, &kCodecFns))
{
    SyncLogLevel(prs_von_recorder_notes(_rust));
}

VoNRecorder::~VoNRecorder()
{
    prs_von_recorder_free(_rust);
}

bool VoNRecorder::update(VoNCapture& mic, uint32_t senderId, VoNChatChannel ch, std::vector<uint8_t>& outPacket)
{
    auto* notes = prs_von_recorder_notes(_rust);
    SyncLogLevel(notes);
    const prs_von_mic cmic = MakeMic(mic);
    const uint8_t* pkt = nullptr;
    size_t size = 0;
    const bool ready = prs_von_recorder_update(_rust, &cmic, senderId, static_cast<uint8_t>(ch), &pkt, &size);
    FlushNotes(notes);
    if (!ready)
        return false;
    outPacket.assign(pkt, pkt + size);
    return true;
}

bool VoNRecorder::isRecording() const
{
    return prs_von_recorder_is_recording(_rust);
}

void VoNRecorder::setRecording(bool on)
{
    prs_von_recorder_set_recording(_rust, on);
}

uint64_t VoNRecorder::totalSamples() const
{
    return prs_von_recorder_total(_rust);
}

// --- VoNReplayer ---

VoNReplayer::VoNReplayer(std::unique_ptr<VoNCodec> codec, int jbCapacity)
    : _rust(prs_von_replayer_new(codec.release(), &kCodecFns, jbCapacity))
{
    SyncLogLevel(prs_von_replayer_notes(_rust));
}

VoNReplayer::~VoNReplayer()
{
    prs_von_replayer_free(_rust);
}

bool VoNReplayer::pushPacket(const VoNDataPacket& pkt, const uint8_t* payload)
{
    auto* notes = prs_von_replayer_notes(_rust);
    SyncLogLevel(notes);
    const bool ok = prs_von_replayer_push(_rust, reinterpret_cast<const uint8_t*>(&pkt), payload);
    FlushNotes(notes);
    return ok;
}

int VoNReplayer::pull(int16_t* out, int maxSamples)
{
    auto* notes = prs_von_replayer_notes(_rust);
    SyncLogLevel(notes);
    const int n = prs_von_replayer_pull(_rust, out, maxSamples);
    FlushNotes(notes);
    return n;
}

bool VoNReplayer::isPlaying() const
{
    return prs_von_replayer_is_playing(_rust);
}

int VoNReplayer::buffered() const
{
    return prs_von_replayer_buffered(_rust);
}

void VoNReplayer::reset()
{
    prs_von_replayer_reset(_rust);
}

// --- VoNClient ---

VoNClient::VoNClient() : _rust(prs_von_client_new())
{
    SyncLogLevel(prs_von_client_notes(_rust));
}

VoNClient::~VoNClient()
{
    prs_von_client_free(_rust);
}

void VoNClient::setCodecFactory(std::function<std::unique_ptr<VoNCodec>()> factory)
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    _codecFactory = std::move(factory);
    prs_von_client_set_factory(_rust, _codecFactory ? MakeCodecFromFactory : nullptr, &_codecFactory, &kCodecFns);
}

void VoNClient::setSenderId(uint32_t id)
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    prs_von_client_set_sender(_rust, id);
}

void VoNClient::setChatChannel(VoNChatChannel ch)
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    prs_von_client_set_chat(_rust, static_cast<uint8_t>(ch));
}

void VoNClient::setPacketSink(PacketSink sink)
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    _sink = std::move(sink);
    prs_von_client_set_sink(_rust, static_cast<bool>(_sink));
}

bool VoNClient::openCapture(const char* device, int sampleRate, int bufferSamples)
{
    bool ok = false;
    std::vector<NoteLine> lines;
    {
        std::lock_guard<std::mutex> lk(_replayerLock);
        auto* notes = prs_von_client_notes(_rust);
        SyncLogLevel(notes);
        const prs_von_mic cmic = MakeMic(_capture);
        ok = prs_von_client_open_capture(_rust, &cmic, device, sampleRate, bufferSamples);
        lines = DrainNotes(notes);
    }
    EmitNotes(lines);
    return ok;
}

void VoNClient::closeCapture()
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    const prs_von_mic cmic = MakeMic(_capture);
    prs_von_client_close_capture(_rust, &cmic);
}

void VoNClient::setTransmit(bool on)
{
    std::vector<NoteLine> lines;
    {
        std::lock_guard<std::mutex> lk(_replayerLock);
        auto* notes = prs_von_client_notes(_rust);
        SyncLogLevel(notes);
        const prs_von_mic cmic = MakeMic(_capture);
        prs_von_client_set_transmit(_rust, &cmic, on, NowNs(std::chrono::steady_clock::now()));
        lines = DrainNotes(notes);
    }
    EmitNotes(lines);
}

bool VoNClient::isTransmitting() const
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    return prs_von_client_is_transmitting(_rust);
}

VoNTransmitHealth VoNClient::transmitHealth() const
{
    return transmitHealthAt(std::chrono::steady_clock::now());
}

VoNTransmitHealth VoNClient::transmitHealthAt(std::chrono::steady_clock::time_point now) const
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    const prs_von_mic cmic = MakeMic(const_cast<VoNCapture&>(_capture));
    return static_cast<VoNTransmitHealth>(prs_von_client_health(_rust, &cmic, NowNs(now)));
}

void VoNClient::onDataPacket(const VoNDataPacket& pkt, const uint8_t* payload)
{
    const bool muted = IsVoiceMuted(static_cast<int>(pkt.channel));
    bool accepted = false;
    std::vector<NoteLine> lines;
    {
        std::lock_guard<std::mutex> lk(_replayerLock);
        auto* notes = prs_von_client_notes(_rust);
        SyncLogLevel(notes);
        accepted = prs_von_client_data(_rust, reinterpret_cast<const uint8_t*>(&pkt), payload, muted);
        lines = DrainNotes(notes);
    }
    EmitNotes(lines);
    if (accepted && gVonReceiveCallback)
        gVonReceiveCallback(pkt.channel, 1);
}

void VoNClient::update()
{
    std::vector<std::vector<uint8_t>> packets;
    std::vector<NoteLine> lines;
    {
        std::lock_guard<std::mutex> lk(_replayerLock);
        auto* notes = prs_von_client_notes(_rust);
        SyncLogLevel(notes);
        const prs_von_mic cmic = MakeMic(_capture);
        const size_t count = prs_von_client_update(_rust, &cmic, NowNs(std::chrono::steady_clock::now()));
        lines = DrainNotes(notes);
        packets.reserve(count);
        for (size_t i = 0; i < count; ++i)
        {
            size_t size = 0;
            const uint8_t* data = prs_von_client_sent(_rust, i, &size);
            if (data && size > 0)
                packets.emplace_back(data, data + size);
        }
    }
    EmitNotes(lines);
    for (const auto& packet : packets)
    {
        PacketSink sink;
        {
            std::lock_guard<std::mutex> lk(_replayerLock);
            if (!_sink || !prs_von_client_is_transmitting(_rust))
                break;
            sink = _sink;
        }
        sink(packet);
    }
}

int VoNClient::sendTestTone(int frames, int amplitude)
{
    std::vector<std::vector<uint8_t>> packets;
    std::vector<NoteLine> lines;
    {
        std::lock_guard<std::mutex> lk(_replayerLock);
        auto* notes = prs_von_client_notes(_rust);
        SyncLogLevel(notes);
        const size_t count = prs_von_client_test_tone(_rust, frames, amplitude);
        lines = DrainNotes(notes);
        packets.reserve(count);
        for (size_t i = 0; i < count; ++i)
        {
            size_t size = 0;
            const uint8_t* data = prs_von_client_sent(_rust, i, &size);
            if (data && size > 0)
                packets.emplace_back(data, data + size);
        }
    }
    EmitNotes(lines);
    int sent = 0;
    for (const auto& packet : packets)
    {
        PacketSink sink;
        {
            std::lock_guard<std::mutex> lk(_replayerLock);
            if (!_sink)
                break;
            sink = _sink;
        }
        sink(packet);
        ++sent;
    }
    return sent;
}

int VoNClient::pullSpeaker(uint32_t channel, int16_t* out, int maxSamples)
{
    int n = 0;
    std::vector<NoteLine> lines;
    {
        std::lock_guard<std::mutex> lk(_replayerLock);
        auto* notes = prs_von_client_notes(_rust);
        SyncLogLevel(notes);
        n = prs_von_client_pull(_rust, channel, out, maxSamples);
        lines = DrainNotes(notes);
    }
    EmitNotes(lines);
    return n;
}

void VoNClient::createChannel(uint32_t channel, const std::vector<uint8_t>& /*codecInfo*/)
{
    std::vector<NoteLine> lines;
    {
        std::lock_guard<std::mutex> lk(_replayerLock);
        auto* notes = prs_von_client_notes(_rust);
        SyncLogLevel(notes);
        prs_von_client_create_channel(_rust, channel);
        lines = DrainNotes(notes);
    }
    EmitNotes(lines);
}

void VoNClient::removeChannel(uint32_t channel)
{
    std::vector<NoteLine> lines;
    {
        std::lock_guard<std::mutex> lk(_replayerLock);
        auto* notes = prs_von_client_notes(_rust);
        SyncLogLevel(notes);
        prs_von_client_remove_channel(_rust, channel);
        lines = DrainNotes(notes);
    }
    EmitNotes(lines);
}

bool VoNClient::hasChannel(uint32_t channel) const
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    return prs_von_client_has_channel(_rust, channel);
}

std::vector<uint32_t> VoNClient::activeChannels() const
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    const size_t count = prs_von_client_channels(_rust, nullptr, 0);
    std::vector<uint32_t> ids(count);
    if (count > 0)
        prs_von_client_channels(_rust, ids.data(), count);
    return ids;
}

// --- VoNServer ---

VoNServer::VoNServer() : _rust(prs_von_server_new())
{
    SyncLogLevel(prs_von_server_notes(_rust));
}

VoNServer::~VoNServer()
{
    prs_von_server_free(_rust);
}

void VoNServer::setForwarder(ForwardFunc fn)
{
    std::lock_guard<std::mutex> lk(_routeLock);
    _forward = std::move(fn);
    prs_von_server_set_forwarder(_rust, static_cast<bool>(_forward));
}

void VoNServer::setRouting(uint32_t sender, VoNChatChannel ch, const std::vector<uint32_t>& targets)
{
    std::vector<uint32_t> outTargets;
    std::vector<std::vector<uint8_t>> packets;
    std::vector<NoteLine> lines;
    ForwardFunc forward;
    {
        std::lock_guard<std::mutex> lk(_routeLock);
        auto* notes = prs_von_server_notes(_rust);
        SyncLogLevel(notes);
        const size_t pktCount =
            prs_von_server_set_routing(_rust, sender, static_cast<uint8_t>(ch), targets.data(), targets.size());
        lines = DrainNotes(notes);
        if (pktCount > 0)
        {
            for (uint32_t target : targets)
            {
                if (target != sender)
                    outTargets.push_back(target);
            }
            packets.reserve(pktCount);
            for (size_t i = 0; i < pktCount; ++i)
            {
                size_t size = 0;
                const uint8_t* data = prs_von_server_packet(_rust, i, &size);
                if (data && size > 0)
                    packets.emplace_back(data, data + size);
            }
        }
        forward = _forward;
    }
    EmitNotes(lines);
    if (forward)
    {
        for (const auto& packet : packets)
        {
            for (uint32_t target : outTargets)
                forward(target, packet.data(), static_cast<int>(packet.size()));
        }
    }
}

void VoNServer::onDataPacket(const void* raw, int rawSize)
{
    std::vector<uint32_t> outTargets;
    std::vector<NoteLine> lines;
    ForwardFunc forward;
    {
        std::lock_guard<std::mutex> lk(_routeLock);
        auto* notes = prs_von_server_notes(_rust);
        SyncLogLevel(notes);
        const size_t count = prs_von_server_data(_rust, static_cast<const uint8_t*>(raw), rawSize);
        lines = DrainNotes(notes);
        if (count > 0)
        {
            const uint32_t* t = prs_von_server_targets(_rust);
            outTargets.assign(t, t + count);
        }
        forward = _forward;
    }
    EmitNotes(lines);
    if (forward)
    {
        for (uint32_t target : outTargets)
            forward(target, raw, rawSize);
    }
}

void VoNServer::removePlayer(uint32_t channel)
{
    std::vector<NoteLine> lines;
    {
        std::lock_guard<std::mutex> lk(_routeLock);
        auto* notes = prs_von_server_notes(_rust);
        SyncLogLevel(notes);
        prs_von_server_remove_player(_rust, channel);
        lines = DrainNotes(notes);
    }
    EmitNotes(lines);
}

#else

// --- VoNRecorder ---

VoNRecorder::VoNRecorder(VoNCodec* codec) : _codec(codec)
{
    _capBuf.resize(codec->frameSize());
    _encBuf.resize(codec->maxEncodedSize());
}

bool VoNRecorder::update(VoNCapture& mic, uint32_t senderId, VoNChatChannel ch, std::vector<uint8_t>& outPacket)
{
    if (!_recording || !mic.isCapturing())
        return false;

    int avail = mic.availableSamples();
    if (avail < _codec->frameSize())
        return false;

    int got = mic.read(_capBuf.data(), _codec->frameSize());
    if (got != _codec->frameSize())
        return false;

    int enc = _codec->encode(_capBuf.data(), got, _encBuf.data(), static_cast<int>(_encBuf.size()));
    if (enc <= 0)
    {
        LOG_WARN(Audio, "VoN: encode failed (got={} samples)", got);
        return false;
    }

    // Build VoNDataPacket
    outPacket.resize(VoNDataPacket::HEADER_SIZE + enc);
    auto* pkt = reinterpret_cast<VoNDataPacket*>(outPacket.data());
    pkt->init(senderId, ch, _origin, static_cast<uint16_t>(got), static_cast<uint16_t>(enc));
    std::memcpy(pkt->payload(), _encBuf.data(), enc);

    _origin += got;
    LOG_TRACE(Audio, "VoN: encoded frame origin={} samples={} bytes={}", _origin - got, got, enc);
    return true;
}

// --- VoNReplayer ---

VoNReplayer::VoNReplayer(std::unique_ptr<VoNCodec> codec, int jbCapacity)
    : _codec(std::move(codec)), _jitter(jbCapacity, _codec->frameSize())
{
    _decBuf.resize(_codec->frameSize());
}

bool VoNReplayer::pushPacket(const VoNDataPacket& pkt, const uint8_t* payload)
{
    _dbgChannel = pkt.channel;
    int dec = _codec->decode(payload, pkt.size, _decBuf.data(), static_cast<int>(_decBuf.size()));
    if (dec <= 0)
    {
        LOG_WARN(Audio, "VoN# rx decode-fail ch={} bytes={}", pkt.channel, pkt.size);
        return false;
    }
    if (pkt.origin == 0 && _jitter.started())
    {
        _jitter.reset();
        LOG_DEBUG(Audio, "VoN# rx jb origin-reset ch={}", pkt.channel);
    }
    const VoNJitterPush res = _jitter.push(pkt.origin, _decBuf.data(), dec);
    if (res == VoNJitterPush::Resync)
    {
        LOG_DEBUG(Audio, "VoN# rx jb RESYNC ch={} origin={} cursor-was-behind", pkt.channel, pkt.origin);
    }
    else if (res != VoNJitterPush::Accepted)
    {
        ++_jbDrops;
        if (TrapSample(_jbDrops))
            LOG_WARN(Audio, "VoN# rx jb DROP({}) ch={} origin={} cursor={} buffered={} drops={}", static_cast<int>(res),
                     pkt.channel, pkt.origin, _jitter.nextOrigin(), _jitter.buffered(), _jbDrops);
    }
    if (!_playing)
        LOG_TRACE(Audio, "VoN# rx stream-start ch={} origin={} jb={}", pkt.channel, pkt.origin, _jitter.buffered());
    _playing = true;
    ++_rxSinceStart;
    if (TrapSample(_rxSinceStart))
        LOG_TRACE(Audio, "VoN# rx pkt ch={} n={} origin={} dec={} jb={}", pkt.channel, _rxSinceStart, pkt.origin, dec,
                  _jitter.buffered());
    return true;
}

int VoNReplayer::pull(int16_t* out, int maxSamples)
{
    int n = _jitter.pull(out, maxSamples);
    if (n == 0 && _jitter.empty() && _playing)
    {
        _playing = false;
        LOG_TRACE(Audio, "VoN# rx stream-dry ch={} rxPkts={} underruns={}", _dbgChannel, _rxSinceStart,
                  _jitter.underrunGapFrames());
        _rxSinceStart = 0;
    }
    return n;
}

void VoNReplayer::reset()
{
    _jitter.reset();
    _playing = false;
}

// --- VoNClient ---

VoNClient::VoNClient() = default;

void VoNClient::setCodecFactory(std::function<std::unique_ptr<VoNCodec>()> factory)
{
    _codecFactory = std::move(factory);
}

bool VoNClient::openCapture(const char* device, int sampleRate, int bufferSamples)
{
    if (!_capture.open(device, sampleRate, bufferSamples))
    {
        LOG_ERROR(Audio, "VoN: capture open failed (device={} rate={} buf={})", device ? device : "default", sampleRate,
                  bufferSamples);
        return false;
    }
    if (_codecFactory)
    {
        _recCodec = _codecFactory();
        _recorder = std::make_unique<VoNRecorder>(_recCodec.get());
    }
    LOG_DEBUG(Audio, "VoN: capture opened (rate={} buf={}) recorder={}", sampleRate, bufferSamples,
              _recorder != nullptr);
    return true;
}

void VoNClient::closeCapture()
{
    _recorder.reset();
    _recCodec.reset();
    _capture.close();
}

void VoNClient::setTransmit(bool on)
{
    if (on && !_capture.isCapturing())
    {
        _capture.start();
    }
    int drained = 0;
    if (on)
    {
        // The device keeps capturing between bursts (OpenAL stop/start
        // cycles are unreliable), so the ring accumulates while PTT is
        // released. Drain it on every press: the backlog is audio from
        // outside the press — sending it both violates push-to-talk and
        // floods receivers past their jitter window in a single update.
        drained = DrainCapture(_capture);
    }
    if (on && !_transmitRequested)
    {
        _transmitStartAt = std::chrono::steady_clock::now();
        _txBurstPackets = 0;
        _txBlockedLogged = false;
    }
    _transmitRequested = on;
    if (_recorder)
        _recorder->setRecording(on);
    if (on)
        LOG_DEBUG(Audio, "VoN# tx ON sender={} capOpen={} capturing={} drained={} origin={} sink={} rec={}", _senderId,
                  _capture.isOpen(), _capture.isCapturing(), drained, _recorder ? _recorder->totalSamples() : 0,
                  static_cast<bool>(_sink), _recorder != nullptr);
    else
        LOG_DEBUG(Audio, "VoN# tx OFF sender={} burstPkts={} origin={}", _senderId, _txBurstPackets,
                  _recorder ? _recorder->totalSamples() : 0);
}

bool VoNClient::isTransmitting() const
{
    return _recorder && _recorder->isRecording();
}

VoNTransmitHealth VoNClient::transmitHealth() const
{
    return transmitHealthAt(std::chrono::steady_clock::now());
}

VoNTransmitHealth VoNClient::transmitHealthAt(std::chrono::steady_clock::time_point now) const
{
    if (!_transmitRequested)
        return VoNTransmitHealth::Off;
    if (!_recorder || !_capture.isOpen())
        return VoNTransmitHealth::NoCapture;
    if (_senderId == 0 || !_sink)
        return VoNTransmitHealth::NotConnected;
    // Grace from transmit start, then a packet must have left recently.
    const auto newest = std::max(_lastPacketAt, _transmitStartAt);
    if (now - newest > kTransmitStallWindow)
        return VoNTransmitHealth::Stalled;
    return VoNTransmitHealth::Transmitting;
}

void VoNClient::onDataPacket(const VoNDataPacket& pkt, const uint8_t* payload)
{
    // Client-local mute: drop a muted sender's voice before it is decoded,
    // queued, or reported to the harness (so it neither plays nor counts).
    if (IsVoiceMuted(static_cast<int>(pkt.channel)))
    {
        ++_muteDrops;
        if (TrapSample(_muteDrops))
            LOG_DEBUG(Audio, "VoN# rx MUTED ch={} drops={}", pkt.channel, _muteDrops);
        return;
    }

    std::lock_guard<std::mutex> lk(_replayerLock);
    auto it = _replayers.find(pkt.channel);
    if (it == _replayers.end())
    {
        // Auto-create replayer on first packet from this sender
        if (_replayers.size() >= MAX_CHANNELS)
            return;
        if (!_codecFactory)
        {
            LOG_WARN(Audio, "VoN# rx NO-CODEC-FACTORY ch={}", pkt.channel);
            return;
        }
        _replayers[pkt.channel] = std::make_unique<VoNReplayer>(_codecFactory());
        it = _replayers.find(pkt.channel);
        LOG_DEBUG(Audio, "VoN# rx replayer-created ch={}", pkt.channel);
    }
    if (!it->second->pushPacket(pkt, payload))
        return;

    // Notify harness (if active) about received VoN data
    if (gVonReceiveCallback)
        gVonReceiveCallback(pkt.channel, 1);
}

void VoNClient::update()
{
    if (!_recorder || !_recorder->isRecording())
        return;

    // Without an assigned sender id the packets would be stamped with
    // channel 0 and the server could never route them — don't send junk;
    // transmitHealth() reports NotConnected instead.
    if (_senderId == 0 || !_sink)
    {
        if (!_txBlockedLogged)
        {
            LOG_WARN(Audio, "VoN# tx BLOCKED sender={} sink={}", _senderId, static_cast<bool>(_sink));
            _txBlockedLogged = true;
        }
        return;
    }

    std::vector<uint8_t> packet;
    while (_recorder->update(_capture, _senderId, _chatChannel, packet))
    {
        _sink(packet);
        _lastPacketAt = std::chrono::steady_clock::now();
        ++_txBurstPackets;
        if (TrapSample(_txBurstPackets))
        {
            const auto* pkt = reinterpret_cast<const VoNDataPacket*>(packet.data());
            LOG_TRACE(Audio, "VoN# tx pkt sender={} n={} origin={} bytes={} ch={}", _senderId, _txBurstPackets,
                      pkt->origin, pkt->size, static_cast<int>(pkt->chatChan));
        }
    }
}

int VoNClient::sendTestTone(int frames, int amplitude)
{
    if (!_codecFactory || !_sink || _senderId == 0 || frames <= 0)
        return 0;

    auto codec = _codecFactory();
    if (!codec)
        return 0;

    const int frameSamples = codec->frameSize();
    std::vector<int16_t> pcm(frameSamples);
    std::vector<uint8_t> enc(codec->maxEncodedSize());
    std::vector<uint8_t> packet;
    const int clampedAmplitude = std::clamp(amplitude, 1, 30000);
    int sent = 0;

    for (int frame = 0; frame < frames; ++frame)
    {
        for (int i = 0; i < frameSamples; ++i)
        {
            const double phase = static_cast<double>(_testToneOrigin + i) * 2.0 * 3.14159265358979323846 * 440.0 /
                                 static_cast<double>(codec->sampleRate());
            pcm[i] = static_cast<int16_t>(std::sin(phase) * clampedAmplitude);
        }

        const int encSize = codec->encode(pcm.data(), frameSamples, enc.data(), static_cast<int>(enc.size()));
        if (encSize <= 0)
            break;

        packet.resize(VoNDataPacket::HEADER_SIZE + encSize);
        auto* pkt = reinterpret_cast<VoNDataPacket*>(packet.data());
        pkt->init(_senderId, _chatChannel, _testToneOrigin, static_cast<uint16_t>(frameSamples),
                  static_cast<uint16_t>(encSize));
        std::memcpy(pkt->payload(), enc.data(), encSize);
        _sink(packet);

        _testToneOrigin += frameSamples;
        ++sent;
    }

    LOG_DEBUG(Audio, "VoN: sent {} synthetic test frames (player={})", sent, _senderId);
    return sent;
}

int VoNClient::pullSpeaker(uint32_t channel, int16_t* out, int maxSamples)
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    auto it = _replayers.find(channel);
    if (it == _replayers.end())
        return 0;
    return it->second->pull(out, maxSamples);
}

void VoNClient::createChannel(uint32_t channel, const std::vector<uint8_t>& /*codecInfo*/)
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    if (_replayers.count(channel))
        return;
    if (!_codecFactory || _replayers.size() >= MAX_CHANNELS)
        return;
    _replayers[channel] = std::make_unique<VoNReplayer>(_codecFactory());
    LOG_DEBUG(Audio, "VoN: channel {} created", channel);
}

void VoNClient::removeChannel(uint32_t channel)
{
    std::lock_guard<std::mutex> lk(_replayerLock);
    _replayers.erase(channel);
    LOG_DEBUG(Audio, "VoN: channel {} removed", channel);
}

bool VoNClient::hasChannel(uint32_t channel) const
{
    return _replayers.count(channel) > 0;
}

std::vector<uint32_t> VoNClient::activeChannels() const
{
    std::vector<uint32_t> ids;
    ids.reserve(_replayers.size());
    for (auto& [id, _] : _replayers)
        ids.push_back(id);
    return ids;
}

// --- VoNServer ---

void VoNServer::setRouting(uint32_t sender, VoNChatChannel ch, const std::vector<uint32_t>& targets)
{
    std::lock_guard<std::mutex> lk(_routeLock);
    if (targets.empty())
    {
        // Remove route so that packets arriving before the next
        // SetVoiceChannel are buffered (pending) instead of silently
        // routed to an empty target list.
        _routes.erase(sender);
        LOG_DEBUG(Audio, "VoN# srv route- sender={} ch={}", sender, static_cast<int>(ch));
        return;
    }
    _routes[sender] = {ch, targets};
    std::string targetList;
    for (uint32_t t : targets)
    {
        if (!targetList.empty())
            targetList += ',';
        targetList += std::to_string(t);
    }
    LOG_DEBUG(Audio, "VoN# srv route+ sender={} ch={} targets=[{}]", sender, static_cast<int>(ch), targetList);

    // Flush any packets that arrived before routing was established
    flushPending(sender, _routes[sender]);
}

void VoNServer::onDataPacket(const void* raw, int rawSize)
{
    VoNDataPacket pkt;
    if (!vonReadDataPacket(raw, rawSize, pkt))
    {
        LOG_WARN(Audio, "VoN srv: invalid packet ({}B)", rawSize);
        return;
    }

    std::lock_guard<std::mutex> lk(_routeLock);
    auto it = _routes.find(pkt.channel);
    if (it == _routes.end())
    {
        // Buffer packet until routing is established (race condition fix)
        auto& pending = _pending[pkt.channel];
        if (static_cast<int>(pending.size()) < MAX_PENDING)
        {
            pending.push_back({std::vector<uint8_t>(reinterpret_cast<const uint8_t*>(raw),
                                                    reinterpret_cast<const uint8_t*>(raw) + rawSize)});
            if (pending.size() == 1 || pending.size() % 25 == 0)
                LOG_DEBUG(Audio, "VoN# srv NO-ROUTE pend sender={} origin={} pending={}", pkt.channel, pkt.origin,
                          pending.size());
        }
        else
        {
            LOG_WARN(Audio, "VoN# srv NO-ROUTE overflow-drop sender={} origin={} (cap {})", pkt.channel, pkt.origin,
                     MAX_PENDING);
        }
        return;
    }

    if (it->second.channel != pkt.chatChan)
    {
        LOG_WARN(Audio, "VoN# srv CH-DROP sender={} pktCh={} routeCh={} origin={}", pkt.channel,
                 static_cast<int>(pkt.chatChan), static_cast<int>(it->second.channel), pkt.origin);
        return;
    }

    ++it->second.fwdCount;
    if (TrapSample(it->second.fwdCount))
        LOG_TRACE(Audio, "VoN# srv fwd sender={} n={} origin={} targets={} fwd-hook={}", pkt.channel,
                  it->second.fwdCount, pkt.origin, it->second.targets.size(), static_cast<bool>(_forward));
    for (uint32_t target : it->second.targets)
    {
        if (target != pkt.channel && _forward)
            _forward(target, raw, rawSize);
    }
}

void VoNServer::removePlayer(uint32_t channel)
{
    std::lock_guard<std::mutex> lk(_routeLock);
    _routes.erase(channel);
    _pending.erase(channel);
    LOG_DEBUG(Audio, "VoN srv: removed player ch={}", channel);
}

void VoNServer::flushPending(uint32_t sender, const Route& route)
{
    auto pit = _pending.find(sender);
    if (pit == _pending.end() || pit->second.empty())
        return;

    int forwarded = 0;
    int dropped = 0;
    for (auto& pp : pit->second)
    {
        if (static_cast<int>(pp.data.size()) < VoNDataPacket::HEADER_SIZE)
            continue;

        VoNDataPacket pkt;
        std::memcpy(&pkt, pp.data.data(), VoNDataPacket::HEADER_SIZE);
        if (!pkt.isValid() || pkt.chatChan != route.channel)
        {
            ++dropped;
            continue;
        }

        ++forwarded;
        for (uint32_t target : route.targets)
        {
            if (target != sender && _forward)
                _forward(target, pp.data.data(), static_cast<int>(pp.data.size()));
        }
    }
    LOG_DEBUG(Audio, "VoN# srv flush sender={} fwd={} chDrop={}", sender, forwarded, dropped);
    _pending.erase(pit);
}

#endif // POSEIDON_USE_RUST

// --- VoNSystem ---

void VoNSystem::initClient()
{
    _client = std::make_unique<VoNClient>();
    LOG_DEBUG(Audio, "VoN: system client created");
}
void VoNSystem::initServer()
{
    _server = std::make_unique<VoNServer>();
    LOG_DEBUG(Audio, "VoN: system server created");
}

void VoNSystem::shutdown()
{
    if (_client)
        _client->closeCapture();
    _client.reset();
    _server.reset();
    LOG_DEBUG(Audio, "VoN: system shutdown");
}

} // namespace Poseidon
