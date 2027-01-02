# Porting guide

How C++ engine code moves to Rust. The game keeps building and running after every step.

| Crate | Purpose |
|---|---|
| `Core` (`poseidon-core`) | Streams, byte strings, ordered hash map, LZSS, binary reader |
| `Formats` (`poseidon-formats`) | File formats, one module each |
| `Script` (`poseidon-script`) | The script language, SQF and SQS, without the commands of the game |
| `Audio`, `Input`, `Render` | Sound, input and graphics; divided up in [STEP3.md](STEP3.md) |
| `Net` | Networking; planned in [STEP4.md](STEP4.md) |
| `Ffi` (`poseidon-ffi`) | C interface the C++ engine calls; the only crate with `unsafe`, but for one call in `Core::path` |
| `Difftest` (`poseidon-difftest`) | Runs C++ and Rust on the same inputs and compares |

`Formats/src/pbo`, `Difftest/src/ops/pbo.rs` and `Difftest/oracle/ops/pbo.cpp` are the
pattern to copy.

## The rule

Same input, same observable result: values, output bytes, order, and whether it fails.
Keep behaviour that looks like a bug, and say so in a comment. Existing saves, mods and
network peers depend on it.

The one exception is undefined behaviour in C++ (reading past a buffer, uninitialised memory,
signed overflow with no single outcome). Give it a safe, fixed result and mark it with a
comment that starts `DIVERGENCE:`, stating what C++ does and what Rust does.

Error *messages* need not match. Log output is not compared.

## Porting a module

1. Read the C++ source, everything it calls, its callers and its tests. Note the edge cases:
   integer widths, truncation, sticky stream errors, fixed buffers, defaults.
2. Write the Rust module from the C++, not from knowledge of the file format. Other
   documentation of these formats describes later games.
3. Port the C++ unit tests that check behaviour. Skip those that only restate the API.
4. Add a comparison op on both sides (below). Dump everything a caller can see.
5. Run it until nothing differs, then with a few other `--seed` values.
6. If the C++ interface is narrow, add a function to `Ffi` and switch the C++ over under
   `POSEIDON_USE_RUST`, leaving the original in the `#else`. If it is not narrow, leave the
   C++ alone and say so; the switch then waits for its callers.

   `Ffi/include/PoseidonRs/Bridge.hpp` has what the C++ side needs: `Rust::Stream` lends a
   `QIStream` to Rust and brings its state back, and `Rust::Reply` takes apart results of
   several values, which Rust sends as one block in an agreed order. Functions in `Ffi` only
   convert arguments; logic belongs in the module.

## Conventions

- **Strings are bytes.** Engine text is NUL-terminated in a legacy code page. Use `&[u8]` and
  `Vec<u8>` with `poseidon_core::text`. Only ASCII changes case.
- **Fixed buffers.** `char name[512]` with a bounded copy keeps 511 bytes. Keep the limit.
- **Integers.** Keep C++ widths and signedness in stored fields. Convert with `try_from` when
  indexing. Use `wrapping_*` where C++ wraps.
- **Floats.** Same operations, same order, same width: `f32` stays `f32`, and an expression
  C++ evaluates in `double` is evaluated in `f64`. No `mul_add`. The harness compares bits.
- **Streams.** `InStream` reproduces `QIStream`, including its sticky `fail`. Code that used
  `std::istream` behaves differently: a short read there sets both `eof` and `fail`, and later
  reads do nothing.
- **Hash order.** Where C++ iterates a `MapStringToClass`, use `StringMap`.
- **Allocation.** Never allocate from a size in the file before checking it against the
  remaining input or a limit.
- **Errors.** A small `enum` per module with `Display` and `Error`. No `anyhow` in libraries,
  no panics on bad input.
- **Structure.** Ordinary Rust: slices, `Option`, `Result`, private fields. Do not recreate
  C++ classes, `Ref<>` or globals. Pass in what C++ takes from a global.
- **Docs.** The module comment names the C++ files it replaces and what was left out.

Shared code goes in `Core` only when a second module needs it.

## Comparison harness

The oracle is a C++ program linked with the engine. For each input, both sides write a plain
text description, and the texts must be identical.

```bash
cmake --preset linux-x64-clang-rwdi -B build/oracle -DPOSEIDON_BUILD_ORACLE=ON
```

```bash
cmake --build build/oracle --target PoseidonOracle
```

Keep it in its own build folder: the option compiles the engine with zeroed locals, which the
game and the unit tests should not get.

```bash
export POSEIDON_ORACLE=$PWD/build/oracle/engine/PoseidonRs/Difftest/oracle/PoseidonOracle
cargo run --release -p poseidon-difftest -- pbo
```

Each op starts from real fixtures and adds damaged copies: flipped bytes, bad sizes, cuts.
`--variants` sets how many, `--seed` which ones, and `--keep DIR` saves every input and both
descriptions.

"C++ crashes" counts inputs on which the original crashed or ran out of memory. Rust passes
if it does not panic. Look at a few: each should be a bug in C++, not in the oracle.

If a difference comes from C++ undefined behaviour, first make the oracle repeatable, for
instance by zeroing the memory it reads. Do not hide differences by dumping less.

## Using the Rust code in the game

```bash
cmake --preset linux-x64-clang-rwdi -DPOSEIDON_USE_RUST=ON
```

Off by default. With it on, the C++ unit tests exercise the Rust code through its real
callers, so run them both ways. An oracle built with it on compares the Rust code reached
through the C++ interface with the Rust code itself, which checks the conversions in between:

```bash
cmake --preset linux-x64-clang-rwdi -B build/rust -DPOSEIDON_USE_RUST=ON -DPOSEIDON_BUILD_ORACLE=ON
```

Some messages about damaged files are worded differently or missing with it on.

## Checks before merging

```bash
cargo fmt --check -p poseidon-core -p poseidon-formats -p poseidon-script -p poseidon-audio -p poseidon-input -p poseidon-net -p poseidon-render -p poseidon-ffi -p poseidon-difftest
```

```bash
cargo clippy -p poseidon-core -p poseidon-formats -p poseidon-script -p poseidon-audio -p poseidon-input -p poseidon-net -p poseidon-render -p poseidon-ffi -p poseidon-difftest --all-targets -- -D warnings
```

```bash
cargo test -p poseidon-core -p poseidon-formats -p poseidon-script -p poseidon-audio -p poseidon-input -p poseidon-net -p poseidon-render -p poseidon-ffi
```

## Status

The last column is about a game built with `POSEIDON_USE_RUST`.

| Area | C++ | Rust | In the game |
|---|---|---|---|
| Streams | `IO/Streams/QStream` | `Core::stream`, `out_stream` | inside the areas below |
| LZSS | `IO/Streams/SsCompress` | `Core::lzss` | yes |
| Ordered map | `Foundation/Containers/HashMap` | `Core::string_map` | no |
| Binary reader | `Asset/Formats/BISBinaryStream` | `Core::reader` | inside the areas below |
| Engine serialization | `IO/Streams/SerializeBin` | `Core::serialize` | inside the areas below |
| PBO | `IO/Streams/QBStream`, `IO/PackFiles` | `Formats::pbo` | reading; packing uses the LZSS and XOR1024 code |
| Config files | `IO/ParamFile`, `IO/ParamFileExt` | `Formats::paramfile` | loading text and binary files; the classes, saving and `ParamFileExt` wait for their callers |
| Saved games and missions | `IO/Serialization/ParamArchive`, `SerializeBinExt` | `Formats::archive` | no, waits for its callers |
| P3D models | `Asset/Formats/P3D`, `World/Model/Model` | `Formats::p3d` | yes, but not `Model::compile` |
| RTM animations | `Asset/Formats/RTM/RTMReader` | `Formats::rtm` | yes |
| Textures | `Graphics/Textures/PAADecoder`, `PAAEncoder`, `DXTCompressor` | `Formats::paa` | yes, but not `Pactext` |
| Terrain worlds | `World/Terrain/WrpReader` | `Formats::wrp` | yes |
| WAV and WSS sounds | `Audio/Core/Format` | `Formats::wave` | yes |
| Bitmap fonts | `Graphics/Rendering/Draw/FontData` | `Formats::font` | yes |
| CSV | `Asset/Formats/Common/CsvReader` | `Formats::csv` | yes |
| Code pages | `UI/Locale/Stringtable/CodepageTranscode` | `Formats::codepage` | yes |
| String tables | `UI/Locale/Stringtable/Stringtable`, `LanguageRegistry`, `SupportedLanguages` | `Formats::stringtable` | yes, but not the list of languages |
| Paths | `IO/Filesystem/Utf8Paths` | `Core::path` | through files and folders |
| Files and folders | `IO/Filesystem`: `DirScanner`, `DirTree`, `FileOps`, `Utf8Paths` | `Formats::fs` | yes |
| Model format detection | `Asset/Formats/Common/FormatDetector` | `Formats::detect` | yes |
| Config and script preprocessor | `IO/PreprocC` | `Formats::preproc` | yes |
| Input | `Input`, see [STEP3.md](STEP3.md) | `Input` | yes, but not the viewer |
| Arithmetic of a frame | `Graphics/Shadow`, `Rendering/Frame`, pass descriptors | `Render` | yes, but not the small inline functions |
| Vertices, clipping, light | `Rendering/Primitives`, `Rendering/Lighting`, `ClipDraw` | `Render` | yes, but not the small inline functions |
| Sound | `PoseidonOpenAL`, `Audio/Core`, voices | `Audio` | yes, but not the preview, the queue of waves and the threads |
| Pictures, textures, text | `Graphics/Textures`, `Rendering/Font`, `Rendering/Draw/Font*` | `Render` | yes, but not FreeType, `stb_image` and the banks |
| The rest of graphics | see [STEP3.md](STEP3.md) | `Render` | not yet |
| Script language | `engine/Evaluator` | `Script` | no, waits for the commands of the game |
| Random | `engine/Random` | `Core::random` | yes |
