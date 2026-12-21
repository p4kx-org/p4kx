# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Authored local fog shapes and their volume materials."""

from __future__ import annotations

from dataclasses import dataclass
from math import isfinite


@dataclass(frozen=True)
class Fog:
    size: tuple[float, float, float]
    box: bool
    density: float
    soft: float


def parse(value):
    """Use only fully placed volumes with explicit geometry and density."""
    if not isinstance(value, dict):
        return None

    def number(record, name):
        cell = record.get(name)
        if isinstance(cell, dict) and cell.get("state") == "present":
            v = cell.get("value")
            if type(v) in (float, int) and -1e20 < v < 1e20 and isfinite(v):
                return v
        return None

    sizes = value.get("sizes")
    if not isinstance(sizes, list) or len(sizes) != 1 or not isinstance(sizes[0], dict):
        return None
    size = tuple(number(sizes[0], axis) for axis in "xyz")
    kind = number(value, "volumeType")
    density = number(value, "globalDensity")
    soft = number(value, "softEdges")
    if kind not in (0, 1) or density is None or density <= 0 or any(v is None or v <= 0 for v in size):
        return None
    return Fog(size, kind == 1, density * 0.1, max(0.0, soft or 0.0))


def _density(tree, fog, port):
    if not fog.soft:
        port.default_value = fog.density
        return

    def math(operation, a, b):
        node = tree.nodes.new("ShaderNodeMath")
        node.operation = operation
        for operand, socket in zip((a, b), node.inputs):
            if isinstance(operand, (float, int)):
                socket.default_value = operand
            else:
                tree.links.new(operand, socket)
        return node.outputs[0]

    coords = tree.nodes.new("ShaderNodeTexCoord")
    axes = tree.nodes.new("ShaderNodeSeparateXYZ")
    tree.links.new(coords.outputs["Object"], axes.inputs[0])
    x, y, z = (math("MULTIPLY", axis, axis) for axis in axes.outputs)
    if fog.box:
        # The box falloff equals the product of the three squared edge distances.
        xy = math("MULTIPLY", math("SUBTRACT", 1, x), math("SUBTRACT", 1, y))
        edge = math("MULTIPLY", xy, math("SUBTRACT", 1, z))
    else:
        edge = math("SUBTRACT", 1, math("ADD", math("ADD", x, y), z))
    fade = tree.nodes.new("ShaderNodeMapRange")
    fade.interpolation_type = "SMOOTHSTEP"
    fade.inputs["From Max"].default_value = fog.soft
    fade.inputs["To Max"].default_value = fog.density
    tree.links.new(edge, fade.inputs["Value"])
    tree.links.new(fade.outputs["Result"], port)


def create(collection, label, parent, frame, fog):
    """Place a closed medium in the authored container's local axes."""
    import bmesh
    import bpy
    from mathutils import Matrix

    shape = bmesh.new()
    try:
        if fog.box:
            bmesh.ops.create_cube(shape, size=2)
        else:
            bmesh.ops.create_uvsphere(shape, u_segments=32, v_segments=16, radius=1)
        mesh = bpy.data.meshes.new(label)
        shape.to_mesh(mesh)
    finally:
        shape.free()
    item = bpy.data.objects.new(label, mesh)
    collection.objects.link(item)
    item.parent = parent
    item.matrix_basis = frame @ Matrix.Diagonal((*[v / 2 for v in fog.size], 1))
    item.display_type = "WIRE"
    item["p4kx_soc_kind"] = "fogVolume"
    material = bpy.data.materials.new(label)
    if material.node_tree is None:
        material.use_nodes = True
    tree = material.node_tree
    tree.nodes.clear()
    volume = tree.nodes.new("ShaderNodeVolumePrincipled")
    _density(tree, fog, volume.inputs["Density"])
    output = tree.nodes.new("ShaderNodeOutputMaterial")
    tree.links.new(volume.outputs["Volume"], output.inputs["Volume"])
    from .compiled.graph_layout import arrange
    arrange(tree)
    mesh.materials.append(material)
    return item
