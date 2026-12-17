# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks palette reflections on dark opaque layers."""

from __future__ import annotations

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import BLACK, WHITE, Palette, PaletteColours, parse_materials
from p4kx_importer.material_panel import opaque_macro_maps
from p4kx_importer.material_surface import metal_share
from synthetic_materials import description, layer, slot

COPPER = (0.28, 0.21, 0.16)
BLUE = (0.03, 0.13, 0.39)


def paint(*, tint=BLACK, reflection=COPPER, wear=False, shader="HardSurface", **parent):
    primary = PaletteColours((0.01,) * 3, BLUE, 100.0)
    secondary = PaletteColours(tint, reflection, 150.0)
    palette = Palette("p0001", "Paint", primary, secondary, primary, WHITE)
    layers = [layer("Primary", "x0002", palette="secondary")]
    if wear:
        layers.append(layer("Wear", "x0002", palette="primary"))
    panel = description(
        "x0001", shader, layers=layers, layer_shares=[0.6, 0.4] if wear else [1.0],
        reads_vertex_colours=False, **parent,
    )
    source = description(
        "x0002", "Layer", diffuse=list(BLACK), textures=[slot("TexSlot2", "normal", "t0001")],
    )
    materials = parse_materials([panel, source], [])
    return build_graph(materials["x0001"], BuildContext(materials, palette, {"t0001": "smoothness"}))


def test_only_dedicated_opaque_macro_maps_ignore_opacity():
    macro = slot("TexSlot1", "diffuse", "t0001")
    panel = description(
        "x0001", "HardSurface", layers=[layer("Primary", "x0002")],
        gen_mask=["MACRO_AO_MAP"], textures=[macro, slot("TexSlot3", "normal", "t0002")],
    )
    source = description("x0002", "Layer")
    parsed = parse_materials([panel, source], [])
    assert opaque_macro_maps(parsed.values()) == {"t0001"}
    for other in [
        dict(source, textures=[macro]),
        dict(panel, id="x0002", alpha_test=0.5),
        dict(panel, id="x0002", alpha_mode="blend"),
        dict(panel, id="x0002", gen_mask=[]),
    ]:
        parsed = parse_materials([panel, other], [])
        assert not opaque_macro_maps(parsed.values())


def test_dark_paint_keeps_the_reflected_hue_and_surface_finish():
    graph = paint(gen_mask=["VERTCOLORS", "USE_DAMAGE_MAP", "USE_DETAIL_MAPS"])
    assert graph.node("bsdf").inputs["Base Color"] == COPPER
    assert graph.node("bsdf").inputs["Metallic"] == 1.0
    assert graph.linked("bsdf", "Normal")
    assert graph.linked("bsdf", "Roughness")


def test_each_layer_resolves_its_own_palette_entry_before_blending():
    graph = paint(wear=True)
    inputs = graph.node(graph.linked("bsdf", "Base Color").key).inputs
    assert inputs["Colour A"] == COPPER
    assert inputs["Colour B"] == BLUE
    assert inputs["Metallic A"] == inputs["Metallic B"] == 1.0
    assert inputs["Factor"] == pytest.approx(0.4)


@pytest.mark.parametrize(
    "fields",
    [
        {"reflection": (0.21,) * 3},
        {"tint": (0.01, 0.01, 0.17)},
        {"shader": "Illum"},
        {"gen_mask": ["STENCIL_MAP"]},
        {"alpha_test": 0.4},
        {"opacity": 0.7},
        {"glow": 0.1},
    ],
)
def test_nonmetallic_paint_and_other_surfaces_preserve_the_luminance_ramp(fields):
    graph = paint(**fields)
    assert graph.node("bsdf").inputs["Metallic"] == pytest.approx(metal_share(fields.get("reflection", COPPER)))
