#pragma once
// VoN jitter buffer — reorder, dedup, and smooth voice packet delivery

#include <cstdint>
#include <cstring>
#include <vector>

#if POSEIDON_USE_RUST
struct prs_jitter;
#endif

namespace Poseidon
{
// What VoNJitterBuffer::push did with a frame — callers log the non-Accepted
// outcomes, which are exactly the events that eat audio.
enum class VoNJitterPush : uint8_t
{
    Accepted = 0,
    BadSize,   // samples != frameSamples
    Duplicate, // origin already buffered
    TooOld,    // behind the play cursor beyond capacity
    Resync,    // far ahead — buffer jumped to the new stream position
    Full       // no free slot
};

class VoNJitterBuffer
{
  public:
    // capacity = max frames buffered, frameSamples = samples per codec frame
    explicit VoNJitterBuffer(int capacity = 16, int frameSamples = 320);
#if POSEIDON_USE_RUST
    ~VoNJitterBuffer();
    VoNJitterBuffer(const VoNJitterBuffer&) = delete;
    VoNJitterBuffer& operator=(const VoNJitterBuffer&) = delete;
#endif

    // Push a decoded frame with its origin sample offset
    VoNJitterPush push(uint64_t origin, const int16_t* pcm, int samples);

    // Pull next frame in order. Returns samples written (frameSamples or 0).
    // If gap detected, writes silence. If empty, returns 0.
    int pull(int16_t* out, int maxSamples);

    void reset();
    int buffered() const; // number of frames currently queued
    bool empty() const { return buffered() == 0; }
#if POSEIDON_USE_RUST
    bool started() const;
    uint64_t nextOrigin() const;
#else
    bool started() const { return _started; }
    uint64_t nextOrigin() const { return _nextOrigin; }
#endif

    // Session-cumulative count of frames where pull() emitted silence
    // because the expected origin slot was empty — audio-invariants A-31.
    // Each underrun is a real network-loss / late-arrival event, not a
    // shutdown-quiet frame.  Reset by reset().
#if POSEIDON_USE_RUST
    int underrunGapFrames() const;

  private:
    prs_jitter* _rust;
#else
    int underrunGapFrames() const { return _underrunGapFrames; }

  private:
    struct Frame
    {
        uint64_t origin = 0;
        bool valid = false;
        std::vector<int16_t> pcm;
    };

    std::vector<Frame> _ring;
    int _capacity;
    int _frameSamples;
    uint64_t _nextOrigin = 0; // next expected origin
    bool _started = false;
    int _underrunGapFrames = 0; // session-cumulative gap-fill events (A-31)
#endif
};

} // namespace Poseidon
