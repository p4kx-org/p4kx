# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Compare cached and reference imports in fresh Blender scenes."""

from __future__ import annotations

import math
from contextlib import ExitStack
from pathlib import Path
from unittest.mock import patch

import addon_utils
import bpy

from p4kx_importer import collision_importer, image_pixels, importer, package, viewport_samples
from verify_character_skin import require


def _shader(material):
    if not material.node_tree:
        return None
    links = tuple(sorted(
        (edge.from_node.name, edge.from_socket.identifier, edge.to_node.name, edge.to_socket.identifier)
        for edge in material.node_tree.links
    ))
    thresholds = tuple(sorted(
        (node.name, node.operation, tuple(socket.default_value for socket in node.inputs if not socket.is_linked))
        for node in material.node_tree.nodes if node.type == "MATH"
    ))
    return links, thresholds


def _snapshot(folder: Path, enabled: bool, geometry_bounds, render):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    addon_utils.enable("io_scene_gltf2", default_set=False)
    source = package.load_package(folder)
    if not enabled:
        source.cache = None
    with ExitStack() as stack:
        if enabled and folder.name == "ship":
            require(source.cache and source.cache.meshes, "missing ship samples")
            for module, name in (
                (image_pixels, "rgba_pixels"), (viewport_samples, "rgba_pixels"), (viewport_samples, "surface_samples"),
            ):
                stack.enter_context(patch.object(module, name, side_effect=AssertionError(name)))
        if enabled and folder.name == "collision":
            helper = stack.enter_context(patch.object(collision_importer, "_mesh", wraps=collision_importer._mesh))
        result = importer.import_package(bpy.context, source, collision_helpers=True)
        if enabled and folder.name == "collision":
            helper.assert_called_once()
            require(helper.call_args.args[0].local_positions is not None, "missing local collision vertices")
    bpy.context.view_layer.update()
    shape = (result.objects, result.meshes, result.instances, result.collision_helpers)
    materials = sorted(bpy.data.materials, key=lambda material: material.name)
    graph = [(m.name, m.get("p4kx_material"), m.surface_render_method, _shader(m)) for m in materials]
    colours = [c for m in materials for c in m.diffuse_color]
    meshes = sorted(bpy.data.meshes, key=lambda mesh: mesh.name)
    topology = [(m.name, m.users, tuple(tuple(p.vertices) for p in m.polygons),
                 tuple(p.material_index for p in m.polygons)) for m in meshes]
    vertices = [c for m in meshes for v in m.vertices for c in v.co]
    bounds = geometry_bounds()
    pixels = []
    if render and folder.name == "ship":
        path = folder.parent / ("derived.png" if enabled else "reference.png")
        render(path, *bounds)
        pixels = list(bpy.data.images.load(str(path), check_existing=False).pixels)
        require(len(pixels) == 320 * 240 * 4, "incomplete render")
    return (shape, graph, topology), {
        "rgba": colours, "vertices": vertices, "bounds": [v for point in bounds for v in point], "render": pixels,
    }


def compare(folder: Path, geometry_bounds, render):
    """Check graph structure and topology exactly, and continuous quantities within tolerances."""
    reference, expected = _snapshot(folder, False, geometry_bounds, render)
    candidate, actual = _snapshot(folder, True, geometry_bounds, render)
    require(reference == candidate, f"{folder.name} graph, topology or instancing changed")
    tolerances = {"rgba": 2e-6, "vertices": 1e-5, "bounds": 1e-5, "render": 1.01 / 255}
    errors = {}
    for key, tolerance in tolerances.items():
        differences = [abs(a - b) for a, b in zip(expected[key], actual[key], strict=True)]
        maximum = max(differences, default=0.0)
        require(all(math.isfinite(v) for v in differences) and maximum <= tolerance,
                f"{folder.name} {key} error {maximum} exceeds {tolerance}")
        errors[key] = maximum
    print("Paired import verified", folder.name, errors)
    return errors
