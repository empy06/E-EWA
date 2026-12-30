"""Turns the objects of a Blender scene into the levels of a model. The names are explained in
MODEL_BRIEF.md; the engine's own names for the parts are Czech and fixed in its code."""

import math
import re

import bmesh
import numpy as np
from mathutils import Vector

from . import mlod, paa
from .mlod import Face, Level, ModelError

WHEELS = {
    "wheel_fl": "levy predni",
    "wheel_fr": "pravy predni",
    "wheel_rl": "levy zadni",
    "wheel_rr": "pravy zadni",
}
PARTS = WHEELS | {
    "steering_wheel": "volant",
    "windscreen_l": "sklo predni L",
    "windscreen_r": "sklo predni P",
    "brake_lights": "brzdove svetlo",
    "muzzle_flash": "zasleh",
    "head": "hlava",
}
POINTS = {
    "steering_start": "osaVolantZac",
    "steering_end": "osaVolantKon",
    "driver_door": "pos driver",
    "passenger_door": "pos cargo",
    "exhaust_start": "vyfuk start",
    "exhaust_end": "vyfuk konec",
    "muzzle": "usti hlavne",
    "barrel_start": "konec hlavne",
    "eye": "pilot",
    "case_out": "nabojnicestart",
    "case_end": "nabojniceend",
}
STEERING_AXIS = ("osaVolantZac", "osaVolantKon")

# When a level takes over, as a share of the model's size. The engine compares it with about a
# hundredth of the distance in metres, so a jeep of 5 m changes at 50 m and 150 m.
LEVEL_SHARES = {1: 0.0, 2: 0.1, 3: 0.3}

DEFAULT_MASS = {"PROP": 500.0, "BUILDING": 100000.0, "VEHICLE": 1500.0, "RIFLE": 4.0, "SOLDIER": 80.0}
CONVEX_TOLERANCE = 0.005


def engine_axes(v):
    """Blender's right, forward, up as the engine's right, up, forward."""
    return (v[0], v[2], v[1])


def split_name(name):
    """`lod2_Wheel_FL.001` as (2, "wheel_fl")."""
    name = re.sub(r"\.\d+$", "", name).lower()
    match = re.match(r"lod([1-9])_(.+)", name)
    return (int(match[1]), match[2]) if match else (1, name)


def guess_kind(names):
    if any(name.startswith("wheel_") for name in names):
        return "VEHICLE"
    if "muzzle_flash" in names or "mem_muzzle" in names:
        return "RIFLE"
    if "head" in names:
        return "SOLDIER"
    return "PROP"


class Textures:
    """Turns materials into texture paths and collects the files to write."""

    def __init__(self, folder, warnings):
        folder = folder.strip().strip("\\/").replace("/", "\\").lower()
        self.prefix = folder + "\\" if folder else ""
        self.warnings = warnings
        self.files = {}  # file name -> bytes
        self._paths = {}  # source -> path
        self._sources = {}  # stem -> source

    def path(self, material):
        if material is None:
            return ""
        image, colour = _base_colour(material)
        source = image if image is not None else material
        if source not in self._paths:
            self._paths[source] = self._add(source, image, colour)
        return self._paths[source]

    def _add(self, source, image, colour):
        name = source.name
        if image is not None:
            name = re.split(r"[\\/]", image.filepath)[-1] or name
        stem = re.sub(r"\.(png|jpe?g|tga|bmp|tiff?|webp)(\.\d+)?$", "", name, flags=re.IGNORECASE)
        stem = re.sub(r"[^a-z0-9_-]", "_", stem.lower())
        if self._sources.setdefault(stem, source) != source:
            raise ModelError(f'Two different textures are both called "{stem}". Rename one of them')

        pixels = _solid(colour) if image is None else _pixels(image)
        # The engine sorts everything that uses a .paa from back to front, so only textures
        # with transparency get that name.
        file = stem + (".pac" if (pixels[..., 3] == 255).all() else ".paa")
        path = self.prefix + file
        if len(path) > mlod.MAX_TEXTURE_NAME:
            raise ModelError(
                f'The texture path "{path}" has {len(path)} characters, but {mlod.MAX_TEXTURE_NAME} is the limit. '
                "Shorten the file name or the game folder"
            )
        self.files[file] = paa.write(pixels)
        return path


def _base_colour(material):
    """The image behind a material's colour, or None, and its plain colour."""
    nodes = material.node_tree.nodes if material.node_tree else []
    for shader in nodes:
        if shader.type == "BSDF_PRINCIPLED":
            socket = shader.inputs["Base Color"]
            pending, seen = [link.from_node for link in socket.links], set()
            while pending:
                node = pending.pop()
                if node.type == "TEX_IMAGE" and node.image:
                    return node.image, None
                if node not in seen:
                    seen.add(node)
                    pending += [link.from_node for i in node.inputs for link in i.links]
            return None, (*socket.default_value[:3], shader.inputs["Alpha"].default_value)
    images = [node.image for node in nodes if node.type == "TEX_IMAGE" and node.image]
    return (images[0] if images else None), tuple(material.diffuse_color)


def _to_srgb(linear):
    linear = np.clip(linear, 0, 1)
    return np.where(linear <= 0.0031308, linear * 12.92, 1.055 * linear ** (1 / 2.4) - 0.055)


def _solid(colour):
    colour = np.array(colour, dtype=np.float32)
    colour[:3] = _to_srgb(colour[:3])
    return np.tile((np.clip(colour, 0, 1) * 255 + 0.5).astype(np.uint8), (8, 8, 1))


def _pixels(image):
    width, height = image.size
    if not width or not height:
        raise ModelError(f'Blender cannot find the picture for "{image.name}"')
    for side in (width, height):
        if side & (side - 1) or not 8 <= side <= 4096:
            raise ModelError(
                f'The picture "{image.name}" is {width} x {height}. Sides must be powers of two, such as 512 or 1024'
            )
    pixels = np.empty(width * height * 4, dtype=np.float32)
    image.pixels.foreach_get(pixels)
    pixels = pixels.reshape(height, width, 4)[::-1]
    if image.is_float:
        pixels = np.concatenate([_to_srgb(pixels[..., :3]), pixels[..., 3:]], axis=2)
    return (np.clip(pixels, 0, 1) * 255 + 0.5).astype(np.uint8)


def _polygons(mesh):
    """Lists of loop indices with 3 or 4 corners. Quads that are not flat and convex are split."""
    triangles = {}
    for triangle in mesh.loop_triangles:
        triangles.setdefault(triangle.polygon_index, []).append(list(triangle.loops))
    for polygon in mesh.polygons:
        loops = list(polygon.loop_indices)
        if len(loops) == 4:
            a, b, c, d = (mesh.vertices[mesh.loops[i].vertex_index].co for i in loops)
            corners = [(b - a).cross(d - a), (c - b).cross(a - b), (d - c).cross(b - c), (a - d).cross(c - d)]
            size = max(corner.length for corner in corners)
            if all(
                corner.dot(polygon.normal) > 0.98 * corner.length and corner.length > 0.01 * size for corner in corners
            ):
                yield polygon, loops
                continue
        for triangle in triangles.get(polygon.index, []):
            yield polygon, triangle


def _add_mesh(level, obj, depsgraph, textures, part):
    evaluated = obj.evaluated_get(depsgraph)
    mesh = evaluated.to_mesh()
    try:
        if not mesh.polygons:
            return
        mesh.calc_loop_triangles()
        matrix = obj.matrix_world
        to_normal = matrix.to_3x3().inverted_safe().transposed()
        mirrored = matrix.determinant() < 0

        first_point, first_face = len(level.points), len(level.faces)
        for vertex in mesh.vertices:
            level.add_point(engine_axes(matrix @ vertex.co))

        uv_layer = next((layer for layer in mesh.uv_layers if layer.active_render), None)
        paths = [textures.path(slot.material) for slot in obj.material_slots] or [""]
        normals = {}
        for polygon, loops in _polygons(mesh):
            if mirrored:
                loops = loops[::-1]
            points, face_normals, uvs = [], [], []
            for i in loops:
                points.append(first_point + mesh.loops[i].vertex_index)
                normal = (to_normal @ mesh.corner_normals[i].vector).normalized()
                # Models store normals that point inwards.
                key = tuple(round(-c, 4) + 0.0 for c in engine_axes(normal))
                if key not in normals:
                    normals[key] = len(level.normals)
                    level.normals.append(key)
                face_normals.append(normals[key])
                u, v = uv_layer.uv[i].vector if uv_layer else (0.0, 1.0)
                uvs.append((u, 1.0 - v))
            texture = paths[min(polygon.material_index, len(paths) - 1)]
            level.faces.append(Face(points, face_normals, uvs, texture))

        if part:
            selection = level.selection(part)
            selection.points.update(dict.fromkeys(range(first_point, len(level.points)), 1.0))
            selection.faces.update(range(first_face, len(level.faces)))
        for vertex in mesh.vertices:
            for group in vertex.groups:
                if group.weight > 0 and group.group < len(obj.vertex_groups):
                    name = obj.vertex_groups[group.group].name
                    level.selection(name).points[first_point + vertex.index] = min(group.weight, 1.0)
        for group in obj.vertex_groups:
            if group.name in level.selections:
                selection = level.selections[group.name]
                for i in range(first_face, len(level.faces)):
                    if all(p in selection.points for p in level.faces[i].points):
                        selection.faces.add(i)
        return range(first_point, len(level.points))
    finally:
        evaluated.to_mesh_clear()


def _balance(level, points, hub):
    """Adds loose points so that the average of the part's vertices is the hub.

    The engine turns a wheel around that average, and a tyre whose seams all lie on one side
    would wobble."""
    points = set(points)
    corners = {
        (p, n, round(u, 3), round(v, 3))
        for face in level.faces
        if face.points[0] in points
        for p, n, (u, v) in zip(face.points, face.normals, face.uvs)
    }
    if not corners:
        return []
    hub = np.array(hub)
    positions = np.array([level.points[corner[0]] for corner in corners])
    missing = -(positions - hub).sum(axis=0)
    size = np.linalg.norm(missing)
    if size < 1e-4 * len(corners):
        return []
    radius = np.linalg.norm(positions - hub, axis=1).max() * 0.5
    count = math.ceil(size / radius)
    return [level.add_point(hub + missing / count) for _ in range(count)]


def _add_proxy(level, obj, name):
    """The engine finds the origin at the corner between the two short sides, the direction
    along the shortest and up along the other."""
    matrix = obj.matrix_world.normalized()
    origin = matrix.translation
    selection = f"proxy:{name}"
    points = [
        level.add_point(engine_axes(p), selection)
        for p in (origin, origin + matrix.col[1].to_3d() * 0.1, origin + matrix.col[2].to_3d() * 0.2)
    ]
    level.hidden.update(points)
    level.normals.append((0.0, 1.0, 0.0))
    level.faces.append(Face(points, [len(level.normals) - 1] * 3, [(0.0, 0.0)] * 3))
    level.selection(selection).faces.add(len(level.faces) - 1)


def _pieces(obj, depsgraph, warnings):
    """The separate pieces of a collision object as convex meshes: (vertices, faces, volume)."""
    evaluated = obj.evaluated_get(depsgraph)
    whole = bmesh.new()
    whole.from_mesh(evaluated.to_mesh())
    evaluated.to_mesh_clear()
    whole.transform(obj.matrix_world)
    bmesh.ops.remove_doubles(whole, verts=whole.verts, dist=1e-4)

    pieces, left = [], set(whole.verts)
    while left:
        piece, pending = set(), [left.pop()]
        while pending:
            vertex = pending.pop()
            piece.add(vertex)
            for edge in vertex.link_edges:
                other = edge.other_vert(vertex)
                if other in left:
                    left.discard(other)
                    pending.append(other)
        pieces.append(sorted(piece, key=lambda v: v.index))

    result, bent = [], False
    for piece in pieces:
        hull = bmesh.new()
        for vertex in piece:
            hull.verts.new(vertex.co)
        made = bmesh.ops.convex_hull(hull, input=hull.verts) if len(piece) > 3 else {}
        unused = {
            v for v in made.get("geom_interior", []) + made.get("geom_unused", []) if isinstance(v, bmesh.types.BMVert)
        }
        bmesh.ops.delete(hull, geom=list(unused), context="VERTS")
        bmesh.ops.recalc_face_normals(hull, faces=hull.faces)
        volume = abs(hull.calc_volume())
        if len(hull.faces) < 4 or volume < 1e-6:
            hull.free()
            raise ModelError(f'The collision shape "{obj.name}" is flat. It has to be a closed body, such as a box')
        planes = [(face.calc_center_median(), face.normal.copy()) for face in hull.faces]
        for vertex in piece:
            depth = min((point - vertex.co).dot(normal) for point, normal in planes)
            bent = bent or depth > CONVEX_TOLERANCE
        bmesh.ops.dissolve_limit(hull, angle_limit=math.radians(0.5), verts=hull.verts, edges=hull.edges)
        hull.verts.index_update()
        faces = []
        for face in hull.faces:
            indices = [v.index for v in face.verts]
            if len(indices) == 4:
                faces.append(indices)
            else:
                faces += [[indices[0], indices[i], indices[i + 1]] for i in range(1, len(indices) - 1)]
        result.append(([v.co.copy() for v in hull.verts], faces, volume))
        hull.free()
    whole.free()
    if bent:
        warnings.append(
            f'The collision shape "{obj.name}" is not convex, so its hollows were filled. Use several shapes'
        )
    return result


def _geometry(objects, depsgraph, mass, warnings):
    pieces = [piece for obj in objects for piece in _pieces(obj, depsgraph, warnings)]
    if not pieces:
        return None
    total = sum(volume for _, _, volume in pieces)
    level = Level(mlod.GEOMETRY, normals=[(0.0, 1.0, 0.0)], masses=[])
    for number, (vertices, faces, volume) in enumerate(pieces, 1):
        name = f"Component{number:02}"
        first = len(level.points)
        for vertex in vertices:
            level.add_point(engine_axes(vertex), name)
            level.masses.append(mass * volume / total / len(vertices))
        for face in faces:
            level.selection(name).faces.add(len(level.faces))
            level.faces.append(Face([first + i for i in face], [0] * len(face), [(0.0, 0.0)] * len(face)))
    return level


def _bounds(objects):
    corners = [obj.matrix_world @ Vector(corner) for obj in objects for corner in obj.bound_box]
    return [Vector(map(pick, zip(*corners))) for pick in (min, max)]


def _check_wheels(wheels):
    missing = [name for name in WHEELS if name not in wheels]
    if missing:
        raise ModelError("These wheels are missing: " + ", ".join(missing))
    hub = {name: obj.matrix_world.translation for name, obj in wheels.items()}
    if hub["wheel_fl"].y <= hub["wheel_rl"].y or hub["wheel_fr"].y <= hub["wheel_rr"].y:
        raise ModelError("The front wheels are behind the rear wheels. The front of the model has to face +Y")
    if hub["wheel_fl"].x >= hub["wheel_fr"].x or hub["wheel_rl"].x >= hub["wheel_rr"].x:
        raise ModelError("The left and right wheels are swapped. Seen from the driver, _fl and _rl are on the left")
    for name, obj in wheels.items():
        low, high = _bounds([obj])
        offset = (low + high) / 2 - hub[name]
        if max(abs(offset.y), abs(offset.z)) > 0.05 * (high.z - low.z):
            raise ModelError(
                f'The origin of "{obj.name}" is not at its hub. Use Object > Set Origin > Origin to Geometry'
            )


def _vehicle_levels(parts):
    """Where the wheels touch the ground, and the points that take damage."""
    contact, hits = Level(mlod.LAND_CONTACT), Level(mlod.HITPOINTS)
    for name, engine_name in WHEELS.items():
        hub = parts[name].matrix_world.translation
        low, _ = _bounds([parts[name]])
        contact.add_point(engine_axes((hub.x, hub.y, low.z)), engine_name)
        hits.add_point(engine_axes(hub), engine_name + " tlumic")
    for name in ("windscreen_l", "windscreen_r"):
        if name in parts:
            low, high = _bounds([parts[name]])
            hits.add_point(engine_axes((low + high) / 2), PARTS[name])
    return contact, hits


def build(objects, depsgraph, textures, warnings, kind="AUTO", mass=0.0):
    """The levels of the model made of these objects, and what kind of model it is."""
    named = [(obj, *split_name(obj.name)) for obj in objects if obj.type in {"MESH", "EMPTY"}]
    if kind == "AUTO":
        kind = guess_kind({name for _, _, name in named})
    mass = mass or DEFAULT_MASS[kind]

    meshes, collision, points, seats = {}, [], [], []
    for obj, number, name in named:
        if name.startswith("mem_"):
            points.append((obj, name[4:]))
        elif obj.type == "EMPTY":
            if name.startswith("seat_"):
                seats.append((obj, name[5:]))
        elif name.startswith("col_"):
            collision.append(obj)
        elif number in LEVEL_SHARES:
            meshes.setdefault(number, []).append((obj, name))
        else:
            raise ModelError(f'"{obj.name}": the lowest detail is lod3_')
    if 1 not in meshes:
        raise ModelError("There is nothing to export: no visible part of the full-detail model was found")

    parts = {name: obj for obj, name in meshes[1]}
    if kind == "VEHICLE":
        _check_wheels({name: obj for name, obj in parts.items() if name in WHEELS})
    low, high = _bounds([obj for obj, _ in meshes[1]])
    size = (high - low).length

    memory = Level(mlod.MEMORY)
    for obj, name in points:
        memory.add_point(engine_axes(obj.matrix_world.translation), POINTS.get(name, name))
    axis = {
        name: memory.points[min(memory.selections[name].points)] for name in STEERING_AXIS if name in memory.selections
    }

    def visible(number, resolution):
        level = Level(resolution)
        for obj, name in meshes[number]:
            part = PARTS.get(name)
            added = _add_mesh(level, obj, depsgraph, textures, part)
            if added and name in WHEELS:
                hub = engine_axes(obj.matrix_world.translation)
                level.selection(part).points.update(dict.fromkeys(_balance(level, added, hub), 1.0))
        for obj, name in seats:
            who, _, place = name.partition("_")
            _add_proxy(level, obj, f"cargo.{int(place or 1):02}" if who == "passenger" else f"{who}.01")
        return level

    levels = [visible(number, max(LEVEL_SHARES[number] * size, 0.001)) for number in sorted(meshes)]
    if kind == "VEHICLE":
        cockpit = visible(1, mlod.VIEW_PILOT)
        for name, position in axis.items():
            cockpit.add_point(position, name)
        levels.append(cockpit)
        if len(axis) < 2 and "steering_wheel" in parts:
            warnings.append(
                "mem_steering_start or mem_steering_end is missing, so the steering wheel will not turn properly"
            )
        levels += _vehicle_levels(parts)

    geometry = _geometry(collision, depsgraph, mass, warnings)
    if geometry:
        levels.append(geometry)
    elif kind != "RIFLE":
        warnings.append("There is no collision shape (col_...), so everything passes through this model")
    if memory.points:
        levels.append(memory)

    # The engine asks the collision level first and then the finest one.
    properties = (geometry or levels[0]).properties
    if kind in {"RIFLE", "SOLDIER"}:
        properties["autocenter"] = "0"  # keep the origin where it was modelled
    elif kind == "BUILDING":
        properties.update({"class": "house", "map": "house", "dammage": "building"})
    elif kind == "PROP":
        properties["dammage"] = "no"
    return levels, kind
