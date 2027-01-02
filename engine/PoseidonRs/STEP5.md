# Step 5: World, AI, menus, missions, and script commands

How the fifth step of the port is divided, and how each piece is checked. [PORTING.md](PORTING.md) holds the rules
for every step, [STEP3.md](STEP3.md) covers stateful modules across the C++/Rust boundary, and [STEP4.md](STEP4.md)
covers threads, network timing, and untrusted inputs.

**State:** Round 0 (`Random`), Round 1 (W1 `OcclusionPoly`/`Occlusion`, W2 `RemoteInterp`/`ClothObject`,
W3 `LockField`/`FileCache` policy/`AddonRegistry`), Round 2 (W4 `AlphaSort`/`SurfaceDraw`/`Object2DMapping`/`Indicator`/`Detector`/`Target`,
W5 `RecoilFunction`/`Dammage`, W6 `GearBox`/`ManLipInfo`/`TankNetworkStabilization`), Round 3 (W7 `Path`/`AIStatsCampaign` score leaves,
W8 `OperHeuristic`/`AI::CalcDirection`/`ASOHeuristicFunction`/`TitleEffectTimed`/`SplitTitleLines`/`SubtitleShadowOffset`/`MissionInfo` leaves),
and Round 4 (W9 `MainMenuLayout`/`PresentationRects`/`ProgressBarWidget`/`MeterWidget` leaves,
W10 `NetworkObject::CalculateErrorCoef`/`CalculateMinMaxAvg`/`NetworkFileTransfer` segment math/`RemoteExecTargetSelector` binary codec),
and Round 5 (World `Geography`/`Visibility`/`EnvTracker`/`TankOrCar` leaves, Game `OperMapDoor`/`MissionTemplateCatalog` leaves,
UI `HtmlTextWrap`/`OptionsScrollList`/`GamepadConfig`/`AudioConfig` leaves, and Network `NetTransportMessageAge`/`NetTransportPlayerValidationPolicy`/`NetTransportSessionPolicy` leaves),
and Round 6 (World `Landscape::CalculateBump`/`SurfaceY`, `Simul::AddFriction`/animated texture phase wrap, AI `BuildLicensePlateTextFrame`/`JoinUnitNumbers`,
Game `MissionPathLoader::DescribeMissionFile`, UI `AspectRatio`/`ViewDistanceResolver`, and Network `NetTransportSessionPacketState`/`NetTransportTermination`),
and Round 7 (World `LandscapeLod`/`ObjRadiusRectangle`, AI `AITimeRelative`/`ExpForRank`/`RankFromExp`/`ExperienceForDestroyedCost`/`ASSCostFunction` step cost,
Game `Chat` channel/browse helpers, UI `MouseConfig`/`GraphicsConfig`, and Network `NetTransportClientHandshake`/`NetTransportEnumRequest`/`NetTransportEnumResponse`),
and Round 8 (World `RoadLink`/`RoadCost`/`RoadHeur`/`RandomSound::SelectSound`, AI `AIPathPlanner` heuristic/distance/best-index,
Game `ASOCostFunction` step/door/turn-delta helpers, UI `DisplayConfig` legacy migration/windowed-size/normalize helpers,
and Network `NetTransportPlayerHandshake`/`NetTransportPlayerQueue`),
and Round 9 (World `AvoidSteepChange`/`CmpMountains`/`SensorList::Unimportance` tail/`TrackStep` alpha decay & byte conversion,
AI `RankToSkill`/arcade XZ+angle rotation, Game stateful `ASOIterator`, UI `DisplayStartupOverrides`/`ClampPreferredViewDistance`,
and Network `RateLimit::TokenBucket`/`WireBounds` 9 predicates/`NetTransportSessionCatalog` helpers),
and Round 10 (World `ObjTrash` destroyed-vertex math/`ClipLandKeep` flags/`RoadNet::SelectRoadList` cell clamp/`Target::ExactAimingPosition` extrapolation,
AI `AILocker` position cells, Game `OperMap::GetCost` & `OperMap::IsIntersection`,
UI `ControlsConfig` KBM/modifier helpers & `ContextControlsConfig` prefix/version seed policy,
and Network `NetTransportAddress` URL decode/loopback format/`NetTransportClientSession` age & drop/term state/`NetTransportPlayerQueuePolicy` pending lookup),
and Round 11 (World `TankOrCar` steer-ahead/precision/exhaust smoke params, `TrackStep` simulation precision/quad winding flip, `Dammage` geometry/total-damage action,
AI `AILocker` item cells & `LockPositionMan`/`UnlockPositionMan`, Game `OperMap` field cells & `FindNearestEmpty` `nMax`/house-distance clamp,
UI `GraphicsApply` tier/vsync mapping & `AutoComplete` ASCII word helpers,
and Network `HttpTestRewrite` validation & `NetTransportClientControlMessage` dispatch),
and Round 12 (World `Parachute::BodyFriction`, `SeaGull::BodyFriction`/`WingUpForce`,
AI `AITargetInfo::FadingSideAccuracy`/`FadingTypeAccuracy`/`FadingPositionAccuracy`,
Game `OperField::Rasterize` bounds & overlap rejection,
UI `MissionHtmlLocalization` printf/path/token helpers & `InGameUIGroupUnitLabel::FormatGroupUnitLabel`,
and Network `NetTransportPlayerAckResponse` metadata & `NetTransportChannelInfo` metrics conversion),
and Round 13 (World `Helicopter::BodyFriction`/`RotorUpForce`, `Airplane::UpForce`, `Car::Friction`, `Motorcycle::Friction`,
AI `AIMap::ProcessChange` exposure range & circular dirty-cell enumeration,
Game `OperMap::ResultPath` straight-line run skipping & cost clamping loop,
UI `LanguageRegistry::ParseCodepage` & `MissionLanguageDetector` trailing-slash/relative-asset/normalize helpers,
and Network `NetTransportMessageSend` guaranteed/broadcast flags, max guaranteed payload, and fragment dispatch),
and Round 14 (World `Tank::Friction`, `Tank::LandFriction` local/soft-surface forces, static `AddFriction`, `Ship::DragFriction`/`DragForce`,
AI `AIMap::AddChange` insert-delete cancel scan, `AICenter::GetLanguage`/`IsFriendly`/`IsEnemy`,
Game `OperMap::CreateMap` range clamp, `OperItem` `<`/`<=`, `OperField::CreateField` cell center & water classification,
UI `SupportedLanguages` locale alias prefix matchers,
and Network `NetTransportFragmentQueue` dispatch classifier, `NetTransportPlayerAllocation` slot end & evaluation, `NetTransportPlayerMonitor` dropped-player predicate)
are ported, compared bit-for-bit against C++, and connected under `POSEIDON_USE_RUST`. Next is Round 15 (deeper leaf/stateful slices across World, AI, Game, UI, and World networking).

## What the ~310,500 lines are

Sizes are lines of C++ with headers and comments, rounded.

| Area | C++ location | Size | Round |
|---|---|---|---|
| **Random** | `engine/Random` (`isaac.hpp`, `randomGen.*`) | 600 | 0 |
| **Terrain & geography** | `World/Terrain` (`TerrainProfile`, `Roads`, `Visibility`, `Occlusion`, `Geography`, `Landscape`) | 12,900 | 1 |
| **Simulation leaf math** | `World/Simulation` (`FrameInv`, `RemoteInterp`, `Collisions`, `EnvTracker`, `Cloth`, `Animation`) | 8,700 | 1 |
| **Add-ons & file server** | `Asset/Addon`, `IO/FileServer`, `LockCache` | 2,300 | 1 |
| **Scene & detection** | `World/Scene`, `World/Detection` | 18,900 | 2 |
| **Weapons & ballistics** | `World/Entities/Weapons` | ~12,000 | 2 |
| **Infantry & vehicles** | `World/Entities/Infantry`, `World/Entities/Vehicles` | ~45,700 | 2 |
| **AI** | `engine/Poseidon/AI` (`AICenter`, `AIGroup`, `AISubgroup` FSM, `AIUnit`, `AIRadio`, `ArcadeTemplate`) | 53,400 | 3 |
| **Game & scripting** | `engine/Poseidon/Game` (missions, triggers, waypoints, ~1,000 SQF/SQS script commands) | 30,600 | 3 |
| **UI** | `engine/Poseidon/UI` (menus, HUD, map, campaign/mission screens, options) | 90,000 | 4 |
| **World networking** | `engine/Poseidon/Network` (`NetworkServer*`, `NetworkClient*`, `NetworkMessages`, `NetworkIndices`, `TransferMsg`, `NetworkScriptValueCodec`) | 27,500 | 4 |

Note: `World/Model` (2,100 lines) and `World/Terrain/WrpReader` were largely handled in Steps 1 and 3.

## Pieces and order

Work proceeds bottom-up so leaf math, deterministic RNG, and read-only queries move first, before entity state, AI,
scripting, UI, and world replication.

| Piece | Scope | Rust target | Round |
|---|---|---|---|
| **W0** Random | `engine/Random/{isaac.hpp, randomGen.hpp, randomGen.cpp}`: `QTIsaac<8, u32>`, `RandomTable`, `RandomGenerator` | `Core::random`, `Ffi/src/random.rs` | 0 |
| **W1** Terrain & Geography | `World/Terrain/{TerrainProfile, Roads, Visibility, Occlusion, Geography, Landscape}` pure math/queries | `World::terrain` (leaf `OcclusionPoly`/`Occlusion` done) | 1 |
| **W2** Simulation leaves | `World/Simulation/{FrameInv, RemoteInterp, Collisions, EnvTracker, Cloth}` | `World::sim` (`RemoteInterp`, `ClothObject` done) | 1 |
| **W3** Add-ons & FileServer | `Asset/Addon`, `IO/FileServer`, `LockCache` | `Core::{addon, file_cache, lock_cache}` (helpers done) | 1 |
| **W4** Scene & Detection | Spatial queries, object hierarchy, target detection, line-of-sight | `World::{scene, detection}` (`AlphaSort`, `SurfaceDraw`, `Object2DMapping`, `Indicator`, `Detector`, `Target` leaves done) | 2 |
| **W5** Weapons & damage | Ballistics, projectiles, damage calculation, ammo/magazines | `World::weapons` (`RecoilFunction`, `Dammage` leaves done) | 2 |
| **W6** Infantry & Vehicles | Entity state, locomotion, turrets, crew/seats, physics step | `World::entities` (`GearBox`, `ManLipInfo`, `TankNetworkStabilization` leaves done) | 2 |
| **W7** AI | `AICenter`, `AIGroup`, `AISubgroup` FSM, `AIUnit`, `AIRadio`, `ArcadeTemplate` | `Game::ai` (`Path`, `AIStatsCampaign` score leaves done) | 3 |
| **W8** Game & Scripting | Mission state, triggers, waypoints, ~1,000 SQF/SQS commands (connects Step 2 `Script`) | `Game::mission` (`OperHeuristic`, `CalcDirection`, `ASOHeuristic`, `TitleEffectTimed`, `SplitTitleLines`, `SubtitleShadowOffset`, `MissionInfo` leaves done), `Script` host bindings | 3 |
| **W9** UI | Menus, HUD, map, campaign/mission screens, options | `Ui` (`MainMenuLayout`, `PresentationRects`, `ProgressBarWidget`, `MeterWidget` leaves done) | 4 |
| **W10** World networking | `NetworkServer*`, `NetworkClient*`, `NetworkMessages`, `NetworkIndices`, `TransferMsg`, `NetworkScriptValueCodec` | `Net::world` (`CalculateErrorCoef`, `CalculateMinMaxAvg`, `NetworkFileTransfer` segments, `RemoteExecTargetSelector` codec done) | 4 |

At most three porters work in parallel per round, each in its own git worktree and branch. A piece merges only after
an independent reviewer checks it against C++ and all verification passes.

## Seam rules

- **Pure modules first.** Leaf math, RNG, and query logic live in ordinary Rust modules (`Core`, or new `World`/`Game`
  crates added to the workspace only when their round begins) with no globals and no `unsafe`.
- **Narrow C boundaries.** `Ffi` only converts pointers, slices, and primitive types (`PoseidonRs.h` or per-area
  headers such as `World.h`). Logic stays in the library crate.
- **Exact compatibility.** Every piece stays behind `#if POSEIDON_USE_RUST` (off by default) with the original C++
  verbatim in `#else`. Existing saves, missions, mods, and multiplayer peers depend on identical outputs and RNG
  sequences.
- **Float precision.** Keep C++ widths and promotion rules (`f32` vs `f64`), operation order, and no `mul_add`.
  Comparisons dump IEEE-754 bit patterns as hex.
- **No new external crates.** Reuse `Core` (`math`, `stream`, `reader`, `serialize`, `string_map`, `text`, `random`)
  and the standard library.

## How each piece is checked

1. **Unit tests** in the Rust crate covering edge cases (0, negative values, wraparound, empty/degenerate inputs).
2. **Comparison harness (`Difftest`)** with `0 C++ crashes, 0 DIFFERENT` across three seeds (`--seed 1`, `2`, `3`).
   - **W0 (`random`)**: binary script exercising `RandomTable` fill, lookup, `Seed(x,z)`, `SeedRef(x,z)`, `Seed(x,z,y)`,
     `RandomValue(seed)`, `RandomValue()`, `SetSeed`, `Gauss`, and `PlusMinus`, compared bit-for-bit.
   - Later rounds add per-piece ops under `Difftest/src/ops/` and `Difftest/oracle/ops/`.
3. **Full C++ test suite (32 shards)** with `POSEIDON_USE_RUST` both OFF (`build/plain`) and ON (`build/rust`).
4. **Formatting and lints**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` on `PoseidonRs` crates
   only, and `clang-format --dry-run --Werror` on changed C++ files.

## Files of Round 0 (W0)

| Layer | Path |
|---|---|
| Rust | `engine/PoseidonRs/Core/src/random.rs` (exported from `Core/src/lib.rs`) |
| Interface | `engine/PoseidonRs/Ffi/src/random.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/PoseidonRs.h` |
| C++ switch | `engine/Random/randomGen.hpp` (`RawTable()`), `engine/Random/randomGen.cpp` |
| Comparison | `engine/PoseidonRs/Difftest/src/ops/random.rs`, `engine/PoseidonRs/Difftest/oracle/ops/random.cpp` |

## Files of Round 1 (W1, W2, W3)

| Piece | Layer | Path |
|---|---|---|
| **W1** | Rust | `engine/PoseidonRs/World/src/terrain.rs` (`poseidon-world`) |
| **W1** | Interface | `engine/PoseidonRs/Ffi/src/world_terrain.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/WorldTerrain.h` |
| **W1** | C++ switch | `engine/Poseidon/World/Terrain/Occlusion.cpp` |
| **W1** | Comparison | `engine/PoseidonRs/Difftest/src/ops/terrain_occlusion.rs`, `engine/PoseidonRs/Difftest/oracle/ops/terrain_occlusion.cpp` |
| **W2** | Rust | `engine/PoseidonRs/World/src/sim.rs` (`poseidon-world`) |
| **W2** | Interface | `engine/PoseidonRs/Ffi/src/world_sim.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/WorldSim.h` |
| **W2** | C++ switch | `engine/Poseidon/World/Simulation/RemoteInterp.cpp`, `engine/Poseidon/World/Simulation/Cloth/ClothObject.cpp` |
| **W2** | Comparison | `engine/PoseidonRs/Difftest/src/ops/sim_leaf.rs`, `engine/PoseidonRs/Difftest/oracle/ops/sim_leaf.cpp` |
| **W3** | Rust | `engine/PoseidonRs/Core/src/{addon,file_cache,lock_cache}.rs` |
| **W3** | Interface | `engine/PoseidonRs/Ffi/src/addon_fs.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/AddonFs.h` |
| **W3** | C++ switch | `engine/Poseidon/Asset/Addon/AddonSystem.cpp`, `engine/Poseidon/IO/FileServer.cpp`, `engine/Poseidon/IO/LockCache.cpp` |
| **W3** | Comparison | `engine/PoseidonRs/Difftest/src/ops/addon_fs.rs`, `engine/PoseidonRs/Difftest/oracle/ops/addon_fs.cpp` |

## Files of Round 2 (W4, W5, W6)

| Piece | Layer | Path |
|---|---|---|
| **W4** | Rust | `engine/PoseidonRs/World/src/scene.rs`, `engine/PoseidonRs/World/src/detection.rs` (`poseidon-world`) |
| **W4** | Interface | `engine/PoseidonRs/Ffi/src/world_scene.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/WorldScene.h` |
| **W4** | C++ switch | `engine/Poseidon/World/Scene/Indicator.cpp`, `engine/Poseidon/World/Scene/Object2DMapping.hpp`, `engine/Poseidon/World/Detection/Detector.cpp`, `engine/Poseidon/World/Detection/Target.cpp` |
| **W4** | Comparison | `engine/PoseidonRs/Difftest/src/ops/scene_detection.rs`, `engine/PoseidonRs/Difftest/oracle/ops/scene_detection.cpp` |
| **W5** | Rust | `engine/PoseidonRs/World/src/weapons.rs` (`poseidon-world`) |
| **W5** | Interface | `engine/PoseidonRs/Ffi/src/world_weapons.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/WorldWeapons.h` |
| **W5** | C++ switch | `engine/Poseidon/World/Entities/Weapons/Recoil.cpp`, `engine/Poseidon/World/Entities/Weapons/Dammage.cpp` |
| **W5** | Comparison | `engine/PoseidonRs/Difftest/src/ops/weapons_leaf.rs`, `engine/PoseidonRs/Difftest/oracle/ops/weapons_leaf.cpp` |
| **W6** | Rust | `engine/PoseidonRs/World/src/entities.rs` (`poseidon-world`) |
| **W6** | Interface | `engine/PoseidonRs/Ffi/src/world_entities.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/WorldEntities.h` |
| **W6** | C++ switch | `engine/Poseidon/World/Entities/Vehicles/GearBox.cpp`, `engine/Poseidon/World/Entities/Infantry/Head.cpp` |
| **W6** | Comparison | `engine/PoseidonRs/Difftest/src/ops/entities_leaf.rs`, `engine/PoseidonRs/Difftest/oracle/ops/entities_leaf.cpp` |

## Files of Round 3 (W7, W8)

| Piece | Layer | Path |
|---|---|---|
| **W7** | Rust | `engine/PoseidonRs/Game/src/ai.rs` (`poseidon-game`) |
| **W7** | Interface | `engine/PoseidonRs/Ffi/src/game_ai.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/GameAi.h` |
| **W7** | C++ switch | `engine/Poseidon/AI/Path/PathSteer.cpp`, `engine/Poseidon/AI/AICenterStats.cpp` |
| **W7** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ai_leaf.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ai_leaf.cpp` |
| **W8** | Rust | `engine/PoseidonRs/Game/src/mission.rs` (`poseidon-game`) |
| **W8** | Interface | `engine/PoseidonRs/Ffi/src/game_mission.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/GameMission.h` |
| **W8** | C++ switch | `engine/Poseidon/Game/OperMap.cpp`, `engine/Poseidon/Game/TitEffects.cpp`, `engine/Poseidon/Game/Mission/MissionInfo.cpp` |
| **W8** | Comparison | `engine/PoseidonRs/Difftest/src/ops/game_leaf.rs`, `engine/PoseidonRs/Difftest/oracle/ops/game_leaf.cpp` |

## Files of Round 4 (W9, W10)

| Piece | Layer | Path |
|---|---|---|
| **W9** | Rust | `engine/PoseidonRs/Ui/src/{lib,layout,widgets}.rs` (`poseidon-ui`) |
| **W9** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h` |
| **W9** | C++ switch | `engine/Poseidon/UI/MainMenuLayout.cpp`, `engine/Poseidon/UI/Settings/PresentationRects.cpp`, `engine/Poseidon/UI/Controls/ProgressBarWidget.hpp`, `engine/Poseidon/UI/Options/MeterWidget.hpp` |
| **W9** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_leaf.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_leaf.cpp` |
| **W10** | Rust | `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **W10** | Interface | `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **W10** | C++ switch | `engine/Poseidon/Network/Network.cpp`, `engine/Poseidon/Network/NetworkServerSimulate.cpp`, `engine/Poseidon/Network/NetworkFileTransfer.hpp`, `engine/Poseidon/Network/NetworkScriptValueCodec.cpp` |
| **W10** | Comparison | `engine/PoseidonRs/Difftest/src/ops/net_world_leaf.rs`, `engine/PoseidonRs/Difftest/oracle/ops/net_world_leaf.cpp` |

## Files of Round 5 (World, Game, UI, World networking)

| Slice | Layer | Path |
|---|---|---|
| **World** | Rust | `engine/PoseidonRs/World/src/{terrain,sim,entities}.rs` (`poseidon-world`) |
| **World** | Interface | `engine/PoseidonRs/Ffi/src/{world_terrain,world_sim,world_entities}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{WorldTerrain,WorldSim,WorldEntities}.h` |
| **World** | C++ switch | `engine/Poseidon/World/Terrain/Geography.cpp`, `engine/Poseidon/World/Terrain/Visibility.cpp`, `engine/Poseidon/World/Simulation/EnvTracker.cpp`, `engine/Poseidon/World/Entities/Vehicles/TankOrCar.cpp` |
| **World** | Comparison | `engine/PoseidonRs/Difftest/src/ops/world_r5.rs`, `engine/PoseidonRs/Difftest/oracle/ops/world_r5.cpp` |
| **Game** | Rust | `engine/PoseidonRs/Game/src/mission.rs` (`poseidon-game`) |
| **Game** | Interface | `engine/PoseidonRs/Ffi/src/game_mission.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/GameMission.h` |
| **Game** | C++ switch | `engine/Poseidon/Game/OperMapDoor.cpp`, `engine/Poseidon/Game/Mission/MissionTemplateCatalog.cpp` |
| **Game** | Comparison | `engine/PoseidonRs/Difftest/src/ops/game_r5.rs`, `engine/PoseidonRs/Difftest/oracle/ops/game_r5.cpp` |
| **UI & Net** | Rust | `engine/PoseidonRs/Ui/src/{lib,text,scroll_list,config}.rs` (`poseidon-ui`), `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **UI & Net** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h`, `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **UI & Net** | C++ switch | `engine/Poseidon/UI/Controls/HtmlTextWrap.hpp`, `engine/Poseidon/UI/Options/OptionsScrollList.cpp`, `engine/Poseidon/UI/Settings/{GamepadConfig,AudioConfig}.cpp`, `engine/Poseidon/Network/{NetTransportMessageAge,NetTransportPlayerValidationPolicy}.hpp`, `engine/Poseidon/Network/NetTransportSessionPolicy.cpp` |
| **UI & Net** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_net_r5.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_net_r5.cpp` |

## Files of Round 6 (World, AI, Game, UI, World networking)

| Slice | Layer | Path |
|---|---|---|
| **World** | Rust | `engine/PoseidonRs/World/src/{terrain,sim}.rs` (`poseidon-world`) |
| **World** | Interface | `engine/PoseidonRs/Ffi/src/{world_terrain,world_sim}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{WorldTerrain,WorldSim}.h` |
| **World** | C++ switch | `engine/Poseidon/World/Terrain/Landscape.cpp`, `engine/Poseidon/World/Simulation/Simul.cpp` |
| **World** | Comparison | `engine/PoseidonRs/Difftest/src/ops/world_r6.rs`, `engine/PoseidonRs/Difftest/oracle/ops/world_r6.cpp` |
| **AI & Game** | Rust | `engine/PoseidonRs/Game/src/{ai,mission}.rs` (`poseidon-game`) |
| **AI & Game** | Interface | `engine/PoseidonRs/Ffi/src/{game_ai,game_mission}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{GameAi,GameMission}.h` |
| **AI & Game** | C++ switch | `engine/Poseidon/AI/VehicleAI.cpp`, `engine/Poseidon/AI/UnitNumberList.hpp`, `engine/Poseidon/Game/Mission/MissionPathLoader.hpp` |
| **AI & Game** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ai_game_r6.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ai_game_r6.cpp` |
| **UI & Net** | Rust | `engine/PoseidonRs/Ui/src/{lib,aspect_ratio,config}.rs` (`poseidon-ui`), `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **UI & Net** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h`, `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **UI & Net** | C++ switch | `engine/Poseidon/UI/Settings/{AspectRatio.cpp,ViewDistance.hpp}`, `engine/Poseidon/Network/{NetTransportSessionPacketState,NetTransportTermination}.cpp` |
| **UI & Net** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_net_r6.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_net_r6.cpp` |

## Files of Round 7 (World, AI, Game, UI, World networking)

| Slice | Layer | Path |
|---|---|---|
| **World** | Rust | `engine/PoseidonRs/World/src/{terrain,sim}.rs` (`poseidon-world`) |
| **World** | Interface | `engine/PoseidonRs/Ffi/src/{world_terrain,world_sim}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{WorldTerrain,WorldSim}.h` |
| **World** | C++ switch | `engine/Poseidon/World/Terrain/LandscapeLod.hpp`, `engine/Poseidon/World/Simulation/Collisions.cpp` |
| **World** | Comparison | `engine/PoseidonRs/Difftest/src/ops/world_r7.rs`, `engine/PoseidonRs/Difftest/oracle/ops/world_r7.cpp` |
| **AI & Game** | Rust | `engine/PoseidonRs/Game/src/{ai,mission}.rs` (`poseidon-game`) |
| **AI & Game** | Interface | `engine/PoseidonRs/Ffi/src/{game_ai,game_mission}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{GameAi,GameMission}.h` |
| **AI & Game** | C++ switch | `engine/Poseidon/AI/AICenter.cpp`, `engine/Poseidon/AI/Path/PathPlanner.cpp`, `engine/Poseidon/Game/Chat.cpp` |
| **AI & Game** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ai_game_r7.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ai_game_r7.cpp` |
| **UI & Net** | Rust | `engine/PoseidonRs/Ui/src/{lib,config}.rs` (`poseidon-ui`), `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **UI & Net** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h`, `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **UI & Net** | C++ switch | `engine/Poseidon/UI/Settings/{MouseConfig,GraphicsConfig}.cpp`, `engine/Poseidon/Network/{NetTransportClientHandshake,NetTransportEnumRequest,NetTransportEnumResponse}.cpp` |
| **UI & Net** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_net_r7.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_net_r7.cpp` |

## Files of Round 8 (World, AI, Game, UI, World networking)

| Slice | Layer | Path |
|---|---|---|
| **World** | Rust | `engine/PoseidonRs/World/src/{terrain,weapons}.rs` (`poseidon-world`) |
| **World** | Interface | `engine/PoseidonRs/Ffi/src/{world_terrain,world_weapons}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{WorldTerrain,WorldWeapons}.h` |
| **World** | C++ switch | `engine/Poseidon/World/Terrain/Roads.cpp`, `engine/Poseidon/World/Entities/Weapons/Weapons.cpp` |
| **World** | Comparison | `engine/PoseidonRs/Difftest/src/ops/world_r8.rs`, `engine/PoseidonRs/Difftest/oracle/ops/world_r8.cpp` |
| **AI & Game** | Rust | `engine/PoseidonRs/Game/src/{ai,mission}.rs` (`poseidon-game`) |
| **AI & Game** | Interface | `engine/PoseidonRs/Ffi/src/{game_ai,game_mission}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{GameAi,GameMission}.h` |
| **AI & Game** | C++ switch | `engine/Poseidon/AI/Path/PathPlanner.cpp`, `engine/Poseidon/Game/OperMap.cpp` |
| **AI & Game** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ai_game_r8.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ai_game_r8.cpp` |
| **UI & Net** | Rust | `engine/PoseidonRs/Ui/src/{lib,config}.rs` (`poseidon-ui`), `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **UI & Net** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h`, `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **UI & Net** | C++ switch | `engine/Poseidon/UI/Settings/DisplayConfig.cpp`, `engine/Poseidon/Network/{NetTransportPlayerHandshake,NetTransportPlayerQueue}.cpp` |
| **UI & Net** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_net_r8.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_net_r8.cpp` |

## Files of Round 9 (World, AI, Game, UI, World networking)

| Slice | Layer | Path |
|---|---|---|
| **World** | Rust | `engine/PoseidonRs/World/src/{terrain,entities}.rs` (`poseidon-world`) |
| **World** | Interface | `engine/PoseidonRs/Ffi/src/{world_terrain,world_entities}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{WorldTerrain,WorldEntities}.h` |
| **World** | C++ switch | `engine/Poseidon/World/Terrain/{Geography,Visibility}.cpp`, `engine/Poseidon/World/Entities/Vehicles/Tracks.cpp` |
| **World** | Comparison | `engine/PoseidonRs/Difftest/src/ops/world_r9.rs`, `engine/PoseidonRs/Difftest/oracle/ops/world_r9.cpp` |
| **AI & Game** | Rust | `engine/PoseidonRs/Game/src/{ai,mission}.rs` (`poseidon-game`) |
| **AI & Game** | Interface | `engine/PoseidonRs/Ffi/src/{game_ai,game_mission}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{GameAi,GameMission}.h` |
| **AI & Game** | C++ switch | `engine/Poseidon/AI/ArcadeTemplate.cpp`, `engine/Poseidon/Game/OperMap.cpp` |
| **AI & Game** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ai_game_r9.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ai_game_r9.cpp` |
| **UI & Net** | Rust | `engine/PoseidonRs/Ui/src/{lib,config}.rs` (`poseidon-ui`), `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **UI & Net** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h`, `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **UI & Net** | C++ switch | `engine/Poseidon/UI/Settings/{DisplayStartupOverrides.hpp,GameSettingsConfig.cpp}`, `engine/Poseidon/Network/{RateLimit.hpp,WireBounds.hpp,NetTransportSessionCatalog.cpp}` |
| **UI & Net** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_net_r9.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_net_r9.cpp` |

## Files of Round 10 (World, AI, Game, UI, World networking)

| Slice | Layer | Path |
|---|---|---|
| **World** | Rust | `engine/PoseidonRs/World/src/{scene,terrain,detection}.rs` (`poseidon-world`) |
| **World** | Interface | `engine/PoseidonRs/Ffi/src/{world_scene,world_terrain}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{WorldScene,WorldTerrain}.h` |
| **World** | C++ switch | `engine/Poseidon/World/Scene/ObjTrash.cpp`, `engine/Poseidon/World/Terrain/Roads.cpp`, `engine/Poseidon/World/Detection/Target.cpp` |
| **World** | Comparison | `engine/PoseidonRs/Difftest/src/ops/world_r10.rs`, `engine/PoseidonRs/Difftest/oracle/ops/world_r10.cpp` |
| **AI & Game** | Rust | `engine/PoseidonRs/Game/src/{ai,mission}.rs` (`poseidon-game`) |
| **AI & Game** | Interface | `engine/PoseidonRs/Ffi/src/{game_ai,game_mission}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{GameAi,GameMission}.h` |
| **AI & Game** | C++ switch | `engine/Poseidon/AI/AIUnit.cpp`, `engine/Poseidon/Game/OperMap.cpp` |
| **AI & Game** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ai_game_r10.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ai_game_r10.cpp` |
| **UI & Net** | Rust | `engine/PoseidonRs/Ui/src/{lib,config}.rs` (`poseidon-ui`), `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **UI & Net** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h`, `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **UI & Net** | C++ switch | `engine/Poseidon/UI/Settings/{ControlsConfig,ContextControlsConfig}.cpp`, `engine/Poseidon/Network/{NetTransportAddress.hpp,NetTransportClientSession.cpp,NetTransportPlayerQueuePolicy.hpp}` |
| **UI & Net** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_net_r10.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_net_r10.cpp` |

## Files of Round 11 (World, AI, Game, UI, World networking)

| Slice | Layer | Path |
|---|---|---|
| **World** | Rust | `engine/PoseidonRs/World/src/{entities,weapons}.rs` (`poseidon-world`) |
| **World** | Interface | `engine/PoseidonRs/Ffi/src/{world_entities,world_weapons}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{WorldEntities,WorldWeapons}.h` |
| **World** | C++ switch | `engine/Poseidon/World/Entities/Vehicles/{TankOrCar,Tracks}.cpp`, `engine/Poseidon/World/Entities/Weapons/Dammage.cpp` |
| **World** | Comparison | `engine/PoseidonRs/Difftest/src/ops/world_r11.rs`, `engine/PoseidonRs/Difftest/oracle/ops/world_r11.cpp` |
| **AI & Game** | Rust | `engine/PoseidonRs/Game/src/{ai,mission}.rs` (`poseidon-game`) |
| **AI & Game** | Interface | `engine/PoseidonRs/Ffi/src/{game_ai,game_mission}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{GameAi,GameMission}.h` |
| **AI & Game** | C++ switch | `engine/Poseidon/AI/AIUnit.cpp`, `engine/Poseidon/Game/OperMap.cpp` |
| **AI & Game** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ai_game_r11.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ai_game_r11.cpp` |
| **UI & Net** | Rust | `engine/PoseidonRs/Ui/src/{lib,config,text}.rs` (`poseidon-ui`), `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **UI & Net** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h`, `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **UI & Net** | C++ switch | `engine/Poseidon/UI/Settings/GraphicsApply.cpp`, `engine/Poseidon/UI/Locale/AutoComplete.cpp`, `engine/Poseidon/Network/{HttpTestRewrite.cpp,NetTransportClientControlMessage.hpp}` |
| **UI & Net** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_net_r11.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_net_r11.cpp` |

## Files of Round 12 (World, AI, Game, UI, World networking)

| Slice | Layer | Path |
|---|---|---|
| **World** | Rust | `engine/PoseidonRs/World/src/entities.rs` (`poseidon-world`) |
| **World** | Interface | `engine/PoseidonRs/Ffi/src/world_entities.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/WorldEntities.h` |
| **World** | C++ switch | `engine/Poseidon/World/Entities/Vehicles/{Parachute,SeaGull}.cpp` |
| **World** | Comparison | `engine/PoseidonRs/Difftest/src/ops/world_r12.rs`, `engine/PoseidonRs/Difftest/oracle/ops/world_r12.cpp` |
| **AI & Game** | Rust | `engine/PoseidonRs/Game/src/{ai,mission}.rs` (`poseidon-game`) |
| **AI & Game** | Interface | `engine/PoseidonRs/Ffi/src/{game_ai,game_mission}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{GameAi,GameMission}.h` |
| **AI & Game** | C++ switch | `engine/Poseidon/AI/AICenterStats.cpp`, `engine/Poseidon/Game/OperMapDoor.cpp` |
| **AI & Game** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ai_game_r12.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ai_game_r12.cpp` |
| **UI & Net** | Rust | `engine/PoseidonRs/Ui/src/{lib,text}.rs` (`poseidon-ui`), `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **UI & Net** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h`, `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **UI & Net** | C++ switch | `engine/Poseidon/UI/Locale/MissionHtmlLocalization.cpp`, `engine/Poseidon/UI/InGame/InGameUIGroupUnitLabel.hpp`, `engine/Poseidon/Network/{NetTransportPlayerAckResponse,NetTransportChannelInfo}.hpp` |
| **UI & Net** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_net_r12.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_net_r12.cpp` |

## Files of Round 13 (World, AI, Game, UI, World networking)

| Slice | Layer | Path |
|---|---|---|
| **World** | Rust | `engine/PoseidonRs/World/src/entities.rs` (`poseidon-world`) |
| **World** | Interface | `engine/PoseidonRs/Ffi/src/world_entities.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/WorldEntities.h` |
| **World** | C++ switch | `engine/Poseidon/World/Entities/Vehicles/Air/{Helicopter,Airplane}.cpp`, `engine/Poseidon/World/Entities/Vehicles/Ground/{Car,Motorcycle}.cpp` |
| **World** | Comparison | `engine/PoseidonRs/Difftest/src/ops/world_r13.rs`, `engine/PoseidonRs/Difftest/oracle/ops/world_r13.cpp` |
| **AI & Game** | Rust | `engine/PoseidonRs/Game/src/{ai,mission}.rs` (`poseidon-game`) |
| **AI & Game** | Interface | `engine/PoseidonRs/Ffi/src/{game_ai,game_mission}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{GameAi,GameMission}.h` |
| **AI & Game** | C++ switch | `engine/Poseidon/AI/AICenterStats.cpp`, `engine/Poseidon/Game/OperMapDoor.cpp` |
| **AI & Game** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ai_game_r13.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ai_game_r13.cpp` |
| **UI & Net** | Rust | `engine/PoseidonRs/Ui/src/{lib,text}.rs` (`poseidon-ui`), `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **UI & Net** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h`, `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **UI & Net** | C++ switch | `engine/Poseidon/UI/Locale/{LanguageRegistry,MissionLanguageDetector}.cpp`, `engine/Poseidon/Network/NetTransportMessageSend.hpp` |
| **UI & Net** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_net_r13.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_net_r13.cpp` |

## Files of Round 14 (World, AI, Game, UI, World networking)

| Slice | Layer | Path |
|---|---|---|
| **World** | Rust | `engine/PoseidonRs/World/src/entities.rs` (`poseidon-world`) |
| **World** | Interface | `engine/PoseidonRs/Ffi/src/world_entities.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/WorldEntities.h` |
| **World** | C++ switch | `engine/Poseidon/World/Entities/Vehicles/Ground/Tank.cpp`, `engine/Poseidon/World/Entities/Vehicles/Misc/Ship.cpp` |
| **World** | Comparison | `engine/PoseidonRs/Difftest/src/ops/world_r14.rs`, `engine/PoseidonRs/Difftest/oracle/ops/world_r14.cpp` |
| **AI & Game** | Rust | `engine/PoseidonRs/Game/src/{ai,mission}.rs` (`poseidon-game`) |
| **AI & Game** | Interface | `engine/PoseidonRs/Ffi/src/{game_ai,game_mission}.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/{GameAi,GameMission}.h` |
| **AI & Game** | C++ switch | `engine/Poseidon/AI/AICenterStats.cpp`, `engine/Poseidon/Game/{OperMap,OperMapDoor}.cpp` |
| **AI & Game** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ai_game_r14.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ai_game_r14.cpp` |
| **UI & Net** | Rust | `engine/PoseidonRs/Ui/src/{lib,text}.rs` (`poseidon-ui`), `engine/PoseidonRs/Net/src/world.rs` (`poseidon-net`) |
| **UI & Net** | Interface | `engine/PoseidonRs/Ffi/src/ui_leaf.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/UiLeaf.h`, `engine/PoseidonRs/Ffi/src/net/world.rs`, `engine/PoseidonRs/Ffi/include/PoseidonRs/NetWorld.h` |
| **UI & Net** | C++ switch | `engine/Poseidon/UI/Locale/SupportedLanguages.cpp`, `engine/Poseidon/Network/{NetTransportFragmentQueue,NetTransportPlayerAllocation,NetTransportPlayerMonitor}.hpp` |
| **UI & Net** | Comparison | `engine/PoseidonRs/Difftest/src/ops/ui_net_r14.rs`, `engine/PoseidonRs/Difftest/oracle/ops/ui_net_r14.cpp` |
