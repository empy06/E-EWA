"""Builds models in Blender, exports them and checks the files.

Needs Blender's Python: `python test_export_p3d.py [folder to keep the files in]` with the `bpy`
package, or `blender --background --python test_export_p3d.py`.
"""

import math
import struct
import sys
import tempfile
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "apps/tools/BlenderAddon"))

import io_export_p3d
from io_export_p3d import mlod, paa


def read(path):
    """The levels of an MLOD file by resolution: points, normals, faces, selections, properties, masses."""
    data = Path(path).read_bytes()
    at = 0

    def take(form):
        nonlocal at
        values = struct.unpack_from("<" + form, data, at)
        at += struct.calcsize("<" + form)
        return values

    def text(raw):
        return raw.split(b"\0")[0].decode()

    magic, version, count = take("4sii")
    assert (magic, version) == (b"MLOD", 0x101)
    levels = {}
    for _ in range(count):
        magic, head, _, n_points, n_normals, n_faces, _ = take("4s6i")
        assert (magic, head) == (b"SP3X", 28)
        level = {"points": [take("3fi")[:3] for _ in range(n_points)]}
        level["normals"] = [take("3f") for _ in range(n_normals)]
        level["faces"] = []
        for _ in range(n_faces):
            texture, corners = take("32si")
            values = [take("2i2f") for _ in range(4)][:corners]
            take("i")
            level["faces"].append((text(texture), values))
        assert take("4s") == (b"TAGG",)
        level.update(selections={}, properties={}, masses=[])
        while True:
            name, size = take("64si")
            name, tag = text(name), take(f"{size}s")[0]
            if name == "#EndOfFile#":
                break
            if name == "#Mass#":
                level["masses"] = struct.unpack(f"<{n_points}f", tag)
            elif name == "#Property#":
                level["properties"][text(tag[:64])] = text(tag[64:])
            else:
                assert size == n_points + n_faces
                points = {i: (256 - b) / 255 for i, b in enumerate(tag[:n_points]) if b}
                level["selections"][name] = points, {i for i, b in enumerate(tag[n_points:]) if b}
        (resolution,) = take("f")
        levels[float(f"{resolution:.4g}")] = level  # undo the rounding to 32 bits
    assert at == len(data)
    return levels


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def add(name, mesh_operator=None, material=None, **options):
    if mesh_operator is None:
        bpy.ops.object.empty_add(**options)
    else:
        mesh_operator(**options)
    obj = bpy.context.object
    obj.name = name
    if material:
        obj.data.materials.append(material)
    return obj


def picture(name, side=64, alpha=None):
    image = bpy.data.images.new(name, side, side, alpha=alpha is not None)
    pixels = np.ones((side, side, 4), dtype=np.float32)
    pixels[: side // 2, :, :3] = (1.0, 0.0, 0.0)  # Blender's lower half is red
    pixels[side // 2 :, :, :3] = (0.0, 0.0, 1.0)
    if alpha is not None:
        pixels[..., 3] = alpha
    image.pixels.foreach_set(pixels.ravel())
    material = bpy.data.materials.new(name + "_material")
    material.use_nodes = True
    node = material.node_tree.nodes.new("ShaderNodeTexImage")
    node.image = image
    shader = next(n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    material.node_tree.links.new(node.outputs["Color"], shader.inputs["Base Color"])
    return material


def export(target, name, **options):
    path = str(Path(target) / f"{name}.p3d")
    assert bpy.ops.export_scene.poseidon_p3d(filepath=path, **options) == {"FINISHED"}
    return read(path)


def refuse(folder, words):
    try:
        bpy.ops.export_scene.poseidon_p3d(filepath=str(Path(folder) / "refused.p3d"))
    except RuntimeError as error:
        assert words in str(error), error
    else:
        raise AssertionError(f"exported, but should have said: {words}")
    assert not (Path(folder) / "refused.p3d").exists()


def close(a, b, tolerance=1e-3):
    return all(abs(x - y) <= tolerance for x, y in zip(a, b, strict=True))


def corner_mean(level, selection):
    """What the engine takes as the centre: the average of the vertices, not of the points."""
    points, _ = level["selections"][selection]
    corners = {(p, n, round(u, 3), round(v, 3)) for _, face in level["faces"] for p, n, u, v in face if p in points}
    used = {corner[0] for corner in corners}
    where = [level["points"][corner[0]] for corner in corners] + [level["points"][p] for p in points if p not in used]
    return np.mean(where, axis=0)


def jeep():
    reset()
    paint, glass = picture("Jeep Body.png"), picture("glass.png", 32, alpha=0.5)
    add("body", bpy.ops.mesh.primitive_cube_add, paint, size=1, location=(0, 0.2, 1), scale=(1.6, 3.6, 0.7))
    add("lod2_body", bpy.ops.mesh.primitive_cube_add, paint, size=1, location=(0, 0.2, 1), scale=(1.6, 3.6, 0.7))
    add(
        "windscreen_l",
        bpy.ops.mesh.primitive_plane_add,
        glass,
        size=0.6,
        location=(-0.4, 0.8, 1.6),
        rotation=(-1.2, 0, 0),
    )
    wheel = {"radius": 0.4, "depth": 0.2, "rotation": (0, math.pi / 2, 0), "vertices": 12}
    for name, x, y in (("fl", -0.8, 1.4), ("fr", 0.8, 1.4), ("rl", -0.8, -1.2), ("rr", 0.8, -1.2)):
        add(f"wheel_{name}", bpy.ops.mesh.primitive_cylinder_add, location=(x, y, 0.4), **wheel)
    add(
        "steering_wheel",
        bpy.ops.mesh.primitive_torus_add,
        major_radius=0.18,
        minor_radius=0.02,
        major_segments=12,
        minor_segments=4,
        location=(-0.4, 0.5, 1.4),
        rotation=(1.0, 0, 0),
    )
    add("mem_steering_start", location=(-0.4, 0.8, 1.2))
    add("mem_steering_end", location=(-0.4, 0.5, 1.4))
    add("mem_driver_door", location=(-1.6, 0, 0))
    add("mem_passenger_door", location=(1.6, 0, 0))
    add("mem_passenger_door", location=(1.6, -1, 0))
    add("mem_exhaust_start", location=(0.5, -1.5, 0.4))
    add("mem_exhaust_end", location=(0.5, -1.8, 0.4))
    add("seat_driver", location=(-0.4, 0, 1.1))
    add("seat_passenger_1", location=(0.4, 0, 1.1))
    add("seat_passenger_2", location=(0.4, -1, 1.1), rotation=(0, 0, math.pi / 2))
    add("col_body", bpy.ops.mesh.primitive_cube_add, size=1, location=(0, 0.2, 1), scale=(1.6, 3.6, 0.7))
    add("col_seats", bpy.ops.mesh.primitive_cube_add, size=1, location=(0, -0.4, 1.5), scale=(1.4, 1, 0.3))


def test_jeep(folder):
    jeep()
    levels = export(folder, "jeep", folder="jeep", mass=1200)
    visible = [r for r in levels if r < 900]
    assert len(visible) == 2 and visible == sorted(visible), levels.keys()
    level = levels[visible[0]]
    assert {face[0] for face in level["faces"]} == {"jeep\\jeep_body.pac", "jeep\\glass.paa", ""}

    # Forward in Blender (+Y) is forward in the engine (+Z), and left stays left.
    assert close(corner_mean(level, "levy predni"), (-0.8, 0.4, 1.4))
    assert close(corner_mean(level, "pravy zadni"), (0.8, 0.4, -1.2))

    contact = levels[mlod.LAND_CONTACT]
    points, _ = contact["selections"]["pravy predni"]
    assert close(contact["points"][min(points)], (0.8, 0.0, 1.4))

    memory = levels[mlod.MEMORY]
    assert len(memory["selections"]["pos cargo"][0]) == 2
    assert {"osaVolantZac", "osaVolantKon"} <= levels[mlod.VIEW_PILOT]["selections"].keys()

    geometry = levels[mlod.GEOMETRY]
    assert abs(sum(geometry["masses"]) - 1200) < 0.1
    assert geometry["selections"].keys() == {"Component01", "Component02"}
    assert all(len(faces) == 6 for _, faces in geometry["selections"].values())

    seat = level["selections"]["proxy:cargo.02"]
    a, b, c = (np.array(level["points"][i]) for i in sorted(seat[0]))
    assert close(a, (0.4, 1.1, -1)) and close((b - a) / 0.1, (-1, 0, 0)) and close((c - a) / 0.2, (0, 1, 0))
    assert len(seat[1]) == 1


def test_faces_and_normals(folder):
    """Winding stays as in Blender; normals are stored pointing inwards. Mirroring keeps both."""
    for scale in ((1, 1, 1), (-1, 1, 1)):
        reset()
        add("box", bpy.ops.mesh.primitive_cube_add, size=2).scale = scale
        add("col_box", bpy.ops.mesh.primitive_cube_add, size=2).scale = scale
        levels = export(folder, "box")
        for level in levels.values():
            assert len(level["points"]) == 8 and len(level["faces"]) == 6
            for _, corners in level["faces"]:
                points = [Vector(level["points"][corner[0]]) for corner in corners]
                centre = sum(points, Vector()) / 4
                # Swapping two axes turns Blender's counter-clockwise into clockwise.
                assert (points[1] - points[0]).cross(points[2] - points[1]).dot(centre) < 0
        level = min(levels.items())[1]
        for _, corners in level["faces"]:
            centre = sum((Vector(level["points"][c[0]]) for c in corners), Vector()) / 4
            for corner in corners:
                assert close(level["normals"][corner[1]], -centre)


def test_shapes(folder):
    """Faces with many corners and bent quads are split; hollow collision shapes are filled."""
    reset()
    add("disc", bpy.ops.mesh.primitive_circle_add, vertices=12, fill_type="NGON")
    bent = add("quad", bpy.ops.mesh.primitive_plane_add)
    bent.data.vertices[0].co.z = 1.0
    add("col_ring", bpy.ops.mesh.primitive_torus_add, major_segments=8, minor_segments=4)
    levels = export(folder, "shapes")
    level = min(levels.items())[1]
    assert sorted(len(corners) for _, corners in level["faces"]) == [3] * 12
    assert levels[mlod.GEOMETRY]["selections"].keys() == {"Component01"}


def test_textures(folder):
    reset()
    for name, material in (
        ("floor", picture("Red Below.png")),
        ("fence", picture("fence.png", alpha=np.tile([0.0, 1.0], (64, 32)))),
        ("window", picture("window.png", alpha=np.linspace(0, 1, 64, dtype=np.float32)[None, :])),
    ):
        add(name, bpy.ops.mesh.primitive_plane_add, material)
    plain = bpy.data.materials.new("Olive")
    plain.use_nodes = True
    add("plain", bpy.ops.mesh.primitive_plane_add, plain)
    levels = export(folder, "textures", folder="props")
    level = min(levels.items())[1]
    assert {face[0] for face in level["faces"]} == {
        "props\\red_below.pac", "props\\fence.paa", "props\\window.paa", "props\\olive.pac",
    }  # fmt: skip
    # The lower edge of the plane shows the red half, which is at v = 1 for the engine.
    corner = level["faces"][0][1][0]
    assert close(level["points"][corner[0]], (-1, 0, -1)) and close(corner[2:], (0, 1))
    assert flags(folder, "red_below.pac") is None
    assert flags(folder, "fence.paa") == paa.FLAG_TRANSPARENT
    assert flags(folder, "window.paa") == paa.FLAG_ALPHA


def flags(folder, name):
    data = (Path(folder) / name).read_bytes()
    at = data.find(b"GGATGALF")
    return struct.unpack_from("<i", data, at + 12)[0] if at >= 0 else None


def test_messages(folder):
    reset()
    refuse(folder, "nothing to export")
    add("sign", bpy.ops.mesh.primitive_plane_add, picture("odd.png", 100))
    refuse(folder, "powers of two")
    reset()
    add("sign", bpy.ops.mesh.primitive_plane_add, picture("a_very_long_name_for_a_texture.png"))
    refuse(folder, "31 is the limit")
    jeep()
    for obj in bpy.data.objects:
        obj.matrix_world = Matrix.Rotation(math.pi, 4, "Z") @ obj.matrix_world
    refuse(folder, "face +Y")
    jeep()
    bpy.data.objects.remove(bpy.data.objects["wheel_rl"])
    refuse(folder, "wheel_rl")
    reset()
    add("sign", bpy.ops.mesh.primitive_plane_add)
    add("col_sign", bpy.ops.mesh.primitive_plane_add)
    refuse(folder, "flat")


def test_rifle_and_weights(folder):
    reset()
    body = add("body", bpy.ops.mesh.primitive_cube_add, size=0.1)
    group = body.vertex_groups.new(name="bolt")
    group.add([0, 1, 2, 3], 0.5, "REPLACE")
    add("muzzle_flash", bpy.ops.mesh.primitive_plane_add, size=0.1, location=(0, 0.6, 0))
    add("mem_muzzle", location=(0, 0.5, 0))
    levels = export(folder, "rifle")
    level = min(levels.items())[1]
    assert level["properties"] == {"autocenter": "0"}
    points, faces = level["selections"]["bolt"]
    assert close(points.values(), [0.5] * 4, 0.003) and len(faces) == 1
    assert len(level["selections"]["zasleh"][1]) == 1
    assert close(levels[mlod.MEMORY]["points"][0], (0, 0, 0.5))


if __name__ == "__main__":
    io_export_p3d.register()
    arguments = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else sys.argv[1:]
    with tempfile.TemporaryDirectory() as temporary:
        target = arguments[0] if arguments else temporary
        for name, test in list(globals().items()):
            if name.startswith("test_"):
                test(target)
                print("ok", name)
