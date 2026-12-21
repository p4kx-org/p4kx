# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Meter an isolated low-resolution camera render."""

from __future__ import annotations

from pathlib import Path
from tempfile import TemporaryDirectory

import bpy

from . import exposure, image_pixels, studio
from .package import PackageError

_METER_SIZE = 256


def measure(scene: bpy.types.Scene) -> float:
    """Return an absolute exposure without modifying the scene's render settings."""
    if scene.camera is None:
        raise PackageError("Select a camera before metering.")
    with TemporaryDirectory(prefix="p4kx-meter-") as directory:
        path = Path(directory) / "meter.exr"
        preview = scene.copy()
        try:
            render = preview.render
            render.engine = "CYCLES"
            preview.cycles.samples = 4
            preview.cycles.use_denoising = False
            render.use_compositing = False
            render.use_sequencer = False
            render.use_border = False
            render.use_multiview = False
            render.film_transparent = True
            scale = _METER_SIZE / max(render.resolution_x, render.resolution_y)
            render.resolution_x = round(render.resolution_x * scale)
            render.resolution_y = round(render.resolution_y * scale)
            render.resolution_percentage = 100
            render.image_settings.file_format = "OPEN_EXR"
            render.image_settings.color_mode = "RGBA"
            render.filepath = str(path)
            if "FINISHED" not in bpy.ops.render.render(scene=preview.name, write_still=True):
                raise PackageError("Exposure measurement cancelled.")
            image = bpy.data.images.load(str(path), check_existing=False)
            try:
                pixels = image_pixels.rgba_pixels(image)
                value = exposure.stops(pixels) if pixels else None
                if value is None:
                    raise PackageError("The camera sees no lit surface.")
                return value
            finally:
                bpy.data.images.remove(image)
        finally:
            bpy.data.scenes.remove(preview)


class P4KX_OT_meter(bpy.types.Operator):
    """Meter the subject with a small camera render, replacing the Render Result"""

    bl_idname = "p4kx.meter"
    bl_label = "Meter exposure"
    bl_options = {"UNDO"}

    @classmethod
    def poll(cls, context):
        return studio.active(context) and context.scene.camera is not None

    def execute(self, context):
        scene = context.scene
        try:
            scene.view_settings.exposure = measure(scene)
        except (OSError, RuntimeError, PackageError) as error:
            self.report({"WARNING"}, str(error))
            return {"CANCELLED"}
        return {"FINISHED"}
