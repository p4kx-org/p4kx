# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks unmasked primary and secondary layers with unavailable colour maps."""

import pytest

from p4kx_importer.graph_groups import LAYER_BLEND
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, Palette, PaletteColours, parse_materials
from synthetic_materials import description, layer, slot

TINT = (0.25, 0.5, 0.75)


def neutral_layer(material_id, maps, fields):
    if maps is None:
        maps = [slot("TexSlot1", "diffuse", None), slot("TexSlot6", "specular", None)]
    source = description(material_id, "Layer", specular=list(WHITE), textures=maps)
    source.update(fields or {})
    return source


def trim_graph(*, maps=None, binding=None, parent=None, source=None, loadable=None):
    primary = layer("Primary", "x0002", tint_colour=list(WHITE), wear_tint=list(WHITE))
    primary.update(binding or {})
    material = description(
        "x0001", "HardSurface", layers=[primary], layer_shares=[1.0], reads_vertex_colours=False,
        diffuse=[0.0] * 3, specular=[0.0] * 3, opacity=0.1, alpha_mode="blend",
        gen_mask=["PARALLAX_OCCLUSION_MAPPING", "USE_SPECULAR_MAPS", "USE_DETAIL_MAPS"],
        parameters=[{"name": "WearBlendBase", "value": "0"}],
    )
    material.update(parent or {})
    trim = neutral_layer("x0002", maps, source)
    materials = parse_materials([material, trim], [])
    return build_graph(materials["x0001"], BuildContext(materials, None, {}, loadable))


def test_missing_primary_maps_keep_the_glb_finish_and_opacity():
    graph = trim_graph(maps=[
        slot("TexSlot1", "diffuse", None), slot("TexSlot2", "normal", None),
        slot("TexSlot3", "displacement", None), slot("TexSlot6", "specular", None),
    ])
    shader = graph.node("bsdf")
    colour = graph.node(graph.linked("bsdf", "Base Color").key)
    assert colour.inputs["Colour"] == WHITE
    assert shader.inputs["Metallic"] == 0.0
    assert shader.inputs["Roughness"] == 0.5
    assert shader.inputs["Alpha"] == 0.1
    assert graph.alpha_mode == "blend"
    assert not any(node.texture for node in graph.nodes)


def test_unreadable_primary_colour_maps_keep_the_available_normal():
    maps = [
        slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot6", "specular", "t0002"),
        slot("TexSlot2", "normal", "t0003"),
    ]
    graph = trim_graph(maps=maps, loadable=lambda key: key == "t0003")
    assert graph.node("bsdf").inputs["Metallic"] == 0.0
    assert graph.linked("bsdf", "Normal")
    assert {node.texture for node in graph.nodes if node.texture} == {"t0003"}
    mapped = trim_graph(maps=maps, loadable=lambda key: key == "t0002")
    assert mapped.linked("bsdf", "Metallic")
    assert any(node.texture == "t0002" for node in mapped.nodes)


@pytest.mark.parametrize("options", [
    {"maps": []},
    {"maps": [slot("TexSlot1", "diffuse", None)]},
    {"maps": [slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot6", "specular", None)]},
    {"maps": [slot("TexSlot1", "diffuse", None), slot("TexSlot6", "specular", None, file="$RT")]},
    {"binding": {"palette": "primary"}},
    {"binding": {"tint_colour": [0.0] * 3}},
    {"parent": {"textures": [slot("TexSlot8", "mask", None)]}},
    {"parent": {"shader": "LayerBlend"}},
    {"source": {"diffuse": list(TINT)}},
    {"source": {"specular": [0.6, 0.8, 1.0]}},
])
def test_other_primary_finishes_retain_their_metallic_factor(options):
    assert trim_graph(**options).node("bsdf").inputs["Metallic"] == 1.0


def panel(*, vertex=False, maps=None, base=None, trim=None, parent=None, palette=None, loadable=None):
    binding = layer("Secondary", "x0003", tint_colour=[0.97, 0.63, 0.43], palette="secondary")
    material = description(
        "x0001",
        "HardSurface",
        reads_vertex_colours=vertex,
        gen_mask=["SECONDARY_LAYER", "USE_SPECULAR_MAPS"],
        layers=[layer("Primary", "x0002", tint_colour=list(TINT)), binding],
        parameters=[{"name": "WearBlendBase", "value": "0.62"}],
        layer_shares=[0.38, 0.62],
    )
    material.update(parent or {})
    paint = description("x0002", "Layer", **(base or {}))
    wear = neutral_layer("x0003", maps, trim)
    materials = parse_materials([material, paint, wear], [])
    return build_graph(materials["x0001"], BuildContext(materials, palette, {}, loadable))


@pytest.mark.parametrize("vertex", [False, True])
def test_two_missing_wear_maps_retain_primary_paint_and_normal(vertex):
    graph = panel(vertex=vertex, base={"textures": [slot("TexSlot2", "normal", "t0001")]})
    assert graph.node("bsdf").inputs["Base Color"] == TINT
    assert graph.node("bsdf").inputs["Metallic"] == 0.0
    assert graph.linked("bsdf", "Normal")
    assert LAYER_BLEND not in graph.groups()


def test_unreadable_maps_have_the_same_result_as_unwritten_maps():
    maps = [slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot6", "specular", "t0002")]
    graph = panel(maps=maps, loadable=lambda _: False)
    assert graph.node("bsdf").inputs["Base Color"] == TINT
    for available in ("t0001", "t0002"):
        graph = panel(maps=maps, loadable=lambda key: key == available)
        assert LAYER_BLEND in graph.groups()
        assert any(node.texture == available for node in graph.nodes)


@pytest.mark.parametrize("options", [
    {"maps": []},
    {"maps": [slot("TexSlot1", "diffuse", None)]},
    {"maps": [slot("TexSlot1", "diffuse", None, file="$RT"), slot("TexSlot6", "specular", None)]},
    {"base": {"specular": list(WHITE)}},
    {"base": {"textures": [slot("TexSlot1", "diffuse", "t0001")]}},
    {"trim": {"diffuse": list(TINT)}},
    {"trim": {"specular": list(TINT)}},
    {"parent": {"textures": [slot("TexSlot8", "blend", "t0001")]}},
    {"parent": {"textures": [slot("TexSlot8", "mask", "t0001")]}},
])
def test_valid_layer_inputs_preserve_blending(options):
    assert LAYER_BLEND in panel(**options).groups()


def test_authored_secondary_palette_is_preserved():
    paint = PaletteColours(TINT, WHITE, 128.0)
    palette = Palette("p0001", "paint", paint, paint, paint, WHITE)
    assert LAYER_BLEND in panel(palette=palette).groups()
