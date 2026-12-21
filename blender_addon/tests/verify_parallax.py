# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Run in factory-startup Blender with a package, an Illum material ID and an output folder."""

import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from p4kx_importer import package
from p4kx_importer.compiled.material import PARALLAX, apply
from p4kx_importer.materials import ImageCache


def frame(scene, path):
    scene.render.filepath = str(path)
    assert "FINISHED" in bpy.ops.render.render(write_still=True)
    image = bpy.data.images.load(str(path), check_existing=False)
    try:
        pixels = np.empty(image.size[0] * image.size[1] * 4, dtype=np.float32)
        image.pixels.foreach_get(pixels)
        assert np.isfinite(pixels).all()
        return pixels.reshape(-1, 4)[:, :3]
    finally:
        bpy.data.images.remove(image)


def verify(folder, identifier, output):
    source = package.load_package(folder)
    plan, binding = source.programs.bind(identifier)
    height = [s for s in plan.samples if "height" in s.op.texture.lower()]
    assert len({s.op.id for s in height}) > 1
    assert binding.values["PomDisplacement"] > 0
    assert bpy.app.background and not bpy.data.filepath
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    bpy.ops.mesh.primitive_plane_add(size=4)
    plane = bpy.context.object
    material = bpy.data.materials.new("Test surface")
    if material.node_tree is None:
        material.use_nodes = True
    assert apply(source, ImageCache(source), material, source.material_descriptions[identifier], None), source.warnings
    plane.data.materials.append(material)
    depth = material.node_tree.nodes[PARALLAX].outputs[0]
    assert depth.is_linked
    bpy.ops.object.camera_add(location=(0, -3, 1.5))
    scene.camera = camera = bpy.context.object
    camera.rotation_euler = (-Vector(camera.location)).to_track_quat("-Z", "Y").to_euler()
    bpy.ops.object.light_add(type="SUN", rotation=(0.6, 0.3, 0.0))
    bpy.context.object.data.energy = 4
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 4
    scene.cycles.use_denoising = False
    scene.cycles.seed = 7
    scene.render.resolution_x = 240
    scene.render.resolution_y = 140
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "OPEN_EXR"
    full = frame(scene, output / "depth.exr")
    depth.default_value = 0
    flat = frame(scene, output / "flat.exr")
    repeat = frame(scene, output / "repeat.exr")
    noise = np.abs(flat - repeat).mean()
    delta = np.abs(full - flat).mean()
    print(f"Height samples {len(height)}, mean absolute RGB change {delta}, repeat {noise}")
    assert full.max() > 0, "Select a visible material without a mesh-specific mask."
    assert delta > max(1e-5, 10 * noise)


if __name__ == "__main__":
    root, selected, target = sys.argv[-3:]
    verify(Path(root), selected, Path(target))
