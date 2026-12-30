"""Writer for editable models (MLOD 1.01). Knows nothing about Blender.

Coordinates here are the engine's: X right, Y up, Z forward. The loader is `Shape::LoadTagged` in
engine/Poseidon/Graphics/Rendering/Shape/ShapeSetup.cpp.
"""

import struct
from dataclasses import dataclass, field

# Resolutions of the special levels, from SpecLods.hpp.
VIEW_PILOT = 1100.0
GEOMETRY = 1e13
MEMORY = 1e15
LAND_CONTACT = 2e15
HITPOINTS = 5e15

POINT_HIDDEN = 0x1000000

# The engine numbers vertices with 16 bits, sign included.
MAX_VERTICES = 32767
MAX_TEXTURE_NAME = 31


class ModelError(Exception):
    """A problem the user has to solve."""


@dataclass
class Face:
    points: list  # indices into Level.points, counter-clockwise seen from outside in Blender
    normals: list  # indices into Level.normals
    uvs: list
    texture: str = ""


@dataclass
class Selection:
    points: dict = field(default_factory=dict)  # index -> weight above 0, up to 1
    faces: set = field(default_factory=set)


@dataclass
class Level:
    resolution: float
    points: list = field(default_factory=list)
    hidden: set = field(default_factory=set)
    normals: list = field(default_factory=list)
    faces: list = field(default_factory=list)
    selections: dict = field(default_factory=dict)
    properties: dict = field(default_factory=dict)
    masses: list = None

    def selection(self, name):
        return self.selections.setdefault(name, Selection())

    def add_point(self, position, *selections):
        self.points.append(tuple(position))
        for name in selections:
            self.selection(name).points[len(self.points) - 1] = 1.0
        return len(self.points) - 1

    def vertex_count(self):
        """At most this many vertices in the engine, which shares only corners that are alike."""
        corners = {
            (p, n, round(u, 3), round(v, 3))
            for face in self.faces
            for p, n, (u, v) in zip(face.points, face.normals, face.uvs)
        }
        used = {corner[0] for corner in corners}
        return len(corners) + len(self.points) - len(used)


def _text(value, width, what):
    try:
        data = value.encode("ascii")
    except UnicodeEncodeError:
        raise ModelError(f'{what} "{value}" may only contain plain letters, digits and signs') from None
    if len(data) >= width:
        raise ModelError(f'{what} "{value}" is too long: at most {width - 1} characters')
    return data.ljust(width, b"\0")


def _tag(name, data):
    return _text(name, 64, "Name") + struct.pack("<i", len(data)) + data


def _weight(weight):
    # The engine reads -byte as the weight, so 1 is full and 255 nearly nothing.
    return -max(1, min(255, round(weight * 255))) & 0xFF


def _level(level):
    out = [struct.pack("<4s6i", b"SP3X", 28, 0x100, len(level.points), len(level.normals), len(level.faces), 0)]
    for i, position in enumerate(level.points):
        out.append(struct.pack("<3fi", *position, POINT_HIDDEN if i in level.hidden else 0))
    out += [struct.pack("<3f", *normal) for normal in level.normals]
    for face in level.faces:
        out.append(_text(face.texture, MAX_TEXTURE_NAME + 1, "Texture path"))
        out.append(struct.pack("<i", len(face.points)))
        for point, normal, uv in zip(face.points, face.normals, face.uvs):
            out.append(struct.pack("<2i2f", point, normal, *uv))
        out.append(bytes(16) * (4 - len(face.points)) + bytes(4))

    out.append(b"TAGG")
    for name, selection in level.selections.items():
        points = bytearray(len(level.points))
        for i, weight in selection.points.items():
            points[i] = _weight(weight)
        out.append(_tag(name, bytes(points) + bytes(i in selection.faces for i in range(len(level.faces)))))
    if level.masses is not None:
        out.append(_tag("#Mass#", struct.pack(f"<{len(level.masses)}f", *level.masses)))
    for name, value in level.properties.items():
        out.append(_tag("#Property#", _text(name, 64, "Property") + _text(value, 64, "Property value")))
    out.append(_tag("#EndOfFile#", b""))
    out.append(struct.pack("<f", level.resolution))
    return b"".join(out)


def write(levels):
    """The file as bytes. Levels are stored from the finest to the special ones."""
    for level in levels:
        count = level.vertex_count()
        if count > MAX_VERTICES:
            raise ModelError(f"One detail level needs {count} vertices, but the engine takes {MAX_VERTICES}")
    levels = sorted(levels, key=lambda level: level.resolution)
    return struct.pack("<4sii", b"MLOD", 0x101, len(levels)) + b"".join(map(_level, levels))
