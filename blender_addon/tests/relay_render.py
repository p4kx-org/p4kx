# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Renders the synthetic relay fuse with an invariant camera and an opaque surface."""

from math import hypot
from pathlib import Path

import bpy
from bpy_extras.object_utils import world_to_camera_view
from mathutils import Vector

IMAGE_SIZE = 128
MINIMUM_COVERAGE = 100


def render_fuse(path: Path, target: Vector, expected_centre: Vector) -> tuple[set[int], float]:
    """Returns the saved silhouette and its pixel distance from the projected source centre."""
    scene = bpy.context.scene
    camera = bpy.data.objects.new("Relay verification camera", bpy.data.cameras.new("Camera"))
    scene.collection.objects.link(camera)
    scene.camera = camera
    direction = Vector((2, -3, 1)).normalized()
    camera.location = target + direction * 40
    camera.rotation_euler = (-direction).to_track_quat("-Z", "Y").to_euler()
    camera.data.type = "ORTHO"
    camera.data.ortho_scale = 24
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 4
    scene.cycles.use_denoising = False
    scene.cycles.seed = 0

    material = bpy.data.materials.new("Verification silhouette")
    material.use_nodes = True
    nodes = material.node_tree.nodes
    surface = nodes.new("ShaderNodeEmission")
    material.node_tree.links.new(surface.outputs[0], nodes.get("Material Output").inputs["Surface"])
    bpy.context.view_layer.material_override = material
    scene.render.film_transparent = True
    scene.render.resolution_x = scene.render.resolution_y = IMAGE_SIZE
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.image_settings.color_depth = "8"
    scene.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)

    image = bpy.data.images.load(str(path), check_existing=False)
    try:
        if tuple(image.size) != (IMAGE_SIZE, IMAGE_SIZE) or image.channels != 4:
            raise RuntimeError(f"{path.name}: unexpected render dimensions or channels")
        mask = {index for index, alpha in enumerate(image.pixels[:][3::4]) if alpha >= 0.5}
    finally:
        bpy.data.images.remove(image)
    if len(mask) < MINIMUM_COVERAGE:
        raise RuntimeError(f"{path.name}: insufficient rendered fuse coverage")
    if any(index % IMAGE_SIZE in (0, IMAGE_SIZE - 1) or index // IMAGE_SIZE in (0, IMAGE_SIZE - 1)
           for index in mask):
        raise RuntimeError(f"{path.name}: fuse silhouette touches the frame")
    projected = world_to_camera_view(scene, camera, expected_centre)
    count = len(mask)
    centre_x = sum(index % IMAGE_SIZE + 0.5 for index in mask) / count
    centre_y = sum(index // IMAGE_SIZE + 0.5 for index in mask) / count
    error = hypot(centre_x - projected.x * IMAGE_SIZE, centre_y - projected.y * IMAGE_SIZE)
    if error > 1.0:
        raise RuntimeError(f"{path.name}: silhouette centre differs from its source by {error:.2f} pixels")
    return mask, error
