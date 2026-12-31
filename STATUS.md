# Status of the Rust port

Updated 2026-12-31. Work happens on the branch `claude/kind-heisenberg-ti7pxa`; `main` is the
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
| 3. Sound, input and graphics | 65,000 | Not started |
| 4. Networking | 58,000 | Not started |
| 5. World, AI, menus, missions, about 1,000 script commands | 283,000 | Not started; needs a design first |

Step 1 leaves these in C++ until the code that calls them is ported: saved games
(`ParamArchive`; the Rust version exists), saving and merging configs, packing PBO archives, and
`Pactext`, which sends textures to the graphics card.

## What has been checked

- With the option on and off, on Linux: all unit tests pass, but for 12 that skip themselves. Tests
  that need game data are left out.
- C++ and Rust give the same results on thousands of real and damaged files per format.
- Windows: the game builds on GitHub with the option on (`.github/workflows/windows.yml`), and starts
  under Wine. Without game data it stops at the missing fonts, like the Linux build. The unit tests
  pass there too, except that "crash handler preserves the exception context in a minidump" failed in
  one of two runs: Windows could not write the crash file (error 0x800706F8). That code is
  unchanged from the original.
- **Not checked yet:** a run with real game data, on any system, and a model from the Blender
  exporter inside the running game.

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

## Next

1. Run the Windows build with the data of the demo: menus and fonts, every options page, another
   language, a mission, sounds, the editor. Fix what differs from the original.
2. Get one exported prop into the game, then a rifle and a vehicle.
3. Bones and animations in the exporter, for soldiers.
4. Step 3 of the port, one module at a time as described in PORTING.md.

## Rules

- Same input, same result as the C++. Change behaviour only after a part has been ported.
- No game assets of Bohemia Interactive in this repository. `tests/fixtures/savegame/save.fps` is a
  recorded play session on their map, to be replaced by one of our own.
- The repository is public: no private assets, names or paths, here or in the build artifacts.
