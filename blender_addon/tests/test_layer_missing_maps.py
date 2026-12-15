# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks the solid paint beneath a neutral secondary layer missing both colour maps."""

import pytest

from p4kx_importer.graph_groups import LAYER_BLEND
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, Palette, PaletteColours, parse_materials
from synthetic_materials import description, layer, slot

TINT = (0.25, 0.5, 0.75)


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
    if maps is None:
        maps = [slot("TexSlot1", "diffuse", None), slot("TexSlot6", "specular", None)]
    paint = description("x0002", "Layer", **(base or {}))
    wear = description("x0003", "Layer", specular=list(WHITE), textures=maps)
    wear.update(trim or {})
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
