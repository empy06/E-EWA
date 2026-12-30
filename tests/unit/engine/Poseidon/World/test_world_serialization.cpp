#include <Poseidon/AI/Path/ArcadeWaypoint.hpp>
#include <Poseidon/Core/Global.hpp>
#include <Poseidon/Core/SaveVersion.hpp>
#include <Poseidon/IO/Serialization/ParamArchive.hpp>
#include <Poseidon/World/World.hpp>
#include <Poseidon/World/Entities/Vehicles/Transport.hpp>
#include <Poseidon/World/Terrain/Visibility.hpp>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_floating_point.hpp>

#include <filesystem>
#include <fstream>
#include <sstream>
#include <catch2/matchers/catch_matchers.hpp>
#include <string>
#include <Poseidon/Foundation/Time/Time.hpp>
#include <Poseidon/Foundation/Types/Pointers.hpp>

using Poseidon::Foundation::Time;

using namespace Poseidon;
LSError SerializeWorldSimulationTime(ParamArchive& ar);
namespace Poseidon
{
LSError SerializeTransportLock(ParamArchive& ar, LockState& lock);
}

namespace
{
class SimulationTimeArchiveFixture : public SerializeClass
{
  public:
    LSError Serialize(ParamArchive& ar) override { return SerializeWorldSimulationTime(ar); }
};

class ScopedSimulationTime
{
  public:
    explicit ScopedSimulationTime(Time value) : _saved(Glob.time) { Glob.time = value; }

    ~ScopedSimulationTime() { Glob.time = _saved; }

  private:
    Time _saved;
};
} // namespace

TEST_CASE("world save serialization preserves simulation time", "[world][save][load]")
{
    const std::filesystem::path dir = std::filesystem::current_path() / "tmp";
    std::filesystem::create_directories(dir);
    const std::filesystem::path archivePath = dir / "world-simulation-time.bin";
    SimulationTimeArchiveFixture fixture;

    {
        ScopedSimulationTime timeGuard(Time(0));
        Glob.time += 42.5f;

        ParamArchiveSave ar(WorldSerializeVersion);
        REQUIRE(ar.Serialize("World", fixture, 1) == LSOK);
        REQUIRE(ar.SaveBin(archivePath.string().c_str()));
    }

    {
        ScopedSimulationTime timeGuard(Time(0));

        ParamArchiveLoad ar;
        REQUIRE(ar.LoadBin(archivePath.string().c_str()));
        ar.FirstPass();
        REQUIRE(ar.Serialize("World", fixture, 1) == LSOK);
        ar.SecondPass();
        REQUIRE(ar.Serialize("World", fixture, 1) == LSOK);

        CHECK_THAT(Glob.time - Time(0), Catch::Matchers::WithinAbs(42.5f, 0.001f));
    }

    std::filesystem::remove(archivePath);
}

namespace
{
// Save-file quirk: `enableRadio false` set by a mission (e.g. the
// CWC "camping" intro) was lost across save/load. World::Serialize never wrote
// World::_enableRadio, so on load it reverted to the mission-init default (true)
// and the radio sentences the mission had silenced played again. The runtime
// audibility is driven entirely off _enableRadio every frame
// (World::SetActiveChannels -> _radio->SetAudible(_enableRadio)), so the missing
// serialize is the whole bug. The fix is one line in World::Serialize, adopted
// verbatim from ArmA1/Futura:  ar.Serialize("enableRadio", _enableRadio, 1, true).
// Default true means pre-fix saves (no entry) still load as radio-on. This
// fixture replays that one line; `writeKey=false` reproduces the pre-fix save
// shape (the entry is simply absent).
class EnableRadioFixture : public SerializeClass
{
  public:
    bool enableRadio = true;
    bool writeKey = true; // false = pre-fix save: World::Serialize wrote no entry

    LSError Serialize(ParamArchive& ar) override
    {
        if (ar.IsSaving() && !writeKey)
        {
            return LSOK;
        }
        return ar.Serialize("enableRadio", enableRadio, 1, true);
    }
};
} // namespace

TEST_CASE("enableRadio false round-trips through save/load", "[world][save][load][radio]")
{
    const std::filesystem::path dir = std::filesystem::current_path() / "tmp";
    std::filesystem::create_directories(dir);
    const std::filesystem::path archivePath = dir / "world-enable-radio.bin";

    // Fixed engine: a mission that ran `enableRadio false`, saved, then reloaded.
    {
        EnableRadioFixture saver;
        saver.enableRadio = false;
        ParamArchiveSave ar(WorldSerializeVersion);
        REQUIRE(ar.Serialize("World", saver, 1) == LSOK);
        REQUIRE(ar.SaveBin(archivePath.string().c_str()));
    }
    {
        EnableRadioFixture loader;
        loader.enableRadio = true; // post-load default before deserialize (EnableRadio() at mission init)
        ParamArchiveLoad ar;
        REQUIRE(ar.LoadBin(archivePath.string().c_str()));
        ar.FirstPass();
        REQUIRE(ar.Serialize("World", loader, 1) == LSOK);
        ar.SecondPass();
        REQUIRE(ar.Serialize("World", loader, 1) == LSOK);
        REQUIRE(loader.enableRadio == false);
    }

    // Pre-fix engine: World::Serialize wrote no "enableRadio" entry, so the loader
    // falls back to the default true -- the bug (silenced radio audible again).
    {
        EnableRadioFixture saver;
        saver.enableRadio = false;
        saver.writeKey = false;
        ParamArchiveSave ar(WorldSerializeVersion);
        REQUIRE(ar.Serialize("World", saver, 1) == LSOK);
        REQUIRE(ar.SaveBin(archivePath.string().c_str()));
    }
    {
        EnableRadioFixture loader;
        loader.enableRadio = true;
        ParamArchiveLoad ar;
        REQUIRE(ar.LoadBin(archivePath.string().c_str()));
        ar.FirstPass();
        REQUIRE(ar.Serialize("World", loader, 1) == LSOK);
        ar.SecondPass();
        REQUIRE(ar.Serialize("World", loader, 1) == LSOK);
        CHECK(loader.enableRadio == true); // backward compat: old save -> radio on
    }

    std::filesystem::remove(archivePath);
}

namespace
{
// Save-file quirk: `disableAI` state was both lost across load AND silently wiped on
// every save. AIUnit::Serialize ran an unconditional `_disabledAI = 0;` where the
// serialize belonged -- so saving a frozen sentry (disableAI "MOVE"/"TARGET")
// zeroed its live _disabledAI mid-save, and loading always re-enabled all AI.
// The fix replaces that reset with  ar.Serialize("disabledAI", _disabledAI, 1, 0)
// (adopted from ArmA1/Futura). _disabledAI is a pure read-only behavioral gate --
// DAMove/DATarget/DAAutoTarget/DAAnim are only ever tested in the pilot, target,
// and animation paths -- so restoring the raw value needs no subsystem re-init.
// Default 0 keeps pre-fix saves loading fully-enabled. `legacyReset=true` replays
// the pre-fix code path.
class DisabledAIFixture : public SerializeClass
{
  public:
    int disabledAI = 0;
    bool legacyReset = false; // true = pre-fix `_disabledAI = 0;` in place of the serialize

    LSError Serialize(ParamArchive& ar) override
    {
        if (legacyReset)
        {
            disabledAI = 0; // ran on both save and load passes -- clobbers live state on save
            return LSOK;
        }
        return ar.Serialize("disabledAI", disabledAI, 1, 0);
    }
};
} // namespace

TEST_CASE("disableAI state round-trips and is not wiped on save", "[world][save][load][ai]")
{
    const int frozen = 0x2 | 0x1; // AIUnit::DAMove | DATarget -- sentry that must not move or pick targets

    // Broken-state delta: the pre-fix unconditional reset zeroes the live unit
    // during a save pass (saving a frozen unit silently un-freezes it).
    {
        DisabledAIFixture saver;
        saver.disabledAI = frozen;
        saver.legacyReset = true;
        ParamArchiveSave ar(WorldSerializeVersion);
        REQUIRE(ar.Serialize("Unit", saver, 1) == LSOK);
        CHECK(saver.disabledAI == 0);
    }

    const std::filesystem::path dir = std::filesystem::current_path() / "tmp";
    std::filesystem::create_directories(dir);
    const std::filesystem::path archivePath = dir / "ai-disabled.bin";

    // Fixed engine: save preserves live state, and load restores it.
    {
        DisabledAIFixture saver;
        saver.disabledAI = frozen;
        ParamArchiveSave ar(WorldSerializeVersion);
        REQUIRE(ar.Serialize("Unit", saver, 1) == LSOK);
        CHECK(saver.disabledAI == frozen); // not clobbered by the save
        REQUIRE(ar.SaveBin(archivePath.string().c_str()));
    }
    {
        DisabledAIFixture loader;
        loader.disabledAI = 0; // a freshly-built unit starts fully enabled
        ParamArchiveLoad ar;
        REQUIRE(ar.LoadBin(archivePath.string().c_str()));
        ar.FirstPass();
        REQUIRE(ar.Serialize("Unit", loader, 1) == LSOK);
        ar.SecondPass();
        REQUIRE(ar.Serialize("Unit", loader, 1) == LSOK);
        REQUIRE(loader.disabledAI == frozen);
    }

    // Backward compat: a save with no "disabledAI" entry (pre-fix, or a unit that
    // was fully enabled) loads as 0 rather than leaking the loader's prior value.
    {
        DisabledAIFixture saver;
        saver.disabledAI = frozen;
        saver.legacyReset = true; // writes nothing
        ParamArchiveSave ar(WorldSerializeVersion);
        REQUIRE(ar.Serialize("Unit", saver, 1) == LSOK);
        REQUIRE(ar.SaveBin(archivePath.string().c_str()));
    }
    {
        DisabledAIFixture loader;
        loader.disabledAI = 999;
        ParamArchiveLoad ar;
        REQUIRE(ar.LoadBin(archivePath.string().c_str()));
        ar.FirstPass();
        REQUIRE(ar.Serialize("Unit", loader, 1) == LSOK);
        ar.SecondPass();
        REQUIRE(ar.Serialize("Unit", loader, 1) == LSOK);
        CHECK(loader.disabledAI == 0);
    }

    std::filesystem::remove(archivePath);
}

namespace
{
// Mirrors World::Serialize's SensorList handling (engine/.../World/WorldImpl.cpp). The world
// serializes its sensor list as an SRef<SensorList>. ParamArchive deserializes an SRef as
// null when the named subclass is absent from the save (older / partially-written saves), and
// World::Simulate dereferences GetSensorList() every frame -- so a null sensor list is a
// latent crash (SensorList::CheckPos with this == null; the re-mount/load AV reported on the
// mods branch). The fix restores an empty list on the final load pass; this fixture replays
// the same serialize+restore. `omitOnSave` produces the bad save shape.
class SensorListSaveFixture : public SerializeClass
{
  public:
    SRef<SensorList> sensorList;
    bool omitOnSave = false;

    LSError Serialize(ParamArchive& ar) override
    {
        // Plain LSError propagation (the engine's CHECK macro collides with Catch2's CHECK).
        if (ar.IsSaving())
        {
            return omitOnSave ? LSOK : ar.Serialize("SensorList", sensorList, 1);
        }
        const LSError err = ar.Serialize("SensorList", sensorList, 1);
        if (err == LSOK && ar.GetPass() == ParamArchive::PassSecond && !sensorList)
        {
            sensorList = new SensorList;
        }
        return err;
    }
};
} // namespace

TEST_CASE("world load without a SensorList entry yields a non-null sensor list", "[world][save][load][sensor]")
{
    const std::filesystem::path dir = std::filesystem::current_path() / "tmp";
    std::filesystem::create_directories(dir);
    const std::filesystem::path archivePath = dir / "world-missing-sensorlist.bin";

    // Write a save that omits the "SensorList" subclass -- the shape of an older / partial save.
    {
        SensorListSaveFixture saver;
        saver.sensorList = new SensorList; // present in memory...
        saver.omitOnSave = true;           // ...but deliberately not written to the archive
        ParamArchiveSave ar(WorldSerializeVersion);
        REQUIRE(ar.Serialize("World", saver, 1) == LSOK);
        REQUIRE(ar.SaveBin(archivePath.string().c_str()));
    }

    // Load it back through the two-pass loader the engine uses (World::LoadBin).
    {
        SensorListSaveFixture loader;
        loader.sensorList = new SensorList; // a fresh world starts with a list (World ctor)

        ParamArchiveLoad ar;
        REQUIRE(ar.LoadBin(archivePath.string().c_str()));

        ar.FirstPass();
        REQUIRE(ar.Serialize("World", loader, 1) == LSOK);
        // Broken-state delta: the absent entry nulls the SRef on the first pass. Without the
        // restore below, World::Simulate -> GetSensorList()->SmartUpdateAll() then dereferences
        // a null this (SensorList::CheckPos, read at +0x14 of a null base).
        CHECK(!loader.sensorList);

        ar.SecondPass();
        REQUIRE(ar.Serialize("World", loader, 1) == LSOK);
        // Fixed state: the final-pass restore re-establishes the world invariant.
        REQUIRE(static_cast<bool>(loader.sensorList));
    }

    std::filesystem::remove(archivePath);
}

namespace
{
std::string EngineSource(const char* file)
{
    std::ifstream in(std::filesystem::path(TESTS_ROOT_DIR).parent_path() / "engine" / "Poseidon" / file);
    std::stringstream text;
    text << in.rdbuf();
    return text.str();
}

class LockFixture : public SerializeClass
{
  public:
    LockState lock = LSUnlocked;
    LSError Serialize(ParamArchive& ar) override { return SerializeTransportLock(ar, lock); }
};

class OldLockFixture : public SerializeClass
{
  public:
    bool locked = false;
    LSError Serialize(ParamArchive& ar) override { return ar.Serialize("locked", locked, 1); }
};

class ColorFixture : public SerializeClass
{
  public:
    AutoArray<float> saved;
    Color withDefault = Color(9, 9, 9, 9);
    Color required = Color(9, 9, 9, 9);
    LSError requiredResult = LSOK;

    LSError Serialize(ParamArchive& ar) override
    {
        if (ar.IsSaving())
        {
            return ar.SerializeArray("color", saved, 1);
        }
        if (ar.GetPass() == ParamArchive::PassFirst)
        {
            requiredResult = ar.Serialize("color", required, 1);
        }
        return ar.Serialize("color", withDefault, 1, Color(0, 0, 0, 1));
    }
};

// Save one fixture and load another from the result, with both passes.
void Transfer(SerializeClass& from, SerializeClass& to, int version, LSError expected = LSOK)
{
    const std::filesystem::path path = std::filesystem::temp_directory_path() / "test_world_transfer.bin";
    ParamArchiveSave save(version);
    REQUIRE(save.Serialize("Item", from, 1) == LSOK);
    REQUIRE(save.SaveBin(path.string().c_str()));
    ParamArchiveLoad load;
    REQUIRE(load.LoadBin(path.string().c_str()));
    load.FirstPass();
    REQUIRE(load.Serialize("Item", to, 1) == expected);
    if (expected == LSOK)
    {
        load.SecondPass();
        REQUIRE(load.Serialize("Item", to, 1) == LSOK);
    }
    std::filesystem::remove(path);
}
} // namespace

// Times are saved relative to the simulation time. It used to be restored after the vehicles were
// loaded, and radio messages were loaded relative to the time of the game played before.
TEST_CASE("world load restores the simulation time before anything that depends on it", "[world][save][load][audit]")
{
    const std::string body = EngineSource("World/WorldImpl.cpp");
    const size_t start = body.find("LSError World::Serialize(ParamArchive& ar, int message)");
    REQUIRE(start != std::string::npos);
    const std::string restore = "SerializeWorldSimulationTime(ar)";
    const size_t first = body.find(restore, start);
    const size_t radio = body.find("ar.Serialize(\"Radio\"", start);
    const size_t reset = body.find("SwitchLandscape(worldName)", start);
    const size_t vehicles = body.find("SerializeVehicles(ar)", start);
    REQUIRE(vehicles != std::string::npos);
    CHECK(first < radio);
    REQUIRE(reset < vehicles);
    CHECK(body.find(restore, reset) < vehicles);
}

TEST_CASE("water contact is saved under its own name", "[world][save][load][audit]")
{
    const std::string body = EngineSource("AI/VehicleAIDiag.cpp");
    CHECK(body.find("SerializeBitBool(ar, \"objectContact\", _objectContact,") != std::string::npos);
    CHECK(body.find("SerializeBitBool(ar, \"waterContact\", _waterContact,") != std::string::npos);
}

TEST_CASE("vehicle lock loads from old and new saves", "[world][save][load]")
{
    for (const bool locked : {false, true})
    {
        OldLockFixture old;
        old.locked = locked;
        LockFixture loaded;
        Transfer(old, loaded, 9);
        CHECK(loaded.lock == (locked ? LSLocked : LSDefault));
    }
    for (const LockState lock : {LSUnlocked, LSDefault, LSLocked})
    {
        LockFixture saved, loaded;
        saved.lock = lock;
        Transfer(saved, loaded, WorldSerializeVersion);
        CHECK(loaded.lock == lock);
    }
}

// This used to read memory that does not belong to the array.
TEST_CASE("missing and damaged colours in a save", "[world][save][load]")
{
    ColorFixture none, loaded;
    Transfer(none, loaded, WorldSerializeVersion);
    CHECK(loaded.requiredResult == LSNoEntry);
    CHECK(loaded.withDefault.R() == 0);
    CHECK(loaded.withDefault.A() == 1);

    ColorFixture damaged;
    damaged.saved.Add(1);
    damaged.saved.Add(2);
    Transfer(damaged, loaded, WorldSerializeVersion, LSStructure);

    damaged.saved.Add(3);
    damaged.saved.Add(4);
    Transfer(damaged, loaded, WorldSerializeVersion);
    CHECK(loaded.required.B() == 3);
    CHECK(loaded.withDefault.A() == 4);
}
