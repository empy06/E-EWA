import os

import bpy
from bpy.props import EnumProperty, FloatProperty, StringProperty
from bpy_extras.io_utils import ExportHelper

from . import mlod, scene


class EXPORT_OT_poseidon_p3d(bpy.types.Operator, ExportHelper):
    """Save the scene as a model for the game, with its textures next to it"""

    bl_idname = "export_scene.poseidon_p3d"
    bl_label = "Export P3D"
    bl_options = {"PRESET"}

    filename_ext = ".p3d"
    filter_glob: StringProperty(default="*.p3d", options={"HIDDEN"})

    kind: EnumProperty(
        name="Kind",
        items=[
            ("AUTO", "From the names", "Work it out from the names of the objects"),
            ("PROP", "Prop", "Anything that stands around"),
            ("BUILDING", "Building", "Can be destroyed and is drawn on the map"),
            ("VEHICLE", "Vehicle", "Has four wheels"),
            ("RIFLE", "Rifle", "Carried by a soldier"),
            ("SOLDIER", "Soldier", "A person, not animated yet"),
        ],
    )
    folder: StringProperty(
        name="Game folder",
        description="Folder of the game data that will hold the textures, such as jeep. Empty for the main folder",
    )
    mass: FloatProperty(name="Weight (kg)", description="0 takes a usual weight for this kind", min=0.0)

    def execute(self, context):
        warnings = []
        textures = scene.Textures(self.folder, warnings)
        # Collision shapes are often switched off in the viewport, so the camera icon decides.
        objects = [obj for obj in context.view_layer.objects if not obj.hide_render]
        try:
            levels, kind = scene.build(
                objects, context.evaluated_depsgraph_get(), textures, warnings, self.kind, self.mass
            )
            model = mlod.write(levels)
        except mlod.ModelError as error:
            self.report({"ERROR"}, str(error))
            return {"CANCELLED"}

        folder = os.path.dirname(self.filepath)
        for path, data in [(self.filepath, model)] + [(os.path.join(folder, n), d) for n, d in textures.files.items()]:
            with open(path, "wb") as file:
                file.write(data)
        for warning in warnings:
            self.report({"WARNING"}, warning)
        faces = len(levels[0].faces)
        self.report({"INFO"}, f"Saved as {kind.lower()}: {faces} faces, {len(textures.files)} textures")
        return {"FINISHED"}


def _menu(self, _context):
    self.layout.operator(EXPORT_OT_poseidon_p3d.bl_idname, text="Poseidon P3D (.p3d)")


def register():
    bpy.utils.register_class(EXPORT_OT_poseidon_p3d)
    bpy.types.TOPBAR_MT_file_export.append(_menu)


def unregister():
    bpy.types.TOPBAR_MT_file_export.remove(_menu)
    bpy.utils.unregister_class(EXPORT_OT_poseidon_p3d)
