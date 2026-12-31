#include "audio_script.hpp"

#include <Poseidon/Core/Application.hpp>
#include <Poseidon/Audio/Core/VoiceBudget.hpp>
#include <Poseidon/Audio/Core/WaveLifecycle.hpp>
#include <Poseidon/Audio/Core/WaveLogic.hpp>
#include <Poseidon/Audio/Dummy/SoundSystemDummy.hpp>
#include <Poseidon/Audio/Shared/AudioMath.hpp>
#include <Poseidon/Audio/Shared/DX8Reference.hpp>
#include <Poseidon/Audio/Shared/PcmCache.hpp>
#include <Poseidon/Audio/SoundScene.hpp>
#include <Poseidon/Audio/Speaker.hpp>
#include <Poseidon/Core/Config/EngineConfig.hpp>
#include <Poseidon/Core/Global.hpp>
#include <Poseidon/Foundation/Algorithms/Qsort.hpp>

#include <memory>
#include <vector>

using namespace Poseidon;

namespace
{
using Log = std::string;

// Answers what the script says, and writes down every call.
class ScriptedWave : public IWave
{
  public:
    ScriptedWave(int id, Script& script, Log& log) : IWave(""), _id(id), _log(log)
    {
        const int flags = script.Byte();
        SetSticky(flags & 1);
        _waiting = (flags & 6) == 6;
        _noChannel = (flags & 0x18) == 0x18;
        _accommodates = (flags & 0x60) != 0;
        _volume = script.Float();
        // Often in the same place, for equal loudness.
        if (flags & 0x80)
        {
            const float x = script.Float() * 8;
            const float y = script.Float();
            const float z = script.Float() * 8;
            _position = Vector3(x, y, z);
        }
        _distance = 1.0f + script.Below(3);
        // Ends when it has been asked this often.
        _polls = script.Byte();
    }

    std::vector<ScriptedWave*>* born = nullptr; // where IsTerminated puts a follower
    LinkArray<IWave>* list = nullptr;

    bool IsWaiting() override { return Call("waiting?"), _waiting; }
    bool IsTerminated() override
    {
        Call("terminated?");
        if (_terminated || _polls > 100)
        {
            return _terminated;
        }
        if (_polls-- == 0)
        {
            _terminated = true;
            // Its owner may react with a new sound.
            if (born && list && _id < 100)
            {
                Log none;
                static const std::string bytes("\x60\x58\x00\xff", 4);
                Script script(bytes);
                auto* wave = new ScriptedWave(_id + 100, script, _log);
                wave->AddRef();
                born->push_back(wave);
                list->Add(wave);
            }
        }
        return _terminated;
    }
    bool IsStopped() override { return Call("stopped?"), _noChannel; }
    float GetVolume() const override { return Call("volume?"), _volume; }
    Vector3 GetPosition() const override { return Call("position?"), _position; }
    float Distance2D() const override { return Call("distance?"), _distance; }
    bool AccommodationEnabled() const override { return Call("accommodates?"), _accommodates; }
    void SetAccommodation(float accom) override { Call("accommodation", accom); }
    void Play() override { Call("play"); }
    void Pause() override { Call("pause"); }
    void Stop() override { Call("stop"); }
    void Skip(float deltaT) override { Call("skip", deltaT); }
    void Advance(float deltaT) override { Call("advance", deltaT); }
    void SetVolume(float volume, float freq, bool) override
    {
        Call("volume", volume);
        Call("frequency", freq);
    }

    // Not used by the scene.
    void Queue(IWave*, int) override {}
    void Repeat(int) override {}
    void LastLoop() override {}
    void PlayUntilStopValue(float) override {}
    void SetStopValue(float) override {}
    float GetLength() const override { return 1; }
    void Restart() override {}
    WaveState State() override { return WaveState::Created; }
    bool IsMuted() const override { return false; }
    float GetFileMaxVolume() const override { return 1; }
    float GetFileAvgVolume() const override { return 1; }
    float GetAccommodation() const override { return 1; }
    void EnableAccommodation(bool) override {}
    void SetKind(WaveKind) override {}
    WaveKind GetKind() const override { return WaveEffect; }
    void SetPosition(Vector3Par, Vector3Par, bool) override {}
    void Set3D(bool) override {}
    bool Get3D() const override { return false; }

  private:
    void Call(const char* what) const { _log += std::to_string(_id) + " " + what + "\n"; }
    void Call(const char* what, float value) const
    {
        _log += std::to_string(_id) + " " + what + " " + Hex(value) + "\n";
    }

    int _id;
    Log& _log;
    bool _waiting, _noChannel, _accommodates;
    bool _terminated = false;
    float _volume, _distance;
    Vector3 _position = VZero;
    int _polls;
};

// Owns the waves of a list, which only holds links.
struct Waves
{
    std::vector<ScriptedWave*> all;

    void Add(LinkArray<IWave>& to, int id, Script& script, Log& log)
    {
        auto* wave = new ScriptedWave(id, script, log);
        wave->AddRef();
        wave->born = &all;
        wave->list = &to;
        all.push_back(wave);
        to.Add(wave);
    }
};

void WriteLog(Oracle::Dump& out, Log& log)
{
    size_t from = 0;
    while (from < log.size())
    {
        const size_t end = log.find('\n', from);
        out.Text("call", log.substr(from, end - from));
        from = end + 1;
    }
    log.clear();
}
} // namespace

PRIVATE_MEMBER(All2D, SoundScene, _all2DSounds, LinkArray<IWave> SoundScene::*)
PRIVATE_MEMBER(All3D, SoundScene, _all3DSounds, LinkArray<IWave> SoundScene::*)
PRIVATE_MEMBER(EnvSounds, SoundScene, _envSounds, Ref<IWave> (SoundScene::*)[8])
PRIVATE_MEMBER(MusicTrack, SoundScene, _musicTrack, Ref<IWave> SoundScene::*)
PRIVATE_MEMBER(MusicVolume, SoundScene, _musicVolume, float SoundScene::*)
PRIVATE_MEMBER(SoundVolume, SoundScene, _soundVolume, float SoundScene::*)
PRIVATE_MEMBER(MusicTarget, SoundScene, _musicTargetVolume, float SoundScene::*)
PRIVATE_MEMBER(SoundTarget, SoundScene, _soundTargetVolume, float SoundScene::*)
PRIVATE_MEMBER(MusicTime, SoundScene, _musicTargetTime, Poseidon::Foundation::Time SoundScene::*)
PRIVATE_MEMBER(SoundTime, SoundScene, _soundTargetTime, Poseidon::Foundation::Time SoundScene::*)
PRIVATE_MEMBER(MusicInternalVolume, SoundScene, _musicInternalVolume, float SoundScene::*)
PRIVATE_MEMBER(MusicInternalFrequency, SoundScene, _musicInternalFrequency, float SoundScene::*)
PRIVATE_MEMBER(EarAccommodation, SoundScene, _earAccommodation, float SoundScene::*)

namespace
{
// Holds the configuration.
class App : public Application
{
  public:
    App() : Application(CLIENT) {}
    int Run(const char*) override { return 0; }
    bool InitializeMemorySystem() override { return true; }
    bool ParseCommandLine(const char*) override { return true; }
    bool ReadConfiguration() override { return true; }
    bool InitializeSubsystems() override { return true; }
    void RunMainLoop() override {}
    void ShutdownSubsystems() override {}
};

class ScriptedSystem : public SoundSystemDummy
{
  public:
    Vector3 listener = VZero;
    int evicted = 0, paused = 0;

    Vector3 GetListenerPosition() const override { return listener; }
    void SetVoiceBudgetCounters(int evictedThisFrame, int pausedThisFrame) override
    {
        evicted = evictedThisFrame;
        paused = pausedThisFrame;
    }
};

Vector3 ReadVector(Script& script)
{
    const float x = script.Float(), y = script.Float(), z = script.Float();
    return Vector3(x, y, z);
}
} // namespace

// Waves, then frames for all of them at once.
ORACLE_OP(audio_budget)
{
    Script script(in.data);
    Log log;
    LinkArray<IWave> sounds;
    Waves waves;
    for (int i = 0, count = script.Below(80); i < count; i++)
    {
        waves.Add(sounds, i, script, log);
    }
    for (int frame = 0; frame == 0 || (frame < 8 && !script.Done()); frame++)
    {
        const int flags = script.Byte();
        const float ear = script.Float(), volume = script.Float(), deltaT = script.Float();
        if (flags & 1)
        {
            audio::Voice2DInput input;
            input.gamePaused = flags & 2;
            input.earAccommodation = ear;
            input.soundVolume = volume;
            input.deltaT = deltaT;
            const audio::Voice2DResult result = audio::ApplyVoice2D(sounds, input);
            WriteLog(out, log);
            out.Int("active", result.activeCount);
            out.Int("paused", result.pausedThisFrame);
            out.Text("loudness", Hex(result.totalLoudness));
        }
        else
        {
            audio::VoiceBudget3DInput input;
            input.gamePaused = flags & 2;
            input.earAccommodation = ear;
            input.soundVolume = volume;
            input.deltaT = deltaT;
            input.maxAudibleBudget = script.Byte() - 20;
            input.listenerPos = ReadVector(script);
            const audio::VoiceBudget3DResult result = audio::ApplyVoiceBudget3D(sounds, input);
            WriteLog(out, log);
            out.Int("audible", result.audibleCount);
            out.Int("evicted", result.evictedThisFrame);
            out.Int("paused", result.pausedThisFrame);
            out.Int("loud", result.nLoud);
            out.Text("loudness", Hex(result.totalLoudness));
        }
    }
}

// A whole SoundScene, frame by frame.
ORACLE_OP(audio_scene)
{
    Script script(in.data);
    Log log;
    ScriptedSystem system;
    GSoundsys = &system;
    SoundScene& scene = *new SoundScene;
    scene.*Reach(MusicVolume()) = scene.*Reach(MusicTarget()) = 1;
    scene.*Reach(SoundVolume()) = scene.*Reach(SoundTarget()) = 1;
    scene.*Reach(MusicInternalVolume()) = 1;
    scene.*Reach(MusicInternalFrequency()) = 1;
    scene.*Reach(MusicTime()) = Foundation::Time(0);
    scene.*Reach(SoundTime()) = Foundation::Time(0);
    Glob.time = Foundation::Time(0);
    new App;
    ENGINE_CONFIG.maxSounds = 16;
    Waves waves;
    int id = 0;
    for (int step = 0; step < 4000 && !script.Done(); step++)
    {
        switch (script.Below(10))
        {
            case 0:
                if (id < 60)
                {
                    waves.Add(scene.*Reach(All3D()), id++, script, log);
                }
                break;
            case 1:
                if (id < 60)
                {
                    waves.Add(scene.*Reach(All2D()), id++, script, log);
                }
                break;
            case 2:
            {
                Ref<IWave>& sound = (scene.*Reach(EnvSounds()))[script.Below(8)];
                sound = script.Flag() ? new ScriptedWave(200, script, log) : nullptr;
                break;
            }
            case 3:
                scene.*Reach(MusicTrack()) = script.Flag() ? new ScriptedWave(300, script, log) : nullptr;
                scene.*Reach(MusicInternalVolume()) = script.Float();
                scene.*Reach(MusicInternalFrequency()) = script.Float();
                break;
            case 4:
                scene.*Reach(MusicTarget()) = script.Float();
                scene.*Reach(MusicTime()) = Foundation::Time(Glob.time.toInt() + script.Byte() * 10);
                break;
            case 5:
                scene.*Reach(SoundTarget()) = script.Float();
                scene.*Reach(SoundTime()) = Foundation::Time(Glob.time.toInt() + script.Byte() * 10);
                break;
            case 6:
                system.listener = ReadVector(script);
                break;
            default:
            {
                const int ms = script.Below(4) == 0 ? script.Byte() * 20 : script.Byte() / 4;
                Glob.time = Foundation::Time(Glob.time.toInt() + ms);
                scene.AdvanceAll(ms * 0.001f, script.Below(8) == 0);
                WriteLog(out, log);
                out.Int("evicted", system.evicted);
                out.Int("paused", system.paused);
                out.Text("music", Hex(scene.*Reach(MusicVolume())));
                out.Text("sound", Hex(scene.*Reach(SoundVolume())));
                out.Text("ear", Hex(scene.*Reach(EarAccommodation())));
            }
        }
    }
}

ORACLE_OP(audio_math)
{
    Script script(in.data);
    for (int i = 0; i < 40; i++)
    {
        const float a = script.Float(), b = script.Float(), c = script.Float();
        const int frequency = script.Flag() ? 22050 : static_cast<int>(script.Bits());
        const int position = static_cast<int>(script.Bits());
        const bool flag = script.Flag();
        // C++ goes round one length at a time.
        const unsigned size = script.Below(5) == 0 ? 0 : (script.Bits() >> 8 & 0xffffff) + 100;
        const std::string values =
            Hex(AudioMath::Gain2D(a, b, flag, c)) + " " + Hex(AudioMath::Gain3D(a)) + " " +
            Hex(DX8::referenceDistance(a, b)) + " " + Hex(DX8::maxDistance(a)) + " " + Hex(DX8::expVol(a)) + " " +
            Hex(DX8::mixerAdjust(a, b)) + " " + Hex(DX8::listenerGain(a)) + " " +
            Hex(DX8::dsoundPitchRatio(a * 1000, frequency)) + " " +
            Hex(audio::DevicePreviewOffsetSeconds(position, frequency, a));
        out.Text("floats", values);
        out.Int("time", WaveLogic::TimeToPosition(a, frequency, script.Below(5)));
        out.Int("ends", WaveLogic::ShouldTerminate(position, size, flag));
        out.Int("wrapped", WaveLogic::WrapPosition(position, size, flag));
    }
}

ORACLE_OP(audio_sort)
{
    struct Item
    {
        uint8_t value;
        int index;
    };
    std::vector<Item> items;
    const int mask = in.data.empty() ? 0 : static_cast<uint8_t>(in.data[0]);
    for (char value : in.data)
    {
        items.push_back({static_cast<uint8_t>(value & mask), static_cast<int>(items.size())});
    }
    int (*compare)(const Item*, const Item*) = [](const Item* a, const Item* b) { return a->value - b->value; };
    Foundation::QSort(items.data(), static_cast<int>(items.size()), compare);
    for (const Item& item : items)
    {
        out.Int("from", item.index);
    }
}

ORACLE_OP(audio_cache)
{
    Script script(in.data);
    Audio::PcmCache cache;
    for (int step = 0; step < 200 && !script.Done(); step++)
    {
        const int kind = script.Below(12);
        const int number = script.Below(30);
        std::string name = number % 2 ? "Voice/Rob\\" : "sound\\";
        name += std::to_string(number / 2);
        if (script.Flag())
        {
            for (char& c : name)
            {
                c = c == '/' ? '\\' : static_cast<char>(toupper(c));
            }
        }
        if (kind < 6)
        {
            size_t size = script.Byte() * 20000;
            if (size > 5000000)
            {
                size = Audio::PcmCache::kMaxEntryBytes + size % 3;
            }
            auto entry = std::make_shared<Audio::PcmCache::Entry>();
            entry->pcm.assign(size, static_cast<uint8_t>(step));
            entry->uncompressedSize = static_cast<unsigned int>(size);
            out.Int("inserted", cache.Insert(name.c_str(), entry));
        }
        else if (kind < 9)
        {
            const auto entry = cache.Find(name.c_str());
            out.Int("found", entry ? static_cast<int64_t>(entry->pcm.size()) : -1);
            out.Int("first", entry ? entry->pcm[0] : -1);
        }
        else if (kind == 9)
        {
            out.Int("contains", cache.Contains(name.c_str()));
        }
        else if (kind == 10)
        {
            out.Int("evicted", static_cast<int64_t>(cache.Evict(script.Byte() * 100000)));
        }
        else if (script.Below(4) == 0)
        {
            cache.Clear();
        }
        const auto stats = cache.GetStats();
        for (uint64_t value :
             {uint64_t(stats.entries), uint64_t(stats.bytes), stats.hits, stats.misses, stats.inserts, stats.evictions})
        {
            out.Int("stat", static_cast<int64_t>(value));
        }
    }
}
