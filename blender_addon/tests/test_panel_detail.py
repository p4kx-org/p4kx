# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks independent macro shading and detail on a single palette layer."""

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, Palette, PaletteColours, parse_materials
from p4kx_importer.viewport_colour import base_coat
from synthetic_materials import description, layer, slot
from test_viewport_colour import image

RED = (0.153, 0.037, 0.036)
GOLD = (0.571, 0.246, 0.037)


def panel(
    strength="0.05", *, parallax=False, detail_slot="TexSlot7", missing=None,
    specular=0.044, occlusion_alpha="none",
):
    flags = [
        "MACRO_AO_MAP", "MACRO_NORMAL_MAP", "VERTCOLORS", "USE_DAMAGE_MAP",
        "USE_SPECULAR_MAPS", "USE_DETAIL_MAPS",
    ]
    textures = [slot("TexSlot1", "diffuse", "t0003"), slot("TexSlot2", "normal", "t0004")]
    if parallax:
        flags.append("PARALLAX_OCCLUSION_MAPPING")
        textures.append(slot("TexSlot3", "displacement", "t0007"))
    textures += [slot("TexSlot6", "specular", "t0005"), slot(detail_slot, "detail", "t0006")]
    binding = layer(
        "Primary", "x0002", palette="secondary", tint_colour=list(WHITE),
        wear_tint=[0.0] * 3, uv_tiling=1.0 if parallax else 0.5,
    )
    parent = description(
        "x0001", "HardSurface", palette="secondary", reads_vertex_colours=False, gen_mask=flags,
        textures=[slot("TexSlot1", "occlusion", "t0001"), slot("TexSlot3", "normal", "t0002")],
        layers=[binding], layer_shares=[1.0],
        parameters=[
            {"name": "WearBlendBase", "value": "0"},
            {"name": "MacroTiling", "value": "2" if parallax else "1"},
        ],
    )
    source = description(
        "x0002", "Layer", textures=textures, specular=list(WHITE),
        parameters=[] if strength is None else [{"name": "DetailDiffuse", "value": strength}],
    )
    materials = parse_materials([parent, source], [])
    colour = PaletteColours(GOLD if parallax else RED, (specular,) * 3, 150.0)
    neutral = PaletteColours(WHITE, (0.04,) * 3, 150.0)
    palette = Palette("p0001", "test", neutral, colour, neutral, WHITE)
    alpha = {
        "t0001": occlusion_alpha, "t0002": "none" if parallax else "smoothness", "t0003": "none",
        "t0004": "smoothness", "t0005": "none", "t0006": "opacity", "t0007": "none",
    }
    context = BuildContext(materials, palette, alpha, lambda key: key != missing)
    desc = materials["x0001"]
    return build_graph(desc, context), base_coat(desc, context)


def scale(graph, texture):
    node = next(n for n in graph.nodes if n.texture == texture)
    vector = graph.linked(node.key, "Vector")
    return graph.node(vector.key).inputs["Scale"] if vector else (1.0, 1.0, 1.0)


@pytest.mark.parametrize(("parallax", "strength", "repeat", "macro"), [
    (False, 0.05, 0.5, 1.0), (True, 0.0, 1.0, 2.0),
])
def test_palette_detail_and_macro_use_their_own_scales(parallax, strength, repeat, macro):
    graph, paint = panel(str(strength), parallax=parallax)
    shade = graph.node(graph.linked("bsdf", "Base Color").key)
    assert shade.props["blend_type"] == "MULTIPLY"
    assert shade.inputs["Factor"] == 1
    assert graph.node(graph.linked(shade.key, "B").key).texture == "t0001"
    assert scale(graph, "t0001") == (macro, macro, 1.0)
    assert scale(graph, "t0003") == (repeat, repeat, 1.0)
    overlays = [node for node in graph.nodes if node.props.get("blend_type") == "OVERLAY"]
    if strength:
        overlay, = overlays
        assert overlay.inputs["Factor"] == pytest.approx(strength)
        assert scale(graph, "t0006") == (repeat, repeat, 1.0)
    else:
        assert not overlays
    assert paint.macro.texture == "t0001"
    assert paint.macro_repeat == macro
    assert paint.repeat == repeat
    assert paint.detail_strength == pytest.approx(strength)
    images = {
        "t0001": image(WHITE, (0.5,) * 3),
        "t0003": image(WHITE, (0.25,) * 3),
        "t0006": image((1.0, 0.0, 0.0), (0.0, 1.0, 1.0)),
    }
    expected = tuple(c * 0.25 for c in GOLD) if parallax else tuple(c * 1.05 * 0.5 for c in RED)
    assert paint.average([(0.6, 0.5)], images.get) == pytest.approx(expected)


@pytest.mark.parametrize("options", [
    {"strength": None}, {"strength": "nan"}, {"strength": "-0.1"}, {"strength": "1.1"},
    {"detail_slot": "TexSlot8"}, {"missing": "t0001"}, {"missing": "t0005"},
    {"specular": 0.25}, {"occlusion_alpha": "opacity"},
])
def test_unverified_panels_keep_the_default_detail_and_no_dedicated_shading(options):
    graph, paint = panel(**options)
    assert all(node.texture != "t0001" for node in graph.nodes)
    overlay, = [node for node in graph.nodes if node.props.get("blend_type") == "OVERLAY"]
    assert overlay.inputs["Factor"] == 0.5
    assert paint is None


@pytest.mark.parametrize(("palette", "strength", "extra", "enabled"), [
    ("secondary", "0", [], False),
    (None, "0.0", [], False),
    ("secondary", "0.5", [], True),
    (None, "NaN", [], True),
    ("secondary", "0", ["IRIDESCENCE"], True),
])
def test_vertex_wear_macro_paint_can_disable_only_the_detail_channel(palette, strength, extra, enabled):
    parent = description(
        "x0001", "HardSurface", reads_vertex_colours=True,
        layers=[layer("Primary", "x0002", palette=palette), layer("Wear", "x0003")],
        layer_shares=[0.6, 0.4],
        gen_mask=["VERTCOLORS", "WEAR_LAYER", "USE_DAMAGE_MAP", "USE_DETAIL_MAPS",
                  "MACRO_AO_MAP", "MACRO_NORMAL_MAP", *extra],
        parameters=[{"name": "WearBlendBase", "value": "0.4"}],
        textures=[slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot3", "normal", "t0002")],
    )
    primary = description(
        "x0002", "Layer", textures=[slot("TexSlot1", "diffuse", "t0003"), slot("TexSlot7", "detail", "t0004")],
        parameters=[{"name": "DetailDiffuse", "value": strength}],
    )
    wear = description("x0003", "Layer", textures=[slot("TexSlot1", "diffuse", "t0005")])
    materials = parse_materials([parent, primary, wear], [])
    graph = build_graph(materials["x0001"], BuildContext(materials, None, {}))
    images = {node.texture for node in graph.nodes if node.texture}
    assert {"t0001", "t0002", "t0003", "t0005"} <= images
    assert ("t0004" in images) is enabled
