# Step 5: World, AI, menus, missions, and script commands

How the fifth step of the port is divided, and how each piece is checked. [PORTING.md](PORTING.md) holds the rules
for every step, [STEP3.md](STEP3.md) covers stateful modules across the C++/Rust boundary, and [STEP4.md](STEP4.md)
covers threads, network timing, and untrusted inputs.

**State:** Round 0 (`Random`) is ported, compared bit-for-bit against C++, and connected under `POSEIDON_USE_RUST`.
Next is Round 1 (terrain/geography leaf math, simulation leaf math, and addon/file-server helpers).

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
| **W1** Terrain & Geography | `World/Terrain/{TerrainProfile, Roads, Visibility, Occlusion, Geography, Landscape}` pure math/queries | `World::terrain` (new crate when started) | 1 |
| **W2** Simulation leaves | `World/Simulation/{FrameInv, RemoteInterp, Collisions, EnvTracker, Cloth}` | `World::sim` | 1 |
| **W3** Add-ons & FileServer | `Asset/Addon`, `IO/FileServer`, `LockCache` | `Formats::addon` / `Core::file_server` | 1 |
| **W4** Scene & Detection | Spatial queries, object hierarchy, target detection, line-of-sight | `World::scene`, `World::detection` | 2 |
| **W5** Weapons & damage | Ballistics, projectiles, damage calculation, ammo/magazines | `World::weapons` | 2 |
| **W6** Infantry & Vehicles | Entity state, locomotion, turrets, crew/seats, physics step | `World::entities` | 2 |
| **W7** AI | `AICenter`, `AIGroup`, `AISubgroup` FSM, `AIUnit`, `AIRadio`, `ArcadeTemplate` | `Game::ai` | 3 |
| **W8** Game & Scripting | Mission state, triggers, waypoints, ~1,000 SQF/SQS commands (connects Step 2 `Script`) | `Game::mission`, `Script` host bindings | 3 |
| **W9** UI | Menus, HUD, map, campaign/mission screens, options | `Ui` | 4 |
| **W10** World networking | `NetworkServer*`, `NetworkClient*`, `NetworkMessages`, `NetworkIndices`, `TransferMsg`, `NetworkScriptValueCodec` | `Net::world` | 4 |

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
