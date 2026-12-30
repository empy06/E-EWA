# Poseidon P3D exporter for Blender

Saves a Blender scene as a model for the engine (editable MLOD form), with its textures. Written in
plain Python, so it works on every system with Blender 4.2 or later. [MODEL_BRIEF.md](../MODEL_BRIEF.md)
says how to prepare a model and what to call its parts.

## Install

Blender: **Edit > Preferences > Add-ons**, the arrow at the top right, **Install from Disk**, then
choose `io_export_p3d.zip`. To make the zip, run this in `apps/tools/BlenderAddon`:

```
python -m zipfile -c io_export_p3d.zip io_export_p3d/
```

## Use

**File > Export > Poseidon P3D (.p3d)**. All objects are exported, except those with rendering
switched off (the camera icon in the outliner). Options:

| Option | Meaning |
|---|---|
| Kind | Normally worked out from the names. Choose **Building** yourself |
| Game folder | Folder of the game data that will hold the textures. It becomes part of their names in the model |
| Weight | In kilograms. 0 takes a usual weight |

Textures are written next to the model: `.pac` without transparency, `.paa` with. A material without a
picture becomes a small texture in its plain colour.

## What the game's config must say

- `reversed = 0` for vehicles and soldiers. The original models face backwards, and without this
  the engine turns ours around.
- `simulation = "proxycrew"` classes named `ProxyDriver` and `ProxyCargo` for the seats.
- For rifles: `muzzlePos = "usti hlavne"`, `muzzleEnd = "konec hlavne"`,
  `cartridgePos = "nabojnicestart"`, `cartridgeVel = "nabojniceend"`.
- In `CfgModels`, the sections that are switched on and off, such as `zasleh` and `brzdove svetlo`.

Not done yet: bones and animations, walkable floors inside buildings, paths for computer players, and
separate shapes for bullets and sight (the engine uses the collision shape).

## Test

`python tests/BlenderAddon/test_export_p3d.py` with the `bpy` package, or
`blender --background --python tests/BlenderAddon/test_export_p3d.py`. The jeep it makes is also
`tests/fixtures/mlod/exported_jeep.p3d`, which the engine's own loader reads in
`test_exported_model.cpp`.
