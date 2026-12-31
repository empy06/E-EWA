#pragma once

// An OpenAL that writes down every call and does what the script says. Its twin is
// Difftest/src/ops/audio/openal.rs.

#include "audio_script.hpp"

#include <PoseidonOpenAL/OpenALRuntime.hpp>

#include <algorithm>
#include <deque>
#include <map>
#include <vector>

namespace FakeAl
{
struct Source
{
    int state = AL_INITIAL;
    std::deque<unsigned> queue;
    int processed = 0;
    int byteOffset = 0;
    float seconds = 0;
    float pitch = 1;
};

struct State
{
    std::string log;
    int error = AL_NO_ERROR;
    int failIn = 0;          // this many calls from now, one fails
    bool queriesFail = true; // whether that may also be one that asks for something or stops a source
    unsigned lastId = 0;
    uintptr_t lastDevice = 0;
    std::map<unsigned, Source> sources;
    int devices = 2; // how many there are
    bool oldListOnly = false;
    bool efx = true;
    int captured = 0; // samples from the microphone that wait
    int16_t nextSample = 0;
    std::string strings;
};

inline State& Get()
{
    static State state;
    return state;
}

// Every call except alGetError comes here. Returns whether it works.
inline bool Call(const std::string& text)
{
    State& al = Get();
    al.log += text + "\n";
    if (al.failIn > 0 && --al.failIn == 0)
    {
        al.error = AL_OUT_OF_MEMORY;
        return false;
    }
    return true;
}

inline bool Query(const std::string& text)
{
    if (Get().queriesFail)
    {
        return Call(text);
    }
    Get().log += text + "\n";
    return true;
}

inline std::string Join(const char* name)
{
    return name;
}
template <class... Rest>
std::string Join(const char* name, float value, Rest... rest);
template <class... Rest>
std::string Join(const char* name, int64_t value, Rest... rest);
template <class... Rest>
std::string Join(const char* name, float value, Rest... rest)
{
    return Join((name + (" " + Hex(value))).c_str(), rest...);
}
template <class... Rest>
std::string Join(const char* name, int64_t value, Rest... rest)
{
    return Join((name + (" " + std::to_string(value))).c_str(), rest...);
}
inline int64_t I(int64_t value)
{
    return value;
}
template <class T>
int64_t P(T* device)
{
    return static_cast<int64_t>(reinterpret_cast<uintptr_t>(device));
}

inline void Generate(const char* name, int count, unsigned* ids)
{
    if (Call(Join(name, I(count))))
    {
        for (int i = 0; i < count; i++)
        {
            ids[i] = ++Get().lastId;
        }
    }
}

inline void Delete(const char* name, int count, const unsigned* ids)
{
    std::string text = name;
    for (int i = 0; i < count; i++)
    {
        text += " " + std::to_string(ids[i]);
    }
    Call(text);
}

inline uint64_t Hash(const void* data, size_t size)
{
    uint64_t hash = 0xcbf29ce484222325;
    for (size_t i = 0; i < size; i++)
    {
        hash = (hash ^ static_cast<const uint8_t*>(data)[i]) * 0x100000001b3;
    }
    return hash;
}

// Plays, for all sources: how many buffers end, and where in the next one it is.
inline void Advance(int buffers, int byteOffset, float seconds)
{
    for (auto& [id, source] : Get().sources)
    {
        if (source.state == AL_PLAYING)
        {
            source.processed = std::min(source.processed + buffers, static_cast<int>(source.queue.size()));
            source.byteOffset = byteOffset;
            source.seconds = seconds;
            if (source.processed == static_cast<int>(source.queue.size()) && buffers > 0)
            {
                source.state = AL_STOPPED;
            }
        }
    }
}

inline void Install()
{
    OpenALRuntime::Api api;
#undef alAuxiliaryEffectSloti
#undef alBufferData
#undef alDeleteAuxiliaryEffectSlots
#undef alDeleteBuffers
#undef alDeleteEffects
#undef alDeleteSources
#undef alDistanceModel
#undef alDopplerFactor
#undef alEffectf
#undef alEffectfv
#undef alEffecti
#undef alGenAuxiliaryEffectSlots
#undef alGenBuffers
#undef alGenEffects
#undef alGenSources
#undef alGetError
#undef alGetSourcef
#undef alGetSource3f
#undef alGetSourcei
#undef alListener3f
#undef alListenerf
#undef alListenerfv
#undef alSource3f
#undef alSource3i
#undef alSourcePause
#undef alSourcePlay
#undef alSourceQueueBuffers
#undef alSourceRewind
#undef alSourceStop
#undef alSourceUnqueueBuffers
#undef alSourcef
#undef alSourcei
#undef alcCaptureCloseDevice
#undef alcCaptureOpenDevice
#undef alcCaptureSamples
#undef alcCaptureStart
#undef alcCaptureStop
#undef alcCloseDevice
#undef alcCreateContext
#undef alcDestroyContext
#undef alcGetIntegerv
#undef alcGetString
#undef alcIsExtensionPresent
#undef alcMakeContextCurrent
#undef alcOpenDevice
#undef alcProcessContext
#undef alcSuspendContext
    api.alAuxiliaryEffectSloti = [](ALuint id, ALenum what, ALint value) noexcept
    { Call(Join("effect_slot_i", I(id), I(what), I(value))); };
    api.alBufferData = [](ALuint id, ALenum format, const ALvoid* data, ALsizei size, ALsizei frequency) noexcept
    {
        char hash[24];
        snprintf(hash, sizeof(hash), " %016llx", static_cast<unsigned long long>(Hash(data, size)));
        Call(Join("buffer_data", I(id), I(format), I(size), I(frequency)) + hash);
    };
    api.alDeleteAuxiliaryEffectSlots = [](ALsizei n, const ALuint* ids) noexcept
    { Delete("delete_effect_slot", n, ids); };
    api.alDeleteBuffers = [](ALsizei n, const ALuint* ids) noexcept { Delete("delete_buffers", n, ids); };
    api.alDeleteEffects = [](ALsizei n, const ALuint* ids) noexcept { Delete("delete_effect", n, ids); };
    api.alDeleteSources = [](ALsizei n, const ALuint* ids) noexcept
    {
        Delete("delete_source", n, ids);
        Get().sources.erase(*ids);
    };
    api.alDistanceModel = [](ALenum model) noexcept { Call(Join("distance_model", I(model))); };
    api.alDopplerFactor = [](ALfloat factor) noexcept { Call(Join("doppler_factor", factor)); };
    api.alEffectf = [](ALuint id, ALenum what, ALfloat value) noexcept
    { Call(Join("effect_f", I(id), I(what), value)); };
    api.alEffectfv = [](ALuint id, ALenum what, const ALfloat* v) noexcept
    { Call(Join("effect_3f", I(id), I(what), v[0], v[1], v[2])); };
    api.alEffecti = [](ALuint id, ALenum what, ALint value) noexcept
    { Call(Join("effect_i", I(id), I(what), I(value))); };
    api.alGenAuxiliaryEffectSlots = [](ALsizei n, ALuint* ids) noexcept { Generate("gen_effect_slot", n, ids); };
    api.alGenBuffers = [](ALsizei n, ALuint* ids) noexcept { Generate("gen_buffers", n, ids); };
    api.alGenEffects = [](ALsizei n, ALuint* ids) noexcept { Generate("gen_effect", n, ids); };
    api.alGenSources = [](ALsizei n, ALuint* ids) noexcept { Generate("gen_source", n, ids); };
    api.alGetError = []() noexcept -> ALenum
    {
        State& al = Get();
        const int error = al.error;
        al.error = AL_NO_ERROR;
        al.log += Join("get_error", I(error)) + "\n";
        return error;
    };
    api.alGetSourcef = [](ALuint id, ALenum what, ALfloat* value) noexcept
    {
        if (Query(Join("get_source_f", I(id), I(what))))
        {
            const Source& source = Get().sources[id];
            *value = what == AL_PITCH ? source.pitch : source.seconds;
        }
    };
    api.alGetSource3f = [](ALuint, ALenum, ALfloat*, ALfloat*, ALfloat*) noexcept { Call("get_source_3f"); };
    api.alGetSourcei = [](ALuint id, ALenum what, ALint* value) noexcept
    {
        if (Query(Join("get_source_i", I(id), I(what))))
        {
            const Source& source = Get().sources[id];
            *value = what == AL_SOURCE_STATE        ? source.state
                     : what == AL_BUFFERS_QUEUED    ? static_cast<int>(source.queue.size())
                     : what == AL_BUFFERS_PROCESSED ? source.processed
                                                    : source.byteOffset;
        }
    };
    api.alListener3f = [](ALenum what, ALfloat x, ALfloat y, ALfloat z) noexcept
    { Call(Join("listener_3f", I(what), x, y, z)); };
    api.alListenerf = [](ALenum what, ALfloat value) noexcept { Call(Join("listener_f", I(what), value)); };
    api.alListenerfv = [](ALenum, const ALfloat* v) noexcept
    { Call(Join("listener_orientation", v[0], v[1], v[2], v[3], v[4], v[5])); };
    api.alSource3f = [](ALuint id, ALenum what, ALfloat x, ALfloat y, ALfloat z) noexcept
    { Call(Join("source_3f", I(id), I(what), x, y, z)); };
    api.alSource3i = [](ALuint id, ALenum what, ALint x, ALint y, ALint z) noexcept
    { Call(Join("source_3i", I(id), I(what), I(x), I(y), I(z))); };
    api.alSourcePause = [](ALuint id) noexcept
    {
        Source& source = Get().sources[id];
        if (Call(Join("source_pause", I(id))) && source.state == AL_PLAYING)
        {
            source.state = AL_PAUSED;
        }
    };
    api.alSourcePlay = [](ALuint id) noexcept
    {
        if (Call(Join("source_play", I(id))))
        {
            Get().sources[id].state = AL_PLAYING;
        }
    };
    api.alSourceQueueBuffers = [](ALuint id, ALsizei n, const ALuint* ids) noexcept
    {
        if (Call(Join("source_queue_buffer", I(id), I(ids[0]))))
        {
            Get().sources[id].queue.insert(Get().sources[id].queue.end(), ids, ids + n);
        }
    };
    api.alSourceRewind = [](ALuint id) noexcept
    {
        if (Call(Join("source_rewind", I(id))))
        {
            Get().sources[id].state = AL_INITIAL;
        }
    };
    api.alSourceStop = [](ALuint id) noexcept
    {
        if (Query(Join("source_stop", I(id))))
        {
            Source& source = Get().sources[id];
            source.state = AL_STOPPED;
            source.processed = static_cast<int>(source.queue.size());
        }
    };
    api.alSourceUnqueueBuffers = [](ALuint id, ALsizei, ALuint* ids) noexcept
    {
        Source& source = Get().sources[id];
        if (Query(Join("source_unqueue_buffer", I(id))) && source.processed > 0)
        {
            source.processed--;
            *ids = source.queue.front();
            source.queue.pop_front();
        }
    };
    api.alSourcef = [](ALuint id, ALenum what, ALfloat value) noexcept
    {
        if (Call(Join("source_f", I(id), I(what), value)) && what == AL_PITCH)
        {
            Get().sources[id].pitch = value;
        }
    };
    api.alSourcei = [](ALuint id, ALenum what, ALint value) noexcept
    { Call(Join("source_i", I(id), I(what), I(value))); };

    api.alcCaptureCloseDevice = [](ALCdevice* device) noexcept -> ALCboolean
    { return Call(Join("capture_close_device", P(device))); };
    api.alcCaptureOpenDevice = [](const ALCchar* name, ALCuint frequency, ALCenum format,
                                  ALCsizei samples) noexcept -> ALCdevice*
    {
        const bool good =
            Call(Join("capture_open_device", I(frequency), I(format), I(samples)) + " " + (name ? name : "default"));
        return good ? reinterpret_cast<ALCdevice*>(++Get().lastDevice) : nullptr;
    };
    api.alcCaptureSamples = [](ALCdevice* device, ALCvoid* samples, ALCsizei count) noexcept
    {
        Call(Join("capture_samples", P(device), I(count)));
        for (int i = 0; i < count; i++)
        {
            static_cast<int16_t*>(samples)[i] = Get().nextSample;
            Get().nextSample = static_cast<int16_t>(Get().nextSample * 13 + 7);
        }
        Get().captured -= count;
    };
    api.alcCaptureStart = [](ALCdevice* device) noexcept { Call(Join("capture_start", P(device))); };
    api.alcCaptureStop = [](ALCdevice* device) noexcept { Call(Join("capture_stop", P(device))); };
    api.alcCloseDevice = [](ALCdevice* device) noexcept -> ALCboolean { return Call(Join("close_device", P(device))); };
    api.alcCreateContext = [](ALCdevice* device, const ALCint*) noexcept -> ALCcontext*
    { return Call(Join("create_context", P(device))) ? reinterpret_cast<ALCcontext*>(++Get().lastDevice) : nullptr; };
    api.alcDestroyContext = [](ALCcontext* context) noexcept { Call(Join("destroy_context", P(context))); };
    api.alcGetIntegerv = [](ALCdevice* device, ALCenum what, ALCsizei, ALCint* value) noexcept
    {
        if (Query(Join("get_integer", P(device), I(what))))
        {
            *value = Get().captured;
        }
    };
    api.alcGetString = [](ALCdevice* device, ALCenum what) noexcept -> const ALCchar*
    {
        State& al = Get();
        if (!Call(Join("get_string", P(device), I(what))))
        {
            return nullptr;
        }
        al.strings = "device " + std::to_string(what);
        if (!device)
        {
            al.strings.clear();
            // Only for the older of the two lists.
            const int count = what == ALC_ALL_DEVICES_SPECIFIER && al.oldListOnly ? 0 : al.devices;
            for (int i = 0; i < count; i++)
            {
                al.strings += "device " + std::to_string(i);
                al.strings += '\0';
            }
        }
        al.strings += '\0';
        return al.strings.c_str();
    };
    api.alcIsExtensionPresent = [](ALCdevice* device, const ALCchar*) noexcept -> ALCboolean
    { return Call(Join("has_efx", P(device))) && Get().efx; };
    api.alcMakeContextCurrent = [](ALCcontext* context) noexcept -> ALCboolean
    { return Call(Join("make_context_current", P(context))); };
    api.alcOpenDevice = [](const ALCchar* name) noexcept -> ALCdevice*
    {
        const bool good = Call(std::string("open_device ") + (name ? name : "default"));
        return good ? reinterpret_cast<ALCdevice*>(++Get().lastDevice) : nullptr;
    };
    api.alcProcessContext = [](ALCcontext* context) noexcept { Call(Join("process_context", P(context))); };
    api.alcSuspendContext = [](ALCcontext* context) noexcept { Call(Join("suspend_context", P(context))); };

    OpenALRuntime::detail::GetApiStorage() = api;
    OpenALRuntime::detail::LoadAttempted() = true;
    OpenALRuntime::detail::LoadSucceeded() = true;
}

inline void WriteLog(Oracle::Dump& out)
{
    std::string& log = Get().log;
    size_t from = 0;
    while (from < log.size())
    {
        const size_t end = log.find('\n', from);
        out.Text("call", log.substr(from, end - from));
        from = end + 1;
    }
    log.clear();
}
} // namespace FakeAl
