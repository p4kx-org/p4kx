# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Tests the shared occlusion texture on two mapped coats of one palette colour."""

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, Palette, PaletteColours, parse_materials
from p4kx_importer.viewport_colour import base_coat
from synthetic_materials import description, layer, slot

INACTIVE_HEIGHT = {"height": True, "shares": (1.0, 0.0)}


def finish(
    *, other="primary", shares=(0.9, 0.1), alpha="none", missing=None, ao="ao.dds",
    height=False, height_slot="TexSlot6", strength=0,
):
    colour = PaletteColours(WHITE, (0.04,) * 3, 208.0)
    palette = Palette("p0001", "Paint", colour, colour, colour, WHITE)
    parent = description(
        "x0001", "HardSurface", palette="primary", reads_vertex_colours=True,
        layers=[layer("Primary", "x0002", palette="primary"), layer("Wear", "x0003", palette=other)],
        layer_shares=list(shares),
        gen_mask=["MACRO_AO_MAP", "MACRO_NORMAL_MAP", "WEAR_LAYER", "VERTCOLORS", "USE_DAMAGE_MAP"],
        parameters=[{"name": "MacroTiling", "value": "0.25"}],
        textures=[slot("TexSlot1", "occlusion", "t0001", file=ao), slot("TexSlot3", "normal", "t0002")],
    )
    paint = description("x0002", "Layer", textures=[slot("TexSlot1", "diffuse", "t0003")])
    wear = description("x0003", "Layer", textures=[slot("TexSlot1", "diffuse", "t0004")])
    channels = {"t0001": alpha, "t0002": "none", "t0003": "none", "t0004": "none"}
    if height:
        parent["gen_mask"].extend(["MACRO_HEIGHT_MAP", "USE_DETAIL_MAPS", "USE_SPECULAR_MAPS"])
        parent["parameters"].append({"name": "WearBlendBase", "value": str(strength)})
        parent["textures"].append(slot(height_slot, "displacement", "t0005", file="panel_displ.dds"))
        paint["parameters"] = [{"name": "DetailDiffuse", "value": "0.25"}]
        paint["textures"].extend([
            slot("TexSlot2", "normal", "t0006"), slot("TexSlot7", "detail", "t0007"),
            slot("TexSlot8", "blend", "t0008"),
        ])
        wear["textures"].extend([
            slot("TexSlot2", "normal", "t0009"), slot("TexSlot6", "specular", "t0010"),
            slot("TexSlot7", "detail", "t0007"),
        ])
        channels.update({
            "t0003": "opacity", "t0005": "none", "t0006": "smoothness", "t0007": "opacity",
            "t0008": "none", "t0009": "smoothness", "t0010": "opacity",
        })
    materials = parse_materials([parent, paint, wear], [])
    return materials["x0001"], BuildContext(materials, palette, channels, lambda key: key != missing)


@pytest.mark.parametrize("options", [{}, INACTIVE_HEIGHT], ids=["blended", "inactive-wear-height"])
def test_dedicated_occlusion_modulates_the_paint_and_solid_at_its_own_scale(options):
    desc, context = finish(**options)
    graph = build_graph(desc, context)
    coat = base_coat(desc, context)
    assert coat.macro and coat.macro.texture == "t0001"
    assert coat.macro_repeat == 0.25 and coat.repeat == 1
    assert coat.diffuse.texture == "t0003"
    if options.get("height"):
        assert coat.detail_strength == 0.25
        overlays = [n for n in graph.nodes if n.props.get("blend_type") == "OVERLAY"]
        assert overlays and all(n.inputs["Factor"] == 0.25 for n in overlays)
    colour = graph.linked("bsdf", "Base Color")
    assert graph.node(colour.key).props["blend_type"] == "MULTIPLY"
    image = graph.node(graph.linked(colour.key, "B").key)
    assert image.texture == coat.macro.texture
    transform = graph.node(graph.linked(image.key, "Vector").key)
    assert transform.inputs["Scale"] == (0.25, 0.25, 1.0)


@pytest.mark.parametrize("options", [
    {"other": "secondary"}, {"shares": (1.0, 0.0)}, {"alpha": "opacity"},
    {"missing": "t0001"}, {"missing": "t0004"}, {"ao": "panel_atlas_ao.dds"},
    {**INACTIVE_HEIGHT, "other": "secondary"}, {**INACTIVE_HEIGHT, "strength": 0.1},
    {**INACTIVE_HEIGHT, "shares": (0.9, 0.1)}, {**INACTIVE_HEIGHT, "alpha": "opacity"},
    {**INACTIVE_HEIGHT, "missing": "t0005"}, {**INACTIVE_HEIGHT, "height_slot": "TexSlot4"},
])
def test_unrelated_or_incomplete_panels_keep_their_own_shading(options):
    desc, context = finish(**options)
    graph = build_graph(desc, context)
    assert all(n.texture != "t0001" for n in graph.nodes)
    coat = base_coat(desc, context)
    assert not coat or not coat.macro
