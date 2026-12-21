# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Shade the tagged surfaces of a rigged package in the presentation scene."""

from __future__ import annotations

import bpy

# Distances in metres, with longer scattering paths for red light.
_SKIN = (0.32, 0.0016)
_EYE = (0.12, 0.0004)
_RADIUS = (1.0, 0.45, 0.25)
_MIN_ROUGHNESS = 0.42
_TINT = "P4KX Surface Tint"


def _tint(tree, node):
    base = node.inputs["Base Color"]
    mix = tree.nodes.new("ShaderNodeMixRGB")
    mix.name = _TINT
    mix.blend_type = "MULTIPLY"
    mix.location = (node.location.x - 190, node.location.y + 200)
    mix.inputs[0].default_value = 1.0
    if base.is_linked:
        tree.links.new(base.links[0].from_socket, mix.inputs[1])
    else:
        mix.inputs[1].default_value = base.default_value
    mix.inputs[2].default_value = (1.0, 1.0, 1.0, 1.0)
    tree.links.new(mix.outputs[0], base)


def tints(obj: bpy.types.Object):
    """Yield the colour controls of the selected part's tagged materials."""
    for material in obj.data.materials:
        if material and material.node_tree:
            mix = material.node_tree.nodes.get(_TINT)
            if mix and mix.type == "MIX_RGB":
                yield material.name, mix.inputs[2]


def _hair(tree, node):
    node.inputs["Anisotropic"].default_value = 0.55
    alpha = node.inputs["Alpha"]
    if not alpha.is_linked:
        return
    # glTF MASK thresholds the filtered coverage of thin strands twice in a minified view.
    invert = alpha.links[0].from_node
    if invert.type != "MATH" or invert.operation != "SUBTRACT" or not invert.inputs[1].is_linked:
        return
    threshold = invert.inputs[1].links[0].from_node
    if threshold.type != "MATH" or threshold.operation != "LESS_THAN" or not threshold.inputs[0].is_linked:
        return
    source = threshold.inputs[0].links[0].from_socket
    if source.node.type == "TEX_IMAGE" and source.name == "Alpha":
        tree.links.new(source, alpha)
        for math_node in (invert, threshold):
            if not math_node.outputs[0].is_linked:
                tree.nodes.remove(math_node)


def _skin(tree, node):
    roughness = node.inputs["Roughness"]
    if not roughness.is_linked:
        roughness.default_value = max(roughness.default_value, _MIN_ROUGHNESS)
        return
    limit = tree.nodes.new("ShaderNodeMath")
    limit.operation = "MAXIMUM"
    limit.location = (node.location.x - 190, node.location.y - 280)
    limit.inputs[1].default_value = _MIN_ROUGHNESS
    tree.links.new(roughness.links[0].from_socket, limit.inputs[0])
    tree.links.new(limit.outputs[0], roughness)


def finish(material: bpy.types.Material) -> None:
    """Adjust the Principled finish while retaining the GLB texture and opacity links."""
    family = material.get("p4kx_shader")
    tree = material.node_tree
    if tree is None or _TINT in tree.nodes or family not in ("HumanSkin_V2", "Eye", "HairPBR"):
        return
    for node in list(tree.nodes):
        if node.type != "BSDF_PRINCIPLED":
            continue
        _tint(tree, node)
        if family == "HairPBR":
            _hair(tree, node)
            return
        weight, scale = _EYE if family == "Eye" else _SKIN
        node.subsurface_method = "RANDOM_WALK_SKIN"
        node.inputs["Subsurface Weight"].default_value = weight
        node.inputs["Subsurface Radius"].default_value = _RADIUS
        node.inputs["Subsurface Scale"].default_value = scale
        if family == "Eye":
            node.inputs["Coat Weight"].default_value = 0.5
            node.inputs["Coat Roughness"].default_value = 0.08
        else:
            _skin(tree, node)
        return
