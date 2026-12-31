# Step 3: sound, input and graphics

How the third step of the port is divided, who owns which files, and how each piece is checked.
[PORTING.md](PORTING.md) holds the rules that apply to every step. This file adds what is different
here: these parts keep state, run every frame, and talk to OpenAL, SDL and OpenGL.

## Pieces and order

Sizes are lines of C++, with headers.

| Piece | C++ | Size | Rust | Round |
|---|---|---|---|---|
| **S1** Voice choice and volume | `Audio/Core/{VoiceBudget,WaveLifecycle,WaveLogic}`, `Audio/Shared`, the arithmetic of `SoundScene::AdvanceAll` | 1,100 | `Audio` | 1 |
| **S2** OpenAL backend | `PoseidonOpenAL/{WaveOAL,SoundSystemOAL,WaveStreamingBuffers,EFXPresets}` | 3,900 | `Audio` | 1 |
| **S3** Microphone and speaker | `PoseidonOpenAL/Voice`, `Audio/Voice/{VonBuffer,VonCapture,VonSpeaker,MicLoopback}` and the PCM codec | 1,300 | `Audio` | 1 |
| **I1** Devices | `Input/{KeyboardState,MouseState,GamepadState,ComboDetector,ResponseCurve,MouseTuning,RumbleManager}`, the arithmetic of `InputProcessingSdl` | 1,700 | `Input` | 1 |
| **I2** Bindings and actions | `Input/{InputSubsystem,InputProfile,InputCode,InputBinding,ControlsCategory,UserActionDesc}` | 2,400 | `Input` | 1 |
| **I3** Controller menus and viewer | `Input/{ControllerUiLayout,ControllerUiScene,ViewerController,ViewerControlsApply}`, vehicle and infantry controls | 1,000 | `Input` | 1 |
| **G1** Arithmetic of a frame | `Graphics/Shadow`, `Rendering/Frame`, render pass descriptors, `Clip2D`, `MipmapLayout`, window placement | 4,400 | `Render` | 1 |
| **G2** Vertices and light | `Core::math`; `Rendering/{Primitives,Lighting}`, `ClipDraw`, `DrawPoly`, colours | 5,900 | `Render` | 2 |
| **G4** Pictures and text | `Textures/{Image,DDSConverter,JpgImport,TextureBank}` and others, `Pactext`, text layout | 7,000 | `Render` | 2 |
| **G3** Shapes | `Rendering/Shape` | 9,600 | `Render` | 3 |
| **G5** OpenGL backend | `PoseidonGL33` | 10,700 | `Render` | 3 and 4 |

G5 has five parts, see [below](#the-opengl-backend). Its groundwork is done: what is bound
(`GL33BindCache`), the trait `Gl`, and the check. Shaders (A), textures (B), buffers (C) and drawing (D) are merged.

**All pieces are merged.** Of G5, the window and start-up (E) stay C++: what is left there passes settings and events
between SDL and the engine, and calculates nothing.

A round has at most three porters, and a piece goes in only after a reviewer who did not write it
has compared it with the C++. G2 waits for G1, G3 for G2, and G5 for G2 and G4.

### The OpenGL backend

| Part | C++ in `PoseidonGL33` | Rust | After |
|---|---|---|---|
| **A** Shaders and their constants | `EngineGL33_{Shaders,Material}` | `gl/shader` | – |
| **B** Textures | `TextureGL33*`, `TextureBankGL33_*` | `gl/texture` | – |
| **C** Buffers, render targets, shadow maps | `EngineGL33_{VertexBuffer,ShadowDepth,2DRendering}`, `GLVertexAttribLayouts` | `gl/buffer` | – |
| **D** State, queues, 2D, drawing | `EngineGL33_{State,Queue,2D,DrawShared,Mesh,Draw}`, test patterns of `_Lifecycle` | `gl/draw` | A |
| **E** Window and start-up | `EngineGL33`, the rest of `_Lifecycle`, `SDLEventWindow` | stays C++ | – |

- `Render/src/gl` has one `Backend` with a field for each part, and the `Device`: OpenGL behind the trait `Gl`, what
  is bound, and the log. `Ffi/src/gl33` and `GL33.h` are the C interface, a file for each part.
- C++ gets the one backend from `RustGL33()`. Rust calls OpenGL through the variables of glad, so it does not matter
  when they are loaded. Both languages can call OpenGL while the parts move one after the other; binds of vertex
  arrays and 2D textures always go through the `Device`.
- Shader texts, log messages for people and the names of debug groups stay the same.

### Not in this step

| C++ | Why | When |
|---|---|---|
| `Audio/{DynSound,Speaker}`, the rest of `SoundScene` | Radio messages, AI units, config, `Ref<>` | step 5 |
| `Audio/Voice/{VonApp,VonTransport,VonNet,OpusCodec}` | Sockets and network messages | step 4 |
| `Rendering/Effects/Smokes`, `Frame/{SceneExtractor,WorldFrameObserver}`, `Cursor` | They are, or read, objects of the world | step 5 |
| Dummy, text and capture backends; the two backend factories | Test doubles and registration; nothing to gain | stay |
| The class `Shape` itself | Used by over 100 files outside graphics; G3 moves its algorithms only | step 5 |
| `ShapeDraw`, the cache of shadows, reading and writing of model files by `Shape`, proxies | Objects of the engine, `Ref<>`, streams | step 5, with the class `Shape` |
| `Textures/ModelRenderer` | Draws wireframes for tools and previews only; the game does not use it | with the tools |
| Calls of SDL, `gladLoadGL`, loading of the OpenAL library | Thin, and per system | stay |

## Where the parts meet

- **Between modules:** nothing in one of the three crates may use another. What two need goes to `Core`.
- **C++ keeps the class, Rust gets the work.** `IWave`, `IAudioSystem`, `Engine`, `Input` and
  `InputSubsystem` have callers all over the engine, so their C++ classes stay as shells under
  `POSEIDON_USE_RUST`, and the interface callers see does not change.
- **State.** Where other C++ files read the fields directly, C++ keeps the storage and Rust borrows it for the
  length of a call (`GInput`: eight files outside `Input` and the tests). Where the fields are private, Rust owns
  the state and the shell holds a handle (`WaveOAL`, `SoundSystemOAL`, later `EngineGL33`).
- **Globals are arguments.** Time, `ENGINE_CONFIG`, listener, window size, and for G5 the sun, camera and
  fog that the C++ takes from `GScene`: the shell reads them and passes them in.
- **Callbacks.** Rust never calls C++ while it holds a lock or a borrow of its state. `OnTerminate` and
  `OnPlay` can start or drop other sounds. Return what has to be called, in order, and let the shell do it.
- **OpenAL and OpenGL** sit behind a trait with one method per function used (`Al`, `Gl`). `Ffi` implements it
  with the function pointers C++ has already loaded. No new crates for either.
- **Threads.** Sound has the streaming thread and decoding on `TaskPool`. The wave must outlive a decode, which
  runs without the lock, and Vorbis files must not be used by two threads at once.
- **Order of equal elements.** `Foundation::QSort` is not stable. S1 ports it to `Core::sort`; the standard
  sort would pick other voices.

## Who owns which files

A porter changes only these, in its own worktree. Everything else is read-only: ask, or report it.

| | Sound | Input | Graphics |
|---|---|---|---|
| Rust | `PoseidonRs/Audio/`, `Core/src/sort.rs` | `PoseidonRs/Input/` | `PoseidonRs/Render/`; `Core/src/math.rs` from G2 |
| C interface | `Ffi/src/audio.rs`, `Audio.h` | `Ffi/src/input.rs`, `Input.h` | `Ffi/src/render.rs`, `Render.h` |
| Comparison | `ops/audio*` on both sides | `ops/input*` | `ops/render*` |
| C++, under the switch | `Audio/`, `PoseidonOpenAL/` | `Input/` | the files of the piece in `Graphics/`, `PoseidonGL33/` |
| Tests | `tests/unit/.../Audio` | `tests/unit/.../Input` | `tests/unit/.../Graphics` |

Any of the three may become a folder. The coordinator alone changes `Cargo.toml` of the workspace,
CMake files, `Bridge.hpp`, `PORTING.md`, this file and `STATUS.md`, and merges.
Existing unit tests are not changed to fit the Rust code; one that cannot apply to it (because it looks into
private C++ fields) is reported.

## How each piece is checked

Files in, text out is not enough here. The harness still compares two texts, but the input of an op is a
**script**: bytes that are read as a list of steps with their numbers (press this key, 16 ms pass, play that
wave, move the listener). Both sides run the same steps on fresh state and describe the state after each.
Generated scripts reach long and odd sequences that no test author thinks of.

| Piece | Compared | What this cannot show |
|---|---|---|
| S1 | Every decision and volume as bits, for scripts with many voices, equal loudness included | – |
| S2 | **The list of OpenAL calls** with all arguments. Both sides get the same fake OpenAL, driven by the script: it answers queries, runs buffers out and returns errors. `OpenALRuntime::detail::GetApiStorage()` takes the fake on the C++ side. Streaming is stepped by hand, without the thread | Races between threads: stress test with the thread on, under ThreadSanitizer for the C++ shell |
| S2 | The samples OpenAL Soft renders into memory (`ALC_SOFT_loopback`, see `test_oal_loopback.cpp`), C++ build against Rust build | How it sounds on real hardware |
| S3 | Buffers and calls as for S2, with a fake microphone | A real microphone |
| I1, I2, I3 | The whole state after every step, actions of all contexts, and for menus the prompts and what gets sent | The feel of real devices |
| G1, G2, G3 | Numbers as bits, for generated scenes, cameras and suns, and the model fixtures | – |
| G4 | Pixels and bytes, as in step 1; for text the position of every letter | Fonts of the game |
| G5 | **The list of OpenGL calls** with arguments and uploaded data, of the whole real `EngineGL33` | – |
| G5 | The picture. The real `EngineGL33` draws with Mesa's software renderer | Drivers of real graphics cards |

**The list of OpenGL calls** works differently from other ops. `Difftest/oracle/gl33` is a program of its own,
`PoseidonOracleGL33`, which is built twice: with `POSEIDON_USE_RUST` off and on. Both run the same script on a fake
OpenGL (`FakeGL.hpp`), and `poseidon-difftest --gl33 <program off> --gl33-rust <program on>` compares what they
wrote. So the C++ shells are checked too, and nothing has to be written twice. `Stage.hpp` has the engine and a
scene; a run takes about 10 ms. The fake can fail like a driver does: compile and link errors, mapping, framebuffers,
missing extensions, little memory. The dump also says whether an error was logged, because `--strict` ends
the game then.

**The picture** needs no screen: with `GL33_REAL=1` in the environment, the same scripts run on the OpenGL of the
computer, which Mesa draws in software. The dump then has a hash of every finished picture instead of the calls, and
`GL33_PICTURES=<folder>` also writes the pictures as files. A script takes a few seconds, so use few variants.
Two ops crash there, without Rust too, and say nothing: `gl33_buffer_second` draws a shape that a closed engine has
made, which the game, with its one engine, does not do, and `gl33_draw_none` is about having no OpenGL.

What no check here can judge is a run with the real game data and a real sound and graphics card. After each
round, `STATUS.md` names the commit to try and what to look and listen for.

Each piece also has to pass, as before: the C++ unit tests with the switch on and off, the ported tests,
0 DIFFERENT on three seeds, clippy and rustfmt, and the Windows build on GitHub.

## Known behaviour to keep

These are in the original, so the port repeats them, except that Rust never writes past a buffer. They are to be changed afterwards, in C++ and Rust together.

- Graphics settings are applied before the world exists, so static objects have no shadow after a start
  until shadows are switched on again.
- `StreetLampType::InitShape` and the constructor of `StreetLamp` use the model without asking whether there is
  one, so creating a "StreetLamp", whose class has no model, in a script crashes the game (`ObjectClasses.cpp`).
- `Pactext` logs "Texture format" for every DXT5 texture: its pitch code has no case for DXT5, and DXT3 and
  DXT4 lack a `break`. The textures look right. (G4)
- `EngineGL33::DrawPoly` (both versions in `EngineGL33_2D.cpp`) fills buffers for 32 corners before it checks
  the number, and clipping can add up to four. Nothing is hit today: every caller passes 3 or 4 corners. (G5)
- The backend calls `glProgramParameteri` without asking whether the driver has it. Plain OpenGL 3.3 does not, and the
  game crashes at the start. OpenGL 4.1 does. (G5)
- `VoNJitterBuffer::pull` never drops a voice packet whose origin is not a whole number of frames away from the
  others. It plays silence from then on, or, without a source, `drainDecodedOnly` does not end. The game itself
  never sends such a packet. Fix it before games with strangers, at the latest with step 4: drop what lies
  behind the play position. (S3)
- Shapes (G3; read in the C++, not seen in the game): the property `canbeoccluded` of a model takes its value from
  `canocclude`, and a nearly transparent model gets the view density 0 only to have it overwritten, for want of an
  `else` (`ShapeLOD.cpp`). Turning a model around turns the same phase of its animations many times instead of each
  once, and can go past the end of the list (`ShapeFile.cpp`). Shapes copied with `Shape(shape, ...)` lose their
  proxies (`ShapeSetup.cpp`). Sorting by texture looks at the flags of the first face twice (`Shape.cpp`). The cache
  of shadows never counts, so only time limits it: unused shadows go after a minute (`Shadow.cpp`).
- Shaders (G5 A; read in the C++): the waves of water do not move, since their shift is written to the third column
  of the texture matrix, which the shader multiplies by 0; it belongs in the fourth, `move[12]` and `move[13]`. The
  file with compiled shaders does not notice shaders from `--shader-override-dir`: a file from before hides them, and
  one made with them keeps them when they are gone.
- Textures (G5 B): the limit for textures is what is in use plus what is free, and at most 512 MB count as free. With
  a card that has clearly more, or a driver that does not say, the limit grows with the use, and nothing is ever
  evicted. A texture whose file gets larger while it is loaded keeps its old sizes: the picture can turn black, and
  C++ writes past the end of its memory. C++ does so too for widths such as 5 pixels, and crashes when a texture is
  mixed with one that is missing. Rust has room for these and shows black.
- Buffers (G5 C; read in the C++): if the driver has fewer samples for smooth edges than are wanted, the render target
  is made anew in every frame, which costs time. If the framebuffer of the shadow map failed once and then the
  resolution from before is wanted, the broken one counts as good; a picture of the map written then
  (`DumpShadowMap`) goes past the end of its memory in C++. After a screenshot of a window without a size, the next
  drawing goes to the wrong framebuffer.
- Drawing (G5 D; read in the C++): when the vertex buffer is full in the middle of a list of points, the queue for them
  is freed while it is still being filled, and points added after that, such as stars, can be missing. A polygon in 2D
  with more than 32 corners writes past the end of its memory in C++.

One difference on purpose: on Windows, the original reads the folder of the shader cache, and that of
`--shader-override-dir`, in the code page of the system although the name is UTF-8. With a user name such as `Jörg` it
looks in the wrong folder. Rust finds the right one. (G5 A)

The porters also reported these. They are repeated in Rust and not confirmed yet:

- Sound: after `Play` following `Pause`, streamed waves stay marked as paused, never call `OnPlayOnce` and
  start without reverb. Reverb is not set up again after a change of the output device.
  `WaveLogic::TimeToPosition` ignores the number of channels. Sounds from memory share the empty name in
  the cache of samples. `SoundSystemOAL::Commit` goes through a list that callbacks may change.
- Light: the colours of the moon and its halo are swapped close to moonset. `Light::Visible` subtracts the
  position of the lamp twice. The flare of a reflector is divided by the distance twice.
- Polygons: `Interpolate` for a `Shape` adds the number of the selection instead of the vertex.
  `VertexTable::ScanBSphere` measures from the old centre. `toIntFloor` and `toIntCeil` are off by one for
  odd whole numbers.
- Fonts: names longer than 31 bytes are copied past the end of their array (`Font.cpp`). 3D text reads past
  the font for characters it does not have.
- Textures: data that is too short is read past its end (`Pactext.cpp`), and sizes from the file can be larger
  than the memory for them. `AnimatedName` crashes for a name without a folder. `JpgImport` ignores the row
  length. In `PoseidonGL33`: rows aligned to 8 bytes go into a buffer without room for that
  (`TextureGL33_Loading.cpp`), `GetPixel` of a DXT5 texture uses a row length that was never set
  (`TextureGL33_Init.cpp`), and a texture that is loaded again keeps its old sizes (`TextureBankGL33_Cache.cpp`).
  To be looked at with G5.
