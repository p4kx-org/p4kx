# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Tests the palette colour and metallic contribution of unmasked HardSurface layers."""

from __future__ import annotations

import pytest

from p4kx_importer.graph_spec import GraphSpec
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, Palette, PaletteColours, parse_materials
from synthetic_materials import description, layer, slot

GREY = (0.198, 0.198, 0.198)
BRONZE = (0.235, 0.153, 0.091)
SILVER = (0.791, 0.791, 0.791)


def paint(tint, specular, *, parent="HardSurface", child="Layer", mask=None, **surface) -> GraphSpec:
    entry = PaletteColours(tint, specular, 150.0)
    palette = Palette("p0001", "Paint", entry, entry, entry, WHITE)
    material = description(
        "x0001",
        parent,
        gen_mask=["VERTCOLORS"],
        reads_vertex_colours=True,
        layers=[layer("Primary", "x0002", palette="secondary", tint_colour=[0.212] * 3)],
        textures=[slot("TexSlot12", mask, "t0003")] if mask else [],
    )
    materials = parse_materials([material, description("x0002", child, **surface)], [])
    return build_graph(materials["x0001"], BuildContext(materials, palette, {}))


def test_unmasked_paint_replaces_the_fallback_tint_and_keeps_the_specular_map():
    graph = paint(GREY, (0.023,) * 3, textures=[slot("TexSlot6", "specular", "t0001")])
    assert graph.node("bsdf").inputs["Base Color"] == pytest.approx(GREY)
    assert graph.node("bsdf").inputs["Metallic"] == 0.0
    assert graph.linked("bsdf", "Specular IOR Level") is not None


def test_unmasked_paint_multiplies_the_child_diffuse():
    graph = paint(GREY, (0.023,) * 3, diffuse=[0.8, 0.4, 0.0])
    assert graph.node("bsdf").inputs["Base Color"] == pytest.approx((0.1584, 0.0792, 0.0))


def test_neutral_reflection_preserves_the_painted_layer_texture_and_hue():
    graph = paint(BRONZE, SILVER, textures=[slot("TexSlot1", "diffuse", "t0001")])
    colour = graph.linked("bsdf", "Base Color")
    assert colour is not None
    mix = graph.node(colour.key)
    assert mix.props["blend_type"] == "MULTIPLY"
    assert mix.inputs["B"] == pytest.approx(BRONZE)
    assert graph.node(graph.linked(mix.key, "A").key).texture == "t0001"
    assert graph.node("bsdf").inputs["Metallic"] == 0.0


@pytest.mark.parametrize("fields", [{"mask": "blend"}, {"mask": "mask"}, {"parent": "Illum"}, {"child": "Simple"}])
def test_other_materials_use_their_authored_tint_and_metal_share(fields):
    painted = paint(GREY, (0.023,) * 3, **fields)
    assert painted.node("bsdf").inputs["Base Color"] == pytest.approx((0.198 * 0.212,) * 3)
    metal = paint(BRONZE, SILVER, **fields)
    assert metal.node("bsdf").inputs["Base Color"] == SILVER
    assert metal.node("bsdf").inputs["Metallic"] == 1.0


@pytest.mark.parametrize(
    ("tint", "specular", "diffuse"),
    [(GREY, SILVER, WHITE), (BRONZE, (0.9, 0.8, 0.7), WHITE), (BRONZE, SILVER, GREY)],
)
def test_neutral_paint_coloured_reflections_and_nonwhite_layers_remain_metal(tint, specular, diffuse):
    graph = paint(tint, specular, diffuse=list(diffuse))
    assert graph.node("bsdf").inputs["Base Color"] == specular
    assert graph.node("bsdf").inputs["Metallic"] == 1.0
