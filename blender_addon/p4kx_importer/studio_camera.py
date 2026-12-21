# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Frame evaluated package geometry, including linked collection instances."""

from __future__ import annotations

import math

import bpy
from mathutils import Vector

from .package import PackageError

_MARGIN = 1.12
_MIN_SPAN = 0.01
_SHIP_VIEWS = {
    "SHIP": (0.85, 1.0, 0.5),
    "FRONT": (0.0, 1.0, 0.0),
    "SIDE": (1.0, 0.0, 0.0),
    "TOP": (0.0, 0.0, 1.0),
}
_PORTRAIT_VIEW = (0.18, 1.0, 0.04)


def _corners(context, part=None, portrait=False):
    graph = context.evaluated_depsgraph_get()
    for instance in graph.object_instances:
        obj = instance.object
        if obj.type != "MESH" or obj.hide_render or not obj.data.vertices:
            continue
        if instance.is_instance and instance.parent and instance.parent.hide_render:
            continue
        if part is not None:
            owner = instance.parent if instance.is_instance else obj
            if owner is None or owner.original != part:
                continue
        if portrait and not any(m and m.get("p4kx_shader") == "Eye" for m in obj.data.materials):
            continue
        for corner in obj.bound_box:
            point = instance.matrix_world @ Vector(corner)
            if all(math.isfinite(value) for value in point):
                yield point


def _bounds(context: bpy.types.Context, part=None, portrait=False) -> tuple[Vector, Vector]:
    low = [math.inf] * 3
    high = [-math.inf] * 3
    for point in _corners(context, part, portrait):
        for axis, value in enumerate(point):
            low[axis] = min(low[axis], value)
            high[axis] = max(high[axis], value)
    if not math.isfinite(low[0]):
        if portrait:
            raise PackageError("No visible eyes for a portrait. Use a textured character package with a head.")
        if part is not None:
            raise PackageError("Select a part visible in both the viewport and the render.")
        raise PackageError("No visible package geometry to frame.")
    return Vector(low), Vector(high)


def frame(context: bpy.types.Context, camera: bpy.types.Object, view: str) -> None:
    """Fit the active camera to visible geometry or to the character's eyes."""
    part = None
    if view == "PART":
        scene = context.scene
        objects = scene["p4kx_subject"].objects
        if scene.p4kx_part >= len(objects):
            raise PackageError("Select a part to frame.")
        part = objects[scene.p4kx_part]
    low, high = _bounds(context, part)
    target = (low + high) / 2
    extent = high - low
    span = max(_MIN_SPAN, *extent)
    if view == "HEAD":
        eye_low, eye_high = _bounds(context, portrait=True)
        target = (eye_low + eye_high) / 2
        target.z -= 0.035 * extent.z
    if part is not None:
        rotation = camera.rotation_euler.to_quaternion()
        direction = rotation @ Vector((0, 0, 1))
    else:
        direction = Vector(_SHIP_VIEWS.get(view, _PORTRAIT_VIEW)).normalized()
        rotation = (-direction).to_track_quat("-Z", "Y")
        camera.data.lens = 55 if view in _SHIP_VIEWS else 85
    camera.rotation_euler = rotation.to_euler()
    data = camera.data
    plane = data.view_frame(scene=context.scene)[0]
    scale_x = abs(plane.z / plane.x) * _MARGIN
    scale_y = abs(plane.z / plane.y) * _MARGIN
    distance = _MIN_SPAN
    inverse = rotation.inverted()
    if view == "HEAD":
        distance = max(0.18 * extent.z * scale_y, 0.10 * extent.z * scale_x)
    else:
        for point in _corners(context, part):
            x, y, z = inverse @ (point - target)
            distance = max(distance, z + max(abs(x) * scale_x, abs(y) * scale_y))
    camera.location = target + direction * distance
    data.clip_start = max(span * 0.0001, 0.0001)
    data.clip_end = distance + 2 * span


def show(context: bpy.types.Context, camera: bpy.types.Object) -> None:
    """Show the scene camera with its lights and world in the current window."""
    if bpy.app.background or context.screen is None:
        return
    for area in context.screen.areas:
        if area.type != "VIEW_3D":
            continue
        space = area.spaces.active
        space.camera = camera
        space.clip_start = camera.data.clip_start
        space.clip_end = camera.data.clip_end
        space.region_3d.view_perspective = "CAMERA"
        space.overlay.show_overlays = False
        space.shading.type = "MATERIAL"
        space.shading.use_scene_lights = True
        space.shading.use_scene_world = True
        area.tag_redraw()
