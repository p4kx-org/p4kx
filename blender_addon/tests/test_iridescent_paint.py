# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks metallic paints under iridescent stencils."""

from __future__ import annotations

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import BLACK, WHITE, Palette, PaletteColours, parse_materials
from p4kx_importer.material_surface import metal_share
from synthetic_materials import description, layer, slot

TINT = (0.107,) * 3
REFLECTION = (0.195, 0.305, 0.242)
GOLD = (0.082, 0.058, 0.025)
GREY = "0.205,0.205,0.205"
UNIT = "1,1,1"
PATTERN = slot("TexSlot7", "other", "t0001", file="test/finish_diff.dds")
MACRO = slot("TexSlot1", "diffuse", "t0003", file="test/panel_diff.dds")
NORMAL = slot("TexSlot3", "normal", "t0004", file="test/macro_ddn.dds")


def panel(
    *, tint=TINT, specular=REFLECTION, stencil=UNIT, second=None, top="Wear", binding="primary",
    weight="0", flags=(), textures=(PATTERN,), loadable=None, **fields,
):
    paint = PaletteColours(tint, specular, 160.0)
    palette = Palette("p0001", "Finish", paint, paint, paint, WHITE)
    parent = description(
        "x0001", "HardSurface", layers=[
            layer("Primary", "x0002", palette="primary"),
            layer(top, "x0002", palette=binding),
        ],
        gen_mask=["VERTCOLORS", "IRIDESCENCE", "STENCIL_MAP", "USE_DAMAGE_MAP", top.upper() + "_LAYER", *flags],
        textures=list(textures), reads_vertex_colours=True,
        parameters=[
            {"name": "WearBlendBase", "value": weight},
            {"name": "StencilDiffuseColor", "value": stencil},
            {"name": "StencilDiffuseColor2", "value": second or stencil},
            {"name": "StencilDiffuseColor3", "value": stencil},
        ],
    )
    parent.update(fields)
    child = description("x0002", "Layer", diffuse=list(WHITE), textures=[
        slot("TexSlot2", "normal", "t0002"), slot("TexSlot1", "diffuse", "t0005"),
    ])
    materials = parse_materials([parent, child], [])
    context = BuildContext(materials, palette, {"t0003": "none"}, loadable=loadable)
    graph = build_graph(materials["x0001"], context)
    blend = graph.linked("bsdf", "Metallic")
    return graph, graph.node(blend.key).inputs


@pytest.mark.parametrize(("fields", "expected"), [
    ({"top": "Secondary"}, REFLECTION),
    ({"flags": ["PARALLAX_OCCLUSION_MAPPING"]}, REFLECTION),
    ({"binding": None}, REFLECTION),
    ({"tint": BLACK, "specular": GOLD, "stencil": GREY, "top": "Secondary"}, GOLD),
])
def test_shared_reflection_under_stencil(fields, expected):
    graph, inputs = panel(**fields)
    assert inputs["Colour A"] == expected
    assert inputs["Metallic A"] == 1.0
    assert graph.linked("bsdf", "Normal")


def test_shaded_stencil_keeps_macro_and_both_coats():
    graph, inputs = panel(
        weight="0.275", flags=["MACRO_AO_MAP", "MACRO_NORMAL_MAP"], textures=[PATTERN, MACRO, NORMAL],
    )
    assert inputs["Colour A"] == inputs["Colour B"] == REFLECTION
    assert inputs["Metallic A"] == inputs["Metallic B"] == 1.0
    assert graph.node(graph.linked("bsdf", "Base Color").key).props["blend_type"] == "MULTIPLY"


@pytest.mark.parametrize("fields", [
    {"second": "1,0,0"},
    {"stencil": GREY},
    {"stencil": GREY, "second": UNIT, "tint": BLACK, "specular": GOLD},
    {"textures": [PATTERN, PATTERN]},
    {"textures": [dict(PATTERN, file="mask_ddn.dds")]},
    {"flags": ["MACRO_HEIGHT_MAP"]},
    {"flags": ["STENCIL_AS_STICKER"]},
    {"flags": ["SECONDARY_LAYER"]},
    {"flags": ["MACRO_NORMAL_MAP", "MACRO_AO_MAP", "PARALLAX_OCCLUSION_MAPPING"],
     "textures": [PATTERN, MACRO, NORMAL]},
    {"weight": "0.25", "binding": "secondary"},
    {"weight": "invalid"},
    {"loadable": lambda key: key != "t0001"},
    {"loadable": lambda key: key != "t0002"},
    {"opacity": 0.5},
    {"alpha_test": 0.3},
])
def test_ambiguous_stencil_keeps_material_ramp(fields):
    _, inputs = panel(**fields)
    assert inputs["Metallic A"] == pytest.approx(metal_share(fields.get("specular", REFLECTION)))
