# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Tests the opaque ground colour under a separate surface pattern."""

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, parse_materials
from p4kx_importer.viewport_paint import viewport_paint
from synthetic_materials import description, layer, slot
from test_solid_swatch import FACTOR, factors, material
from test_viewport_colour import RED, viewport_material


def painted_pattern(*, uv=0, override=0, tint="1,1,1", sticker=False, extra=False, loaded=True):
    flags = ["STENCIL_MAP", "WEAR_LAYER"]
    if sticker:
        flags.append("STENCIL_AS_STICKER")
    textures = [slot("TexSlot7", "displacement" if sticker else "mask", "t0001")]
    if extra:
        textures.append(slot("TexSlot8", "mask", "t0003"))
    params = {"UseUV2ForStencil": str(uv), "StencilTintOverride": str(override),
              "StencilDiffuseColor": tint, "StencilDiffuseColor2": "1,1,1", "StencilDiffuseColor3": "1,1,1"}
    parent = description(
        "x0001", "HardSurface", textures=textures, reads_vertex_colours=False, gen_mask=flags,
        parameters=[{"name": name, "value": value} for name, value in params.items()],
        layers=[layer("Primary", "x0002"), layer("Wear", "x0002")], layer_shares=[0.6, 0.4],
    )
    child = description("x0002", "Layer", diffuse=list(WHITE), textures=[slot("TexSlot1", "diffuse", "t0002")])
    materials = parse_materials([parent, child], [])
    context = BuildContext(materials, None, {"t0001": "none", "t0002": "none"}, lambda t: loaded or t != "t0001")
    desc = materials["x0001"]
    graph = build_graph(desc, context)
    paint = viewport_material(FACTOR)
    viewport_paint(paint, desc, context, graph, factors(material())[0])
    return paint.diffuse_color[:3]


@pytest.mark.parametrize("options", [{"uv": 1}, {"override": 1}, {"sticker": True}])
def test_separate_pattern_keeps_the_underlying_image_colour(options):
    assert painted_pattern(**options) == RED


@pytest.mark.parametrize("options", [
    {}, {"override": 1, "tint": "1,0,0"}, {"uv": 1, "extra": True}, {"uv": 1, "loaded": False},
])
def test_an_active_or_unresolved_mask_cannot_supply_a_flat_colour(options):
    assert painted_pattern(**options) == FACTOR
