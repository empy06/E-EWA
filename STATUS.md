# Status of the Rust port

Updated 2027-01-02. Work happens on the branch `claude/kind-heisenberg-ti7pxa`; `main` is the
unchanged original. How the port is done, and the state of each module, is in
[engine/PoseidonRs/PORTING.md](engine/PoseidonRs/PORTING.md).

## Where it stands

The engine is ported in steps, and the game builds and runs after each one. Rust code is used only
when the build option `POSEIDON_USE_RUST` is on. It is off by default, and the original C++ stays
next to it.

| Step | Size in C++ | State |
|---|---|---|
| 1. File formats, files and folders | 25,000 lines | Done, and connected to the game but for the parts listed below |
| 2. Script language | 6,000 | Ported. Not connected: it waits for the script commands |
| 3. Sound, input and graphics | 65,000 | Ported and connected; the test with the real game is due. The window, the start-up and a few parts that belong to later steps stay C++, see [STEP3.md](engine/PoseidonRs/STEP3.md) |
| 4. Networking | 58,000 | Rounds 0, 1 and 2 ported and merged, see [STEP4.md](engine/PoseidonRs/STEP4.md): messages, packets, services, sessions, voice chat and network rules are in Rust; ready for real-game multiplayer testing. 24,000 lines are ported in this step; 27,500 belong to objects of the world and go with step 5; 7,900 are not used by the game |
| 5. World, AI, menus, missions, about 1,000 script commands | 283,000, and 27,500 of networking | In progress — design in [STEP5.md](engine/PoseidonRs/STEP5.md), Rounds 0 (`Random`), 1 (W1 terrain occlusion, W2 `RemoteInterp`/`ClothObject`, W3 `LockField`/`FileCache`/`AddonRegistry` helpers), 2 (W4 scene/detection leaves, W5 `RecoilFunction`/`Dammage` leaves, W6 `GearBox`/`ManLipInfo`/`TankNetworkStabilization` leaves), 3 (W7 AI leaf math, W8 Game & scripting leaf math), 4 (W9 UI layout/widget leaves, W10 World networking leaves), 5 (World `Geography`/`Visibility`/`EnvTracker`/`TankOrCar`, Game `OperMapDoor`/`MissionTemplateCatalog`, UI `HtmlTextWrap`/`OptionsScrollList`/`GamepadConfig`/`AudioConfig`, Network transport policy/age leaves), 6 (World `Landscape::CalculateBump`/`SurfaceY`, `Simul::AddFriction`/animated texture phase wrap, AI `BuildLicensePlateTextFrame`/`JoinUnitNumbers`, Game `MissionPathLoader::DescribeMissionFile`, UI `AspectRatio`/`ViewDistanceResolver`, Network `NetTransportSessionPacketState`/`NetTransportTermination`), 7 (World `LandscapeLod`/`ObjRadiusRectangle`, AI `AITimeRelative`/`ExpForRank`/`RankFromExp`/`ExperienceForDestroyedCost`/`ASSCostFunction` step cost, Game `Chat` channel/browse helpers, UI `MouseConfig`/`GraphicsConfig`, Network `NetTransportClientHandshake`/`NetTransportEnumRequest`/`NetTransportEnumResponse`), 8 (World `RoadLink`/`RoadCost`/`RoadHeur`/`RandomSound::SelectSound`, AI `AIPathPlanner` heuristic/distance/best-index, Game `ASOCostFunction` step/door/turn-delta helpers, UI `DisplayConfig` helpers, Network `NetTransportPlayerHandshake`/`NetTransportPlayerQueue`), 9 (World `AvoidSteepChange`/`CmpMountains`/`SensorList::Unimportance` tail/`TrackStep` alpha decay & byte conversion, AI `RankToSkill`/arcade XZ+angle rotation, Game stateful `ASOIterator`, UI `DisplayStartupOverrides`/`ClampPreferredViewDistance`, Network `RateLimit::TokenBucket`/`WireBounds` predicates/`NetTransportSessionCatalog` helpers), 10 (World `ObjTrash` destroyed-vertex math/`RoadNet::SelectRoadList` cell clamp/`Target::ExactAimingPosition` extrapolation, AI `AILocker` position cells, Game `OperMap::GetCost` & `OperMap::IsIntersection`, UI `ControlsConfig`/`ContextControlsConfig` helpers, Network `NetTransportAddress`/`NetTransportClientSession`/`NetTransportPlayerQueuePolicy` helpers), and 11 (World `TankOrCar` steer-ahead/precision/exhaust smoke params, `TrackStep` sim precision/quad winding flip, `Dammage` geometry/total-damage action, AI `AILocker` item cells & `LockPositionMan`/`UnlockPositionMan`, Game `OperMap` field cells & `FindNearestEmpty` `nMax`/house-distance clamp, UI `GraphicsApply`/`AutoComplete` helpers, Network `HttpTestRewrite`/`NetTransportClientControlMessage` helpers), and 12 (World `Parachute::BodyFriction`/`SeaGull::BodyFriction` & `WingUpForce`, AI `AITargetInfo::Fading*Accuracy`, Game `OperField::Rasterize` bounds & overlap rejection, UI `MissionHtmlLocalization`/`InGameUIGroupUnitLabel` helpers, Network `NetTransportPlayerAckResponse`/`NetTransportChannelInfo` helpers), and 13 (World `Helicopter::BodyFriction`/`RotorUpForce`, `Airplane::UpForce`, `Car::Friction`, `Motorcycle::Friction`, AI `AIMap::ProcessChange` exposure dirty-cell enumeration, Game `OperMap::ResultPath` straight-line skipping & cost clamping, UI `LanguageRegistry::ParseCodepage`/`MissionLanguageDetector` path helpers, Network `NetTransportMessageSend` flags, max guaranteed payload, and fragment dispatch), and 14 (World `Tank::Friction`, `Tank::LandFriction` local/soft-surface forces, static `AddFriction`, `Ship::DragFriction`/`DragForce`, AI `AIMap::AddChange` cancel scan, `AICenter::GetLanguage`/`IsFriendly`/`IsEnemy`, Game `OperMap::CreateMap` range clamp, `OperItem` `<`/`<=`, `OperField::CreateField` cell center & water classification, UI `SupportedLanguages` locale alias prefix matchers, Network `NetTransportFragmentQueue` dispatch classifier, `NetTransportPlayerAllocation` slot end & evaluation, `NetTransportPlayerMonitor` dropped-player predicate) ported and connected |
| 6. Start-up, main loop, settings, mods, and what is left | 53,000 | Not started; most of it is replaced or dropped rather than ported, see below |

Step 1 leaves these in C++ until the code that calls them is ported: saved games
(`ParamArchive`; the Rust version exists), saving and merging configs, packing PBO archives, and
`Pactext`, which sends textures to the graphics card.

That is all of `engine/` without the Rust code: about 489,000 lines, headers and comments included. About
41,000 of them have been rewritten so far. The programs in `apps/` come on top (17,000) and are not
planned yet.

Step 6 is made of the parts every other step uses, so each goes when its last user has gone:

| Part | Lines | What happens to it |
|---|---|---|
| `Foundation`: containers, strings, memory, threads, vector arithmetic, system calls | 30,000 | Mostly not ported: Rust's standard library or `Core` does the job. Vector arithmetic comes in step 3 (G2) |
| `Core`: start-up, main loop, settings, profiles, mods and their downloads, progress, task pool | 9,800 | Ported in step 6. Its small types go along with their users in step 5 |
| `Dev`: debug overlay, diagnostics, test harness | 7,000 | Stays C++ until step 5 is done; then only what is still used |
| `Asset/Probes`: inspection for `PoseidonTools` | 1,900 | With the tools |
| `Asset/Addon`: loading of add-ons | 900 | Step 5 Round 1: `AddonRegistry` helper ported (`Core::addon`); remaining config loading stays with step 5 |
| `Asset/Cache` | 400 | Step 3, with shapes and textures (G3, G4) |
| `IO/FileServer`, `LockCache`, `MapFile`: reading ahead, field locks, symbols for diagnostics | 1,400 | Step 5 Round 1: `LockField` and `FileCache` priority/eviction helpers ported (`Core::lock_cache`, `Core::file_cache`); `MapFile` with `Dev` |
| `PoseidonFormats`: C interface for other programs | 900 | Replaced by the Rust modules once nothing else uses it |
| `Random` | 600 | Done (Step 5 Round 0): `Core::random` |
| `Security` | 200 | `XOR1024` is done; `Serial`, a check of old CD keys, is not used and not ported |

## What has been checked

- With the option on and off, on Linux: all unit tests pass, except for 12 that skip themselves. Tests
  that need game data are left out.
- C++ and Rust give the same results on thousands of real and damaged files per format.
- Windows: the game builds on GitHub with the option on (`.github/workflows/windows.yml`), and starts
  under Wine. Without game data it stops at the missing fonts, like the Linux build. The unit tests
  pass there too, except that "crash handler preserves the exception context in a minidump" fails now
  and then: Windows could not write the crash file (error 0x800706F8). It has happened twice, and the same code
  passed the next time. That code is unchanged from the original.
- With real game data, on Windows: the build from commit `9da5aa20` runs with the data of the full
  game. Models of our own work in it: a prop, two weapons, a vehicle and a soldier. Not yet looked
  at: every options page, other languages, the editor.
- The same with commit `863db8be`, which has input and the first part of graphics in Rust: terrain,
  soldiers, weapons and shadows look right. Walking, sprinting, turning with the mouse and shooting
  measure the same as before.
- The same with commit `6838067`, which adds sound, clipping and light in Rust, against a C++ build of the same
  commit. Sound was written to files and measured, not listened to: single shots within 2 dB, balance within 1 dB,
  engine loop, music and fades within 0.5 dB; pause, minimise, save and load, a change of the output device, and
  quitting during gunfire behave the same. Light at night, dusk and dawn is the same, and no holes were seen close
  up. Speed with twelve soldiers: 155 frames per second in C++ and 149 in Rust, where single runs range from 133
  to 169; two other scenes show no clear difference.
- The same with commit `f6de41c`, which adds pictures and text, compared with a build without Rust: pictures of
  all kinds, text in eight languages with both kinds of fonts, briefings, and nine places on three islands are the
  same to the pixel, except for what moves. Speed is the same within what single runs differ: twelve soldiers 135
  pictures per second against 138 in C++. One difference was found, and is fixed since: for damaged textures Rust
  logged an error where C++ does not.
- The same with commit `eea3a25`, which keeps track in Rust of what OpenGL has bound: no difference that the C++
  build does not also show against itself, and no cost. In a gunfight with twelve soldiers the whole Rust build needs
  about 5% more processor time per picture than C++ (124 pictures per second against 127). Part of it may come from
  local changes in that build.
- The same with commit `efb3fe3`, which adds the arithmetic of models: no difference that the C++ build does not also
  show against itself. About 40 kinds of vehicles, objects and soldiers from 30 m to 500 m away with long shadows,
  six seats inside vehicles, everything destroyed at once, and places on three islands. Saving, loading and
  minimising work. In the gunfight the Rust build needs 3 to 4% more processor time per picture than C++, with 132
  pictures per second in both. Optimising the Rust code as one, new in this build, made single calculations up to a
  quarter faster, but no gain is shown in the game: the change from 5% is within what single runs differ. Local
  changes in the Rust build may still be part of it.

- The same with commit `ddbd76f`, which has all of step 3 (drawing with shaders, textures, buffers and shadow maps in
  Rust), on Windows with an AMD card, 1280×720, without smooth edges: 12 pictures by day, 7 at night, and about 40
  objects at five distances match C++, as does the first start without saved shaders. No fault was found. A
  mission of 40 seconds with a squad ran through.

## To try next

All drawing is in Rust and gives the right pictures (see `ddbd76f` above). Not tried yet, with that commit or a later
[Windows build](https://github.com/empy06/E-EWA/actions/workflows/windows.yml) that has passed:

- **Change while playing:** every option for graphics, brightness, the size of the window, full screen and back, and
  smooth edges (MSAA). Alt+Tab, minimise, and load another mission.
- **For half an hour or longer:** textures that turn blurred, black or wrong, and memory that keeps growing.
- What was not looked at before: the tracks of vehicles, also when one drives back over its own; the weight and
  balance of vehicles; animals; buildings that collapse.
- **Speed:** against a C++ build of the same commit without other changes in either. Drawing itself should cost about the
  same: here, switching textures is up to 7% slower than in C++, and most of the rest as fast or faster. Then find
  where the 3 to 4% of `efb3fe3` come from.
- **`--strict`** in a mission: a logged error that C++ does not log ends the game.

**Networking** (rounds 0, 1 and 2): messages, packets, services, sessions (joining/leaving/splitting), voice chat (`VonApp`/`VonNet`), and network rules (paths, segments, votes, auth, bandwidth) now run in Rust with `POSEIDON_USE_RUST` on. With a Windows build that has passed:

- Host a game and join it from a second copy on the same PC (or a second PC on the network), with the Rust option on
  in both. Play ten minutes: soldiers and vehicles that move smoothly for the other player, chat, and leaving and
  joining again.
- The same with the dedicated server (`PoseidonServer`).
- Voice chat between the two, if there is a microphone.
- That the server list shows the game.

Still open from earlier builds; this one will do:

- **Listen to it:** clicks, gaps, and whether close sounds are missing in a firefight. Measuring does not
  show all of that.
- Echo in forests, towns and mountains; voices on the radio; the preview of the volumes and the test of the
  microphone in the options.
- Names over soldiers and other text in the world; faces and flags of players (JPG files); textures of mods in
  DDS, PNG or TGA files; the screens of the options and the editor.
- Fog; Alt+Tab to another program.

## Windows builds

Every push that changes code makes one. It is on the Actions page of the repository, under
Artifacts, as `poseidon-windows-test`: the game, the demo version, the server and `PoseidonTools`.
To run it with the data of the free demo of the remaster:

```
.\PoseidonGameDemo.exe --window -C "FOLDER OF THE DEMO"
```

`--check` starts everything and exits, `--render dummy --no-sound` does so without a window, and
`--mod FOLDER` adds a mod folder.

## Blender exporter

`apps/tools/BlenderAddon/io_export_p3d` turns Blender scenes into models for the engine; see its
README, and `MODEL_BRIEF.md` for how to prepare models. Props, buildings, rifles and vehicles
work. Still missing: bones and animations, walkable floors, paths for computer players, and
separate shapes for bullets and sight.

## Round 2 completed

Round 2 of step 4 (N3 sessions, N5 voice, N6 rules) was resumed, ported in parallel, independently reviewed, fixed for review findings, and merged into `claude/kind-heisenberg-ti7pxa`:

- **N3 sessions** (`Net/src/session`, `Ffi/src/net/session.rs`, `NetSession.h`, `NetTransportNet.cpp`): message splitting/merging (65511 bytes / 4096 parts), rate limit, player map, browser, client, server, and pool. Voice routing, targets, speakers (capped at `VoNClient::MAX_CHANNELS`), and `_voiceGone` draining stay in the C++ shell.
- **N5 voice** (`Audio/src/voice/net`, `Ffi/src/audio/voice_net.rs`, `VoiceNet.h`, `VonApp.*`, `VonNet.hpp`): `VoNRecorder`, `VoNReplayer`, `VoNClient`, `VoNServer` with codec and microphone remaining C++ via function tables, all Rust client calls guarded by `_replayerLock` with notes and callbacks executed outside locks.
- **N6 rules** (`Net/src/rules`, `Ffi/src/net/rules.rs`, `NetRules.h`, switches in `NetworkMisc.cpp`, `NetworkMissionTransfer.cpp`, `NetworkClient*.cpp`, `NetworkServer*.cpp`): paths, segments (with bounded unfinished upload limits), votes, remote exec, mission transfer checks, bandwidth estimates, and dispatch auth.

## Next

1. Real-game multiplayer test of step 4 (rounds 0–2) with voice, in the four pairings of C++ and Rust.
2. The test of step 3 with the real game, see [To try next](#to-try-next).
3. The rest of the look at the Windows build: options pages, languages, the editor.
4. The exporter, from what the first models showed: turn weapons by 90 degrees (the original soldiers
   hold a rifle whose barrel points along the model's left side), seats 0.4 m higher, names for
   headlights and tyre tracks, a warning about shadows (a detail level with over 512 faces or 4096
   vertices casts none), and soldiers with bones.

## Rules

- Same input, same result as the C++. Change behaviour only after a part has been ported.
- No game assets of Bohemia Interactive in this repository. `tests/fixtures/savegame/save.fps` is a
  recorded play session on their map, to be replaced by one of our own.
- The repository is public: no private assets, names or paths, here or in the build artifacts.
