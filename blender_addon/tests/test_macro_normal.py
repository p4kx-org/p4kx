# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks normal maps on the parent of a layered HardSurface material."""

import pytest

from p4kx_importer.graph_groups import LAYER_BLEND, MACRO_NORMAL, group_spec
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import parse_materials
from synthetic_materials import description, layer, slot


def panel(*, loadable=None, pairs=None, **fields):
    parent = description(
        "x0001", "HardSurface",
        gen_mask=["MACRO_NORMAL_MAP"],
        layers=[layer("Primary", "x0002", uv_tiling=2.0)],
        textures=[slot("TexSlot3", "normal", "t0001")],
        parameters=[{"name": "MacroTiling", "value": "3"}],
    )
    parent.update(fields)
    paint = description("x0002", "Layer", textures=[slot("TexSlot2", "normal", "t0002")])
    materials = parse_materials([parent, paint], [])
    alpha = {"t0001": "smoothness", "t0002": "smoothness"}
    return build_graph(materials["x0001"], BuildContext(materials, None, alpha, loadable, pairs or {}))


def test_macro_normal_and_layer_normal_have_independent_uvs_and_one_layer_finish():
    graph = panel()
    normal = graph.linked("bsdf", "Normal")
    assert normal is not None
    assert graph.node(normal.key).group == MACRO_NORMAL
    assert group_spec(MACRO_NORMAL).outputs == (("Normal", "NodeSocketVector"),)
    for socket, texture, repeats in [
        ("Macro Normal", "t0001", 3.0),
        ("Layer Normal", "t0002", 2.0),
    ]:
        mapped = graph.linked(normal.key, socket)
        assert mapped is not None
        image = graph.linked(mapped.key, "Color")
        assert graph.node(image.key).texture == texture
        mapping = graph.linked(image.key, "Vector")
        assert graph.node(mapping.key).inputs["Scale"] == (repeats, repeats, 1.0)
    roughness = graph.linked("bsdf", "Roughness")
    finish = graph.linked(roughness.key, 1)
    assert graph.node(finish.key).texture == "t0002" and finish.socket == "Alpha"


def test_macro_normal_combines_after_vertex_blending_and_preserves_macro_occlusion():
    graph = panel(
        reads_vertex_colours=True,
        gen_mask=["MACRO_AO_MAP", "MACRO_NORMAL_MAP"],
        textures=[slot("TexSlot1", "diffuse", "t0003"), slot("TexSlot3", "normal", "t0001")],
        layers=[layer("Primary", "x0002"), layer("Wear", "x0002")],
    )
    normal = graph.linked("bsdf", "Normal")
    layers = graph.linked(normal.key, "Layer Normal")
    assert graph.node(layers.key).group == LAYER_BLEND
    colour = graph.linked("bsdf", "Base Color")
    assert graph.linked(colour.key, "A").key == layers.key
    assert graph.node(graph.linked(colour.key, "B").key).texture == "t0003"
    assert graph.linked("bsdf", "Roughness").key == layers.key


def test_paired_macro_normal_without_a_layer_map_flips_y_and_ignores_companion_gloss():
    graph = panel(loadable=lambda key: key != "t0002", pairs={"t0001": "t0004"})
    assert {node.texture for node in graph.nodes if node.texture} == {"t0001"}
    normal = graph.linked("bsdf", "Normal")
    assert graph.node(normal.key).kind == "ShaderNodeNormalMap"
    channels = graph.linked(normal.key, "Color")
    green = graph.linked(channels.key, "Green")
    assert graph.node(green.key).props["operation"] == "SUBTRACT"
    assert graph.node(green.key).inputs[0] == 1.0
    assert graph.linked(green.key, 1).socket == "Green"
    assert graph.node("bsdf").inputs["Roughness"] == 0.5


@pytest.mark.parametrize("options", [
    {"gen_mask": []},
    {"shader": "LayerBlend"},
    {"textures": [slot("TexSlot2", "normal", "t0001")]},
    {"textures": [slot("TexSlot3", "normal", None)]},
    {"loadable": lambda key: key != "t0001"},
])
def test_without_a_usable_macro_map_only_the_layer_normal_contributes(options):
    graph = panel(**options)
    normal = graph.linked("bsdf", "Normal")
    assert graph.node(normal.key).kind == "ShaderNodeNormalMap"
    assert graph.node(graph.linked(normal.key, "Color").key).texture == "t0002"
    assert not any(node.texture == "t0001" for node in graph.nodes)


def test_direct_diffuse_uses_the_parent_normal_only_in_its_vertex_blend():
    graph = panel(
        reads_vertex_colours=True,
        textures=[slot("TexSlot1", "diffuse", "t0003"), slot("TexSlot3", "normal", "t0001")],
    )
    normal = graph.linked("bsdf", "Normal")
    assert graph.node(normal.key).group == LAYER_BLEND
    first = graph.linked(normal.key, "Normal A")
    assert graph.node(graph.linked(first.key, "Color").key).texture == "t0001"
    assert sum(node.texture == "t0001" for node in graph.nodes) == 1
