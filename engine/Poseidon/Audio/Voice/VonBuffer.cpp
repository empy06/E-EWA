#include <Poseidon/Audio/Voice/VonBuffer.hpp>
#include <algorithm>
#include <cstring>
#if POSEIDON_USE_RUST
#include <PoseidonRs/Audio.h>
#endif

namespace Poseidon
{
#if POSEIDON_USE_RUST
VoNJitterBuffer::VoNJitterBuffer(int capacity, int frameSamples) : _rust(prs_jitter_new(capacity, frameSamples)) {}

VoNJitterBuffer::~VoNJitterBuffer()
{
    prs_jitter_free(_rust);
}

VoNJitterPush VoNJitterBuffer::push(uint64_t origin, const int16_t* pcm, int samples)
{
    return static_cast<VoNJitterPush>(prs_jitter_push(_rust, origin, pcm, samples));
}

int VoNJitterBuffer::pull(int16_t* out, int maxSamples)
{
    return prs_jitter_pull(_rust, out, maxSamples);
}

void VoNJitterBuffer::reset()
{
    prs_jitter_reset(_rust);
}

int VoNJitterBuffer::buffered() const
{
    return prs_jitter_get_info(_rust).buffered;
}

bool VoNJitterBuffer::started() const
{
    return prs_jitter_get_info(_rust).started;
}

uint64_t VoNJitterBuffer::nextOrigin() const
{
    return prs_jitter_get_info(_rust).next_origin;
}

int VoNJitterBuffer::underrunGapFrames() const
{
    return prs_jitter_get_info(_rust).gaps;
}
#else
VoNJitterBuffer::VoNJitterBuffer(int capacity, int frameSamples) : _capacity(capacity), _frameSamples(frameSamples)
{
    _ring.resize(capacity);
    for (auto& f : _ring)
        f.pcm.resize(frameSamples, 0);
}

VoNJitterPush VoNJitterBuffer::push(uint64_t origin, const int16_t* pcm, int samples)
{
    if (samples != _frameSamples)
        return VoNJitterPush::BadSize;

    if (!_started)
    {
        _nextOrigin = origin;
        _started = true;
    }

    // Accept earlier packets if within capacity (out-of-order arrival before pull)
    if (origin < _nextOrigin)
    {
        // Compared with all 64 bits: the origin comes from the network.
        if ((_nextOrigin - origin) / _frameSamples >= static_cast<uint64_t>(_capacity))
            return VoNJitterPush::TooOld;
        _nextOrigin = origin; // shift base back
    }

    // Far ahead of the play cursor: the sender skipped past the buffer
    // window (burst gap, capture backlog, sustained loss). Voice frames
    // are unreliable and never retransmitted, so the frames the cursor
    // waits for can no longer arrive — resync to the new stream position
    // instead of muting the sender forever.
    bool resynced = false;
    if ((origin - _nextOrigin) / _frameSamples >= static_cast<uint64_t>(_capacity))
    {
        for (auto& f : _ring)
            f.valid = false;
        _nextOrigin = origin;
        resynced = true;
    }

    // Duplicate check + find free slot (linear scan, origin-keyed)
    int freeSlot = -1;
    for (int i = 0; i < _capacity; ++i)
    {
        if (_ring[i].valid && _ring[i].origin == origin)
            return VoNJitterPush::Duplicate;
        if (!_ring[i].valid && freeSlot < 0)
            freeSlot = i;
    }
    if (freeSlot < 0)
        return VoNJitterPush::Full;

    _ring[freeSlot].origin = origin;
    _ring[freeSlot].valid = true;
    std::memcpy(_ring[freeSlot].pcm.data(), pcm, samples * sizeof(int16_t));
    return resynced ? VoNJitterPush::Resync : VoNJitterPush::Accepted;
}

int VoNJitterBuffer::pull(int16_t* out, int maxSamples)
{
    if (!_started || maxSamples < _frameSamples)
        return 0;

    // Find the slot for _nextOrigin
    int idx = -1;
    bool anyValid = false;
    for (int i = 0; i < _capacity; ++i)
    {
        // A frame whose origin is not a whole number of frames away from the
        // others never has its turn. Drop it once the cursor has passed it,
        // or there is silence without end.
        if (_ring[i].valid && static_cast<int64_t>(_ring[i].origin - _nextOrigin) < 0)
            _ring[i].valid = false;
        if (_ring[i].valid)
        {
            anyValid = true;
            if (_ring[i].origin == _nextOrigin)
                idx = i;
        }
    }

    // Buffer fully drained — signal caller to stop pulling
    if (idx < 0 && !anyValid)
        return 0;

    if (idx >= 0)
    {
        std::memcpy(out, _ring[idx].pcm.data(), _frameSamples * sizeof(int16_t));
        _ring[idx].valid = false;
    }
    else
    {
        // Gap during active speech — output silence to keep stream
        // continuous, and tick the underrun counter so callers /
        // tests / load regressions can observe the loss event
        // (audio-invariants A-31).
        std::memset(out, 0, _frameSamples * sizeof(int16_t));
        ++_underrunGapFrames;
    }

    _nextOrigin += _frameSamples;
    return _frameSamples;
}

void VoNJitterBuffer::reset()
{
    for (auto& f : _ring)
        f.valid = false;
    _nextOrigin = 0;
    _started = false;
    _underrunGapFrames = 0;
}

int VoNJitterBuffer::buffered() const
{
    int count = 0;
    for (auto& f : _ring)
        if (f.valid)
            ++count;
    return count;
}
#endif

} // namespace Poseidon
