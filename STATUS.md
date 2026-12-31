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
| 3. Sound, input and graphics | 65,000 | Started: sound, input and the first two parts of graphics are in use. Divided up in [STEP3.md](engine/PoseidonRs/STEP3.md) |
| 4. Networking | 58,000 | Not started |
| 5. World, AI, menus, missions, about 1,000 script commands | 283,000 | Not started; needs a design first |
| 6. Start-up, main loop, settings, mods, and what is left | 53,000 | Not started; most of it is replaced or dropped rather than ported, see below |

Step 1 leaves these in C++ until the code that calls them is ported: saved games
(`ParamArchive`; the Rust version exists), saving and merging configs, packing PBO archives, and
`Pactext`, which sends textures to the graphics card.

That is all of `engine/` without the Rust code: about 489,000 lines, headers and comments included. About
31,000 of them have been rewritten so far. The programs in `apps/` come on top (17,000) and are not
planned yet.

Step 6 is made of the parts every other step uses, so each goes when its last user has gone:

| Part | Lines | What happens to it |
|---|---|---|
| `Foundation`: containers, strings, memory, threads, vector arithmetic, system calls | 30,000 | Mostly not ported: Rust's standard library or `Core` does the job. Vector arithmetic comes in step 3 (G2) |
| `Core`: start-up, main loop, settings, profiles, mods and their downloads, progress, task pool | 9,800 | Ported in step 6. Its small types go along with their users in step 5 |
| `Dev`: debug overlay, diagnostics, test harness | 7,000 | Stays C++ until step 5 is done; then only what is still used |
| `Asset/Probes`: inspection for `PoseidonTools` | 1,900 | With the tools |
| `Asset/Addon`: loading of add-ons | 900 | Step 5, with the config classes it registers |
| `Asset/Cache` | 400 | Step 3, with shapes and textures (G3, G4) |
| `IO/FileServer`, `LockCache`, `MapFile`: reading ahead, field locks, symbols for diagnostics | 1,400 | Step 5; `MapFile` with `Dev` |
| `PoseidonFormats`: C interface for other programs | 900 | Replaced by the Rust modules once nothing else uses it |
| `Random` | 600 | Step 5. Must give the same numbers as now |
| `Security` | 200 | `XOR1024` is done; `Serial` (player numbers) comes with networking, step 4 |

## What has been checked

- With the option on and off, on Linux: all unit tests pass, except for 12 that skip themselves. Tests
  that need game data are left out.
- C++ and Rust give the same results on thousands of real and damaged files per format.
- Windows: the game builds on GitHub with the option on (`.github/workflows/windows.yml`), and starts
  under Wine. Without game data it stops at the missing fonts, like the Linux build. The unit tests
  pass there too, except that "crash handler preserves the exception context in a minidump" failed in
  one of six runs: Windows could not write the crash file (error 0x800706F8). That code is
  unchanged from the original.
- With real game data, on Windows: the build from commit `9da5aa20` runs with the data of the full
  game. Models of our own work in it: a prop, two weapons, a vehicle and a soldier. Not yet looked
  at: every options page, other languages, the editor.
- The same with commit `863db8be`, which has input and the first part of graphics in Rust: terrain,
  soldiers, weapons and shadows look right. Walking, sprinting, turning with the mouse and shooting
  measure the same as before.

## To try next

Commit `6838067`, [its Windows build](https://github.com/empy06/E-EWA/actions/runs/52937365748) passed. It is the
first with sound, clipping and light in Rust. The checks so far compare numbers and calls; nobody has heard it
yet. Compare with the build from `863db8be`.

- **Sound:** engines, shots and steps get louder and quieter with distance and come from the right side;
  loops have no gaps or clicks; many sounds at once (a firefight) drop none that are close; echo in
  forests, towns and mountains; voices on the radio follow each other; music fades; the volumes in the
  options work, with their preview; sound goes on after a change of the output device, after Alt+Tab, a
  pause, and loading a game.
- **Quitting** and changing missions while many sounds play: no crash, no hang.
- **Voice chat:** the test of the microphone in the options.
- **Light:** day, dawn, dusk and night; the moon; vehicle headlights and street lamps on people, vehicles and
  ground; fog; water, stars, clouds.
- **Clipping:** no holes or flicker where models meet the edge of the screen, above all close up and in vehicles.
- **Speed:** frames per second at the same place in both builds. Clipping and light cost slightly more in Rust.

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

1. Step 3 of the port, in the order of [STEP3.md](engine/PoseidonRs/STEP3.md).
2. The rest of the look at the Windows build: options pages, languages, the editor.
3. The exporter, from what the first models showed: turn weapons by 90 degrees (the original soldiers
   hold a rifle whose barrel points along the model's left side), seats 0.4 m higher, names for
   headlights and tyre tracks, a warning about shadows (a detail level with over 512 faces or 4096
   vertices casts none), and soldiers with bones.

## Rules

- Same input, same result as the C++. Change behaviour only after a part has been ported.
- No game assets of Bohemia Interactive in this repository. `tests/fixtures/savegame/save.fps` is a
  recorded play session on their map, to be replaced by one of our own.
- The repository is public: no private assets, names or paths, here or in the build artifacts.
