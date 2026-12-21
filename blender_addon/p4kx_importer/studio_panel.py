# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Presentation controls in the 3D View sidebar."""

from __future__ import annotations

import bpy
from bpy.props import EnumProperty, IntProperty, StringProperty

from . import character_surface, studio, studio_camera, studio_clips
from .package import PackageError
from .studio_meter import P4KX_OT_meter


class P4KX_OT_frame(bpy.types.Operator):
    """Fit the camera to the visible package"""

    bl_idname = "p4kx.frame"
    bl_label = "Frame subject"
    bl_options = {"UNDO"}

    view: EnumProperty(items=[
        ("SHIP", "Ship", ""), ("FRONT", "Front", ""), ("SIDE", "Side", ""), ("TOP", "Top", ""),
        ("BODY", "Body", ""), ("HEAD", "Portrait", ""), ("PART", "Selected part", ""),
    ])

    @classmethod
    def poll(cls, context):
        return studio.active(context)

    def execute(self, context):
        camera = context.scene.camera
        try:
            if camera is None:
                raise PackageError("The scene has no camera.")
            studio_camera.frame(context, camera, self.view)
            studio_camera.show(context, camera)
        except PackageError as error:
            self.report({"WARNING"}, str(error))
            return {"CANCELLED"}
        return {"FINISHED"}


class P4KX_OT_pose(bpy.types.Operator):
    """Apply a clip to the package's rig and facial animation slots"""

    bl_idname = "p4kx.pose"
    bl_label = "Choose pose"
    bl_options = {"UNDO"}

    clip: StringProperty()

    @classmethod
    def poll(cls, context):
        return studio.active(context) and bool(context.scene.get("p4kx_character"))

    def execute(self, context):
        studio_clips.choose(context.scene, self.clip)
        return {"FINISHED"}


class P4KX_MT_clips(bpy.types.Menu):
    bl_idname = "P4KX_MT_clips"
    bl_label = "Pose and animation"

    def draw(self, context):
        self.layout.operator("p4kx.pose", text="Rest pose").clip = ""
        for name in studio_clips.names(context.scene["p4kx_subject"]):
            self.layout.operator("p4kx.pose", text=name, translate=False).clip = name


class P4KX_UL_parts(bpy.types.UIList):
    def filter_items(self, context, data, propname):
        objects = getattr(data, propname)
        if self.filter_name:
            flags = bpy.types.UI_UL_list.filter_items_by_name(
                self.filter_name, self.bitflag_filter_item, objects, "name"
            )
        else:
            flags = [self.bitflag_filter_item] * len(objects)
        for i, obj in enumerate(objects):
            if obj.type != "MESH" and not obj.instance_collection:
                flags[i] = 0
        return flags, []

    def draw_item(self, context, layout, data, item, icon, active_data, active_propname):
        layout.label(text=item.name, translate=False)
        layout.prop(item, "hide_viewport", text="", emboss=False)
        layout.prop(item, "hide_render", text="", emboss=False)


class P4KX_UL_shapes(bpy.types.UIList):
    def draw_item(self, context, layout, data, item, icon, active_data, active_propname, index):
        if index:
            layout.prop(item, "value", text=item.name, slider=True, translate=False)
        else:
            layout.label(text=item.name, translate=False)


def _surfaces(layout, obj):
    from .compiled.material import PARALLAX

    objects = obj.instance_collection.all_objects if obj.instance_collection else (obj,)
    seen = set()
    for mesh in objects:
        if mesh.type != "MESH":
            continue
        for material in mesh.data.materials:
            if not material or material in seen or not material.get("p4kx_shader_variant"):
                continue
            seen.add(material)
            if material.node_tree and (depth := material.node_tree.nodes.get(PARALLAX)):
                layout.prop(depth.outputs[0], "default_value", text=f"Parallax · {material.name}", translate=False)


def _part(layout, obj):
    if obj.type == "MESH" or obj.instance_collection:
        layout.operator("p4kx.frame", text="Frame selected part").view = "PART"
        _surfaces(layout, obj)
    if obj.type != "MESH":
        return
    for name, colour in character_surface.tints(obj):
        layout.prop(colour, "default_value", text=f"Tint · {name}", translate=False)
    if keys := obj.data.shape_keys:
        layout.label(text="Expressions")
        layout.template_list("P4KX_UL_shapes", "", keys, "key_blocks", obj, "active_shape_key_index")


def _lighting(layout, scene):
    box = layout.box()
    box.label(text="Lighting")
    for lamp in scene.collection.objects:
        role = lamp.get("p4kx_light")
        if lamp.type == "LIGHT" and role in (studio.SUN, studio.FILL, studio.RIM):
            row = box.row(align=True)
            row.prop(lamp.data, "energy", text=role.removeprefix("P4KX "))
            row.prop(lamp.data, "color", text="")
            if role == studio.SUN:
                box.prop(lamp, "rotation_euler", text="Direction")
    box.prop(scene.view_settings, "exposure")
    box.operator("p4kx.meter")
    if scene.world and scene.world.node_tree:
        nodes = scene.world.node_tree.nodes
        if sky := nodes.get(studio.ENVIRONMENT):
            box.label(text="Environment image")
            box.template_ID(sky, "image", open="image.open")
            if sky.image and (blend := nodes.get(studio.SKY_MIX)):
                box.prop(blend.inputs[0], "default_value", text="Environment mix", slider=True)
        if fill := nodes.get(studio.ILLUMINATION):
            box.prop(fill.inputs["Strength"], "default_value", text="Sky strength")
        if backdrop := nodes.get(studio.VISIBLE_SKY):
            box.prop(backdrop.inputs[1], "default_value", text="Backdrop")
            if sky and sky.image:
                box.prop(backdrop.inputs[0], "default_value", text="Visible sky", slider=True)
                if camera_sky := nodes.get(studio.BACKDROP):
                    box.prop(camera_sky.inputs["Strength"], "default_value", text="Backdrop strength")
    box.prop(scene.render, "film_transparent", text="Transparent film")


class P4KX_PT_studio(bpy.types.Panel):
    bl_label = "Presentation"
    bl_idname = "P4KX_PT_studio"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "P4KX"

    @classmethod
    def poll(cls, context):
        return studio.active(context)

    def draw(self, context):
        scene = context.scene
        root = scene["p4kx_subject"]
        layout = self.layout
        layout.label(text=root.name, translate=False)
        row = layout.row(align=True)
        if scene.get("p4kx_character"):
            row.operator("p4kx.frame", text="Full body").view = "BODY"
            row.operator("p4kx.frame", text="Portrait").view = "HEAD"
        else:
            row.operator("p4kx.frame", text="Frame ship").view = "SHIP"
            row = layout.row(align=True)
            for view in ("FRONT", "SIDE", "TOP"):
                row.operator("p4kx.frame", text=view.title()).view = view
        _lighting(layout, scene)
        layout.label(text="Parts")
        layout.template_list("P4KX_UL_parts", "", root, "objects", scene, "p4kx_part", rows=5)
        if scene.p4kx_part < len(root.objects):
            _part(layout, root.objects[scene.p4kx_part])
        if scene.get("p4kx_character") and studio_clips.names(root):
            row = layout.row(align=True)
            row.menu("P4KX_MT_clips")
            row.operator("screen.animation_play", text="", icon="PAUSE" if context.screen.is_animation_playing else "PLAY")
            layout.prop(scene, "frame_current", text="Frame")


_CLASSES = (P4KX_OT_frame, P4KX_OT_pose, P4KX_OT_meter, P4KX_MT_clips, P4KX_UL_parts, P4KX_UL_shapes, P4KX_PT_studio)


def register():
    """Register controls for presentation scenes."""
    bpy.types.Scene.p4kx_part = IntProperty(min=0)
    for cls in _CLASSES:
        bpy.utils.register_class(cls)


def unregister():
    """Remove presentation controls without deleting scene data."""
    for cls in reversed(_CLASSES):
        bpy.utils.unregister_class(cls)
    del bpy.types.Scene.p4kx_part
