# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Measure one package import inside a fresh Blender process."""

from __future__ import annotations

import json
import sys
from collections import Counter
from functools import wraps
from pathlib import Path
from time import perf_counter

import addon_utils
import bpy


def measure(addon: Path, folder: Path) -> dict:
    """Collect exclusive phase times and operation counts without changing importer defaults."""
    sys.path.insert(0, str(addon))
    from p4kx_importer import collision_helpers, collision_importer, image_pixels, importer
    from p4kx_importer import materials, package, viewport_samples

    counts = Counter(reads=0, copied=0, faces=0, vertices=0, helpers=0)
    elapsed = Counter(validation=0, gltf=0, materials=0, solid=0, collision=0)
    stack = []

    def timed(module, name, phase):
        operation = getattr(module, name)

        @wraps(operation)
        def run(*args, **kwargs):
            stack.append(phase)
            start = perf_counter()
            try:
                return operation(*args, **kwargs)
            finally:
                duration = perf_counter() - start
                elapsed[stack.pop()] += duration
                if stack:
                    elapsed[stack[-1]] -= duration

        setattr(module, name, run)

    pixels = image_pixels.rgba_pixels

    def observed_read(image):
        result = pixels(image)
        if result is not None:
            counts["reads"] += 1
            counts["copied"] += len(result) * result.itemsize
        return result

    image_pixels.rgba_pixels = viewport_samples.rgba_pixels = observed_read
    faces = viewport_samples.surface_samples

    def observed_faces(mesh, wanted):
        counts["faces"] += len(mesh.polygons)
        yield from faces(mesh, wanted)

    viewport_samples.surface_samples = observed_faces
    glass = materials.fill_glass_colours

    def observed_glass(objects, paints):
        if paints:
            for obj in objects:
                if obj.type == "MESH" and any(m in paints for m in obj.data.materials) and obj.data.color_attributes:
                    counts["faces"] += len(obj.data.polygons)
        return glass(objects, paints)

    materials.fill_glass_colours = observed_glass
    mesh = collision_importer._mesh

    def observed_mesh(collider):
        counts["helpers"] += 1
        if getattr(collider, "local_positions", None) is None:
            counts["vertices"] += len(collider.positions)
        return mesh(collider)

    collision_importer._mesh = observed_mesh
    for module, name, phase in (
        (package, "load_package", "validation"), (importer, "preflight_meshes", "validation"),
        (collision_helpers, "load", "validation"), (importer, "_run_gltf", "gltf"),
        (importer, "apply_materials", "materials"), (materials, "viewport_paint", "solid"),
        (materials, "fill_viewport_colours", "solid"), (materials, "fill_glass_colours", "solid"),
        (importer, "import_helpers", "collision"),
    ):
        timed(module, name, phase)
    if hasattr(materials, "apply_sample"):
        timed(materials, "apply_sample", "solid")
    if hasattr(importer, "collision_cache"):
        timed(importer.collision_cache, "bind", "validation")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    addon_utils.enable("io_scene_gltf2", default_set=False)
    start = perf_counter()
    source = package.load_package(folder)
    result = importer.import_package(bpy.context, source, collision_helpers=bool(source.collision_helpers))
    bpy.context.view_layer.update()
    elapsed["import"] = perf_counter() - start
    counts.update(meshes=result.meshes, instances=result.instances, collisions=result.collision_helpers)
    if not result.meshes or (source.collision_helpers and not counts["helpers"]):
        raise RuntimeError(f"Missing fixture geometry: {counts}")
    return {"blender": bpy.app.version_string, **counts, **{k: 1000 * v for k, v in elapsed.items()}}


if __name__ == "__main__":
    print("BENCHMARK", json.dumps(measure(*map(Path, sys.argv[-2:]))))
