// Reaches into the classes, whichever language does their work.
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <deque>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <unordered_map>
#include <vector>
#define private public
#define protected public
#include <PoseidonOpenAL/SoundSystemOAL.hpp>
#include <PoseidonOpenAL/WaveOAL.hpp>
#undef private
#undef protected

#include "audio_openal.hpp"

#include <Poseidon/Core/TaskPool.hpp>
#include <PoseidonOpenAL/EFXPresets.hpp>

#include <AL/alext.h>

#include <unistd.h>

using namespace Poseidon;

PRIVATE_MEMBER(AllWaves, SoundSystemOAL, _waves, std::vector<WaveOAL*> SoundSystemOAL::*)
PRIVATE_MEMBER(AudioMutex, SoundSystemOAL, _audioMutex, std::recursive_mutex SoundSystemOAL::*)
PRIVATE_MEMBER(StopThread, SoundSystemOAL, StopStreamThread, void (SoundSystemOAL::*)())
#if POSEIDON_USE_RUST
PRIVATE_MEMBER(Cache, SoundSystemOAL, _pcmCache, Audio::PcmCache SoundSystemOAL::*)
PRIVATE_MEMBER(RustSound, SoundSystemOAL, _rust, prs_sound* SoundSystemOAL::*)
#endif

namespace
{
// A sound file made of a number. It may be shorter than it says.
class ScriptedStream : public WaveStream
{
  public:
    ScriptedStream(int seed, const WAVEFORMATEX& format, int size, int real)
        : _seed(seed), _format(format), _size(size), _real(real)
    {
    }
    int GetUncompressedSize() const override { return _size; }
    void GetFormat(WAVEFORMATEX& format) const override { format = _format; }
    int GetData(void* data, int offset, int size) const override
    {
        if (!GetGlobalTaskPool())
        {
            FakeAl::Get().log += "read " + std::to_string(offset) + " " + std::to_string(size) + "\n";
        }
        const int count = std::min(size, _real - offset);
        for (int i = 0; i < count; i++)
        {
            static_cast<uint8_t*>(data)[i] = static_cast<uint8_t>((offset + i) * 7 + _seed);
        }
        return count;
    }
    bool IsFromBank(QFBank*) const override { return false; }

  private:
    int _seed;
    WAVEFORMATEX _format;
    int _size, _real;
};

// The same number always gives the same file.
Ref<WaveStream> MakeStream(int number, int size)
{
    static const DWORD rates[] = {22050, 11025, 44100, 7, 0, 1000, 3000000000};
    WAVEFORMATEX format{};
    format.wFormatTag = 1;
    format.nChannels = static_cast<WORD>(number % 11 == 10 ? 0 : 1 + number % 2);
    format.wBitsPerSample = static_cast<WORD>(number % 13 == 12 ? 0 : number % 3 == 2 ? 8 : 16);
    format.nSamplesPerSec = number < 20 ? rates[number % 3] : rates[number % 7];
    format.nBlockAlign = static_cast<WORD>(format.nChannels * format.wBitsPerSample / 8);
    format.nAvgBytesPerSec = format.nSamplesPerSec * format.nBlockAlign;
    const int real = number % 7 == 6 ? size / 2 : number % 17 == 16 ? 0 : size;
    return new ScriptedStream(number, format, size, real);
}

#if POSEIDON_USE_RUST
prs_sound_file FileOf(const WaveStream& stream)
{
    prs_sound_file file;
    file.context = const_cast<WaveStream*>(&stream);
    file.read = [](void* context, uint8_t* to, int32_t offset, int32_t size) -> int32_t
    { return static_cast<const WaveStream*>(context)->GetData(to, offset, size); };
    WAVEFORMATEX format;
    stream.GetFormat(format);
    memcpy(file.format, &format, sizeof(format));
    file.size = stream.GetUncompressedSize();
    return file;
}
#endif

// What the constructor for a name does, with a stream from here.
WaveOAL* MakeWave(SoundSystemOAL& sys, const std::string& name, bool streamed, bool is3D, int number, int size)
{
    // The streaming thread must not see it half made.
    const std::lock_guard lock(sys.*Reach(AudioMutex()));
    const Ref<WaveStream> stream = MakeStream(number, size);
#if POSEIDON_USE_RUST
    auto* wave = new WaveOAL(&sys, stream, is3D);
    prs_wave_free(wave->_rust);
    const prs_sound_file file = FileOf(*stream);
    wave->SetRust(prs_wave_new(reinterpret_cast<const uint8_t*>(name.data()), name.size(), streamed, is3D, &file,
                               (sys.*Reach(Cache())).Handle(), sys.*Reach(RustSound())));
#else
    auto* wave = new WaveOAL(&sys, 0.f);
    wave->_is3D = wave->_createdAs3D = is3D;
    wave->_state.frequency = 0;
    wave->_state.sSize = 0;
    wave->_stream = stream;
    wave->LoadHeader();
#endif
    wave->_isStreamed = streamed;
    wave->SetName(name.c_str());
    return wave;
}

// CreateWaveFromMemory without a real file.
WaveOAL* MakeMemoryWave(SoundSystemOAL& sys, bool is3D, int number)
{
    // All of the same size, because they are mixed up in the cache.
    const Ref<WaveStream> stream = MakeStream(number, number % 5 == 0 ? 0 : 3000);
#if POSEIDON_USE_RUST
    return new WaveOAL(&sys, stream, is3D);
#else
    auto* wave = new WaveOAL(&sys, 0.f);
    wave->_is3D = wave->_createdAs3D = is3D;
    wave->_stream = stream;
    wave->LoadHeader();
    return wave;
#endif
}

struct Context : RefCount
{
    int number;
    bool again;
};

void Notify(const char* what, RefCount* context)
{
    FakeAl::Get().log += std::string(what) + " " + std::to_string(static_cast<Context*>(context)->number) + "\n";
}

// One pass of StreamPumpLoop. In the middle of it, the main thread may do something.
template <class Between>
void Pump(SoundSystemOAL& sys, Between between)
{
    std::vector<WaveOAL*> toDecode;
    for (auto* wave : sys.*Reach(AllWaves()))
    {
        if (wave && wave->IsStreamed() && wave->PumpDrainUpload())
        {
            toDecode.push_back(wave);
        }
    }
    between();
    for (auto* wave : toDecode)
    {
        wave->DecodeQueuedChunk();
    }
}

bool Follows(const WaveOAL* wave, const WaveOAL* first)
{
    for (; first; first = first->_queueNext)
    {
        if (first == wave)
        {
            return true;
        }
    }
    return false;
}

void Describe(Oracle::Dump& out, WaveOAL& wave)
{
    std::string text = std::to_string(static_cast<int>(wave.State()));
    for (int value : {static_cast<int>(wave.GetLoadState()), static_cast<int>(wave.IsMuted()),
                      static_cast<int>(wave.IsWaiting()), static_cast<int>(wave.Get3D()),
                      static_cast<int>(wave.GetKind()), static_cast<int>(wave.AccommodationEnabled())})
    {
        text += " " + std::to_string(value);
    }
    for (float value : {wave.GetLength(), wave.GetVolume(), wave.GetVolumeAdjust(), wave.GetAccommodation(),
                        wave.GetFileMaxVolume(), wave.GetFileAvgVolume()})
    {
        text += " " + Hex(value);
    }
    out.Text("wave", text);
}

void DescribeSystem(Oracle::Dump& out, SoundSystemOAL& sys)
{
    std::string text;
    for (float value : {sys.GetCDVolume(), sys.GetWaveVolume(), sys.GetSpeechVolume(), sys.ListenerGainForTest()})
    {
        text += Hex(value) + " ";
    }
    const AudioCounters counters = sys.GetCounters();
    for (int value : {static_cast<int>(sys.GetEAX()), static_cast<int>(sys.ContextSuspendedForTest()),
                      counters.active2D, counters.active3D, counters.paused, counters.suppressedMusic,
                      counters.allocFailures, sys.WaveCacheEntries(), sys.WaveCacheHits()})
    {
        text += std::to_string(value) + " ";
    }
    out.Text("system", text);
}

Vector3 ReadVector(Script& script)
{
    const float x = script.Float(), y = script.Float(), z = script.Float();
    return Vector3(x, y, z);
}

void SetListener(SoundSystemOAL& sys, Script& script)
{
    const Vector3 pos = ReadVector(script), vel = ReadVector(script);
    const Vector3 dir = ReadVector(script), up = ReadVector(script);
    sys.SetListener(pos, vel, dir, up);
}

// The settings are read from and written to a folder of their own.
void EnterEmptyFolder()
{
    // It stays if the process crashes.
    const char* parent = getenv("TMPDIR");
    std::string folder = std::string(parent ? parent : "/tmp") + "/audio_wave_XXXXXX";
    if (!mkdtemp(folder.data()) || chdir(folder.c_str()) != 0)
    {
        abort();
    }
}

void LeaveFolder()
{
    char folder[256];
    if (getcwd(folder, sizeof(folder)))
    {
        unlink("audio.cfg");
        rmdir(folder);
    }
}
} // namespace

// The real OpenAL, with a device that only renders to memory.
namespace Loopback
{
LPALCLOOPBACKOPENDEVICESOFT openDevice;
LPALCRENDERSAMPLESSOFT render;
ALCdevice* device;
decltype(&alcCreateContext) createContext;

void Install()
{
    if (!OpenALRuntime::EnsureLoaded())
    {
        abort();
    }
    OpenALRuntime::Api& api = OpenALRuntime::detail::GetApiStorage();
    using OpenALRuntime::detail::LookupSymbol;
    openDevice = reinterpret_cast<LPALCLOOPBACKOPENDEVICESOFT>(LookupSymbol("alcLoopbackOpenDeviceSOFT"));
    render = reinterpret_cast<LPALCRENDERSAMPLESSOFT>(LookupSymbol("alcRenderSamplesSOFT"));
    createContext = api.alcCreateContext;
    api.alcOpenDevice = [](const ALCchar*) noexcept -> ALCdevice* { return device = openDevice(nullptr); };
    api.alcCreateContext = [](ALCdevice* of, const ALCint*) noexcept -> ALCcontext*
    {
        const ALCint format[] = {
            ALC_FORMAT_TYPE_SOFT, ALC_FLOAT_SOFT, ALC_FORMAT_CHANNELS_SOFT, ALC_STEREO_SOFT, ALC_FREQUENCY, 44100, 0};
        return createContext(of, format);
    };
}

void Render(int frames)
{
    std::vector<float> samples(2 * frames);
    render(device, samples.data(), frames);
    float loudest = 0;
    for (float sample : samples)
    {
        loudest = std::max(loudest, std::abs(sample));
    }
    char text[80];
    snprintf(text, sizeof(text), "rendered %d %d %016llx\n", frames, static_cast<int>(loudest * 1e4f),
             static_cast<unsigned long long>(FakeAl::Hash(samples.data(), samples.size() * sizeof(float))));
    FakeAl::Get().log += text;
}
} // namespace Loopback

enum class With
{
    FakeAl,
    // Renders at certain steps.
    RealAl,
    // Everything runs by itself.
    Threads,
};

static void Run(const Oracle::Input& in, Oracle::Dump& out, With with)
{
    if (with == With::FakeAl)
    {
        FakeAl::Install();
    }
    else if (with == With::RealAl)
    {
        Loopback::Install();
    }
    else
    {
        OpenALRuntime::EnsureLoaded();
        InitGlobalTaskPool(2);
    }
    FakeAl::State& al = FakeAl::Get();
    Script script(in.data);
    const int start = script.Byte();
    al.efx = start % 4 != 0;
    al.oldListOnly = start % 5 == 0;
    al.failIn = start > 200 ? script.Below(24) : 0;

    EnterEmptyFolder();
    auto& sys = *new SoundSystemOAL;
    const bool ready = sys.Init();
    LeaveFolder();
    FakeAl::WriteLog(out);
    out.Int("ready", ready);
    if (!ready)
    {
        delete &sys;
        FakeAl::WriteLog(out);
        return;
    }
    if (with != With::Threads)
    {
        (sys.*Reach(StopThread()))();
    }
    SetListener(sys, script);
    FakeAl::WriteLog(out);

    Ref<WaveOAL> waves[8];
    int number = 0;
    for (int step = 0; step < 600 && !script.Done(); step++)
    {
        const int kind = script.Below(64);
        Ref<WaveOAL>& slot = waves[script.Below(8)];
        if (kind < 10)
        {
            const int which = script.Byte();
            const bool is3D = script.Flag();
            if (kind < 3)
            {
                slot = MakeWave(sys, "sound" + std::to_string(which % 25) + ".wss", false, is3D, which % 25,
                                (which % 25) * 1000);
            }
            else if (kind < 7)
            {
                slot = MakeWave(sys, "music.ogg", true, is3D, which, script.Byte() * 200);
            }
            else if (kind == 7)
            {
                slot = MakeMemoryWave(sys, is3D, which);
            }
            else if (kind == 8)
            {
                slot = static_cast<WaveOAL*>(sys.CreateEmptyWave(script.Float()));
            }
            else
            {
                slot = nullptr;
            }
            if (slot)
            {
                for (const bool play : {false, true})
                {
                    auto* context = new Context;
                    context->number = number;
                    if (play)
                    {
                        slot->SetOnPlay([](IWave*, RefCount* to) { Notify("on_play", to); }, context);
                    }
                    else
                    {
                        slot->SetOnTerminate([](IWave*, RefCount* to) { Notify("on_terminate", to); }, context);
                    }
                }
                number++;
            }
        }
        else if (kind < 40)
        {
            if (!slot)
            {
                continue;
            }
            WaveOAL& wave = *slot;
            switch (kind)
            {
                case 10:
                case 11:
                case 12:
                case 13:
                    wave.Play();
                    break;
                case 14:
                    wave.Stop();
                    break;
                case 15:
                    wave.Pause();
                    break;
                case 16:
                    wave.Resume();
                    break;
                case 17:
                case 18:
                    wave.Repeat(script.Below(3));
                    break;
                case 19:
                    wave.LastLoop();
                    break;
                case 20:
                    wave.PlayUntilStopValue(script.Float());
                    break;
                case 21:
                    wave.SetStopValue(script.Float());
                    break;
                case 22:
                    wave.Skip(script.Float());
                    break;
                case 23:
                    wave.Advance(script.Float());
                    break;
                case 24:
                case 25:
                {
                    const float volume = script.Float(), frequency = script.Float();
                    wave.SetVolume(volume, frequency, true);
                    break;
                }
                case 26:
                    wave.SetKind(static_cast<WaveKind>(script.Below(3)));
                    break;
                case 27:
                case 28:
                {
                    const Vector3 position = ReadVector(script), velocity = ReadVector(script);
                    wave.SetPosition(position, velocity, true);
                    break;
                }
                case 29:
                    wave.Set3D(script.Flag());
                    break;
                case 30:
                    wave.SetAccommodation(script.Float());
                    break;
                case 31:
                    wave.EnableAccommodation(script.Flag());
                    break;
                case 32:
                {
                    WaveOAL* first = waves[script.Below(8)];
                    // C++ goes round for ever in a circle.
                    if (first && !Follows(first, &wave))
                    {
                        wave.Queue(first, 1);
                    }
                    break;
                }
                case 33:
                    wave.Restart();
                    break;
                case 34:
                    out.Int("stopped", wave.IsStopped());
                    break;
                case 35:
                case 36:
                    out.Int("terminated", wave.IsTerminated());
                    break;
                case 37:
                    out.Text("offset", Hex(wave.GetCurrentOffsetSeconds()));
                    break;
                case 38:
                    out.Text("pitch", Hex(wave.AppliedPitchForTest()));
                    break;
                case 39:
#if POSEIDON_USE_RUST
                    prs_wave_set_seek(wave._rust, script.Float());
#else
                    wave._pendingSeekSeconds = script.Float();
#endif
                    break;
            }
            Describe(out, wave);
        }
        else
        {
            switch (kind)
            {
                case 40:
                case 41:
                case 42:
                case 43:
                case 44:
                    sys.Commit();
                    break;
                case 45:
                case 46:
                case 47:
                case 48:
                {
                    const bool stop = script.Below(8) == 0;
                    if (with == With::Threads)
                    {
                        std::this_thread::sleep_for(std::chrono::milliseconds(12));
                        break;
                    }
                    Pump(sys,
                         [&]
                         {
                             if (stop && slot)
                             {
                                 slot->DoStop();
                             }
                         });
                    break;
                }
                case 49:
                case 50:
                case 51:
                {
                    const int buffers = script.Below(5);
                    const int offset = static_cast<int>(script.Byte() * 40) - 200;
                    const float seconds = script.Float();
                    if (with == With::FakeAl)
                    {
                        FakeAl::Advance(buffers, offset, seconds);
                    }
                    else if (with == With::RealAl)
                    {
                        Loopback::Render(buffers * 2000 + 100);
                    }
                    else
                    {
                        std::this_thread::sleep_for(std::chrono::milliseconds(buffers * 5));
                    }
                    break;
                }
                case 52:
                    al.failIn = 1 + script.Below(12);
                    break;
                case 53:
                    sys.SetCDVolume(script.Float() * 4);
                    break;
                case 54:
                    sys.SetWaveVolume(script.Float() * 4);
                    break;
                case 55:
                    sys.SetSpeechVolume(script.Float() * 4);
                    break;
                case 56:
                    out.Int("eax", sys.EnableEAX(script.Below(4) != 0));
                    break;
                case 57:
                {
                    const auto type = static_cast<SoundEnvironmentType>(script.Below(7));
                    const float size = script.Float() * 60, density = script.Float();
                    sys.SetEnvironment(SoundEnvironment{type, size, density});
                    break;
                }
                case 58:
                {
                    const int preset = script.Byte();
                    const char* name =
                        preset < static_cast<int>(EFX::kPresetCount) ? EFX::kPresets[preset].name : "Nowhere";
                    out.Int("applied", sys.ApplyEFXByName(name, script.Float() * 60));
                    break;
                }
                case 59:
                    sys.Activate(script.Flag());
                    break;
                case 60:
                    sys.SetSimulationRunning(script.Flag());
                    break;
                case 61:
                {
                    const int device = script.Below(4);
                    al.devices = script.Below(3);
                    al.efx = script.Below(4) != 0;
                    const std::string name = device == 0 ? "" : "device " + std::to_string(device);
                    out.Int("switched", sys.SwitchOutputDevice(name.c_str()));
                    out.Text("current", sys.GetCurrentOutputDevice());
                    for (const std::string& listed : sys.ListOutputDevices())
                    {
                        out.Text("device", listed);
                    }
                    break;
                }
                case 62:
                    SetListener(sys, script);
                    break;
                case 63:
                    if (script.Flag())
                    {
                        sys.SuppressMusicForPreview();
                    }
                    else
                    {
                        sys.ResumeMusicForPreview();
                    }
                    break;
            }
            DescribeSystem(out, sys);
        }
        FakeAl::WriteLog(out);
    }
    for (Ref<WaveOAL>& wave : waves)
    {
        wave = nullptr;
    }
    delete &sys;
    FakeAl::WriteLog(out);
}

ORACLE_OP(audio_wave)
{
    Run(in, out, With::FakeAl);
}

// The same scripts with the real OpenAL. It has no twin in Rust: run it in the oracles built with
// and without POSEIDON_USE_RUST, and compare the files they write.
ORACLE_OP(audio_render)
{
    Run(in, out, With::RealAl);
}

// The same with the threads of the game, for the sanitizers. Its output means nothing.
ORACLE_OP(audio_threads)
{
    Run(in, out, With::Threads);
    ShutdownGlobalTaskPool();
}

// The reverb for the kind of place that the input names, after two bytes for the size.
ORACLE_OP(audio_efx)
{
    FakeAl::Install();
    EnterEmptyFolder();
    auto& sys = *new SoundSystemOAL;
    sys.Init();
    LeaveFolder();
    (sys.*Reach(StopThread()))();
    sys.EnableEAX(true);
    FakeAl::Get().log.clear();
    Script script(in.data);
    const float size = static_cast<float>(script.Byte()) + static_cast<float>(script.Byte()) / 256.0f;
    const std::string name = in.data.substr(std::min<size_t>(in.data.size(), 2)).c_str();
    out.Int("applied", sys.ApplyEFXByName(name.c_str(), size));
    FakeAl::WriteLog(out);
}
