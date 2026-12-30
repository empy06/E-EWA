# Model brief

How to prepare models for the engine. The Blender exporter reads the names below, so spell them
exactly. Anything it does not know is exported as an ordinary visible part.

## Every model

- **Files:** a `.blend`, or a `.glb` that can be opened in Blender. One file per model.
- **Size:** real size, 1 unit = 1 metre. Apply scale and rotation before saving.
- **Direction:** in Blender, up is +Z and the front faces **+Y**. (In a `.glb` that is up +Y,
  front −Z.)
- **Origin:** on the ground, in the middle. For a rifle: at the grip.
- **Faces:** triangles and quads only, normals facing outwards.
- **Detail:** up to about 10,000 triangles for a soldier or jeep, 5,000 for a rifle, 3,000 for a
  building or prop. The hard limit is 32,000 vertices per detail level; sharp edges and UV seams
  count extra.
- **Parts:** keep moving parts as separate objects, named as below.

## Textures

- PNG, sides in powers of two: 256, 512, 1024 or 2048. They need not be square.
- Lower case names without spaces, at most 20 characters: `jeep_body.png`.
- **Only the colour image is used.** There are no normal, roughness or metal maps, so paint or bake
  such detail into the colour. Transparency goes in the alpha channel.
- As few textures per model as possible: one or two.

## Names for any model

| Name | What it is |
|---|---|
| `lod2_…`, `lod3_…` | The same part for medium and far distance, with about 1/3 and 1/10 of the triangles |
| `col_…` | Collision shape: invisible, closed and **convex**, like a stretched box. Use several for a hollow or bent shape |
| `mem_…` | An empty that marks a point. See below |

A house needs one `col_` box per wall, with gaps for the doors, or nobody can walk in.

## Jeep

| Object | What it is |
|---|---|
| `wheel_fl`, `wheel_fr`, `wheel_rl`, `wheel_rr` | Front left, front right, rear left, rear right. Origin at the hub |
| `steering_wheel` | Origin at its centre |
| `windscreen_l`, `windscreen_r` | Glass that can break |
| `brake_lights` | The lamps' surfaces only |

| Empty | What it marks |
|---|---|
| `mem_steering_start`, `mem_steering_end` | The steering column; the end is at the wheel's centre |
| `mem_driver_door`, `mem_passenger_door` | Where people stand to get in |
| `mem_exhaust_start`, `mem_exhaust_end` | The exhaust pipe; smoke leaves at the end |
| `seat_driver`, `seat_passenger_1`, `_2`, `_3` | Middle of each seat, facing the way the person looks |

Lower-detail wheels are `lod2_wheel_fl` and so on. "Left" is the driver's left when looking ahead.
Note the weight in kilograms.

## Rifle

| Name | What it is |
|---|---|
| `muzzle_flash` | Object: a small flash shape at the muzzle, shown only when firing |
| `mem_muzzle`, `mem_barrel_start` | Empties: front and rear end of the barrel |
| `mem_eye` | Empty: where the eye is when aiming |
| `mem_case_out`, `mem_case_end` | Empties: where empty cases come out, and a point in the direction they fly |

## Soldier

- About 1.8 m tall, feet on the ground, arms held slightly away from the body (A-pose).
- One closed body with extra edge loops at shoulders, elbows, hips and knees. Keep the head,
  helmet and backpack as separate objects named `head`, `helmet` and `backpack`.
- **Do not rig or animate yet.** The engine needs certain bones, and the list comes with the
  animation exporter.

## Origin of the assets

Keep a list of every file with its author, source and licence. Own work and CC0 are safest; CC-BY
needs a credit. Do not use anything marked non-commercial or editorial, or taken from another game.
