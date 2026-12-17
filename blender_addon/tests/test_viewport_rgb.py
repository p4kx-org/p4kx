# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks Solid view on a masked primary with an RGB-only colour image."""

import pytest

from p4kx_importer.glb_material_slots import collect_viewport_colours
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, parse_materials
from p4kx_importer.viewport_paint import viewport_paint
from synthetic_materials import description, layer, slot
from test_viewport_colour import BLUE, RED, image, viewport_material


def panel(*, vertex=False, wear=None, alpha="none", current=WHITE, cutoff=1.0, loadable=True, child=None, **fields):
    flags = ["USE_SPECULAR_MAPS"]
    layers = [layer("Primary", "x0002", uv_tiling=2.0)]
    attributes = {"TEXCOORD_0": 1}
    if vertex:
        attributes["COLOR_0"] = 2
    if wear is not None:
        layers.append(layer("Wear", "x0003"))
        flags.extend(["PARALLAX_OCCLUSION_MAPPING", "WEAR_LAYER"])
        fields.update(layer_shares=[1 - wear, wear], parameters=[{"name": "WearBlendBase", "value": str(wear)}])
    materials = parse_materials([
        description(
            "x0001", "HardSurface", alpha_mode="mask", alpha_test=1.0, gen_mask=flags,
            layers=layers, reads_vertex_colours=vertex, **fields,
        ),
        description("x0002", "Layer", textures=[slot("TexSlot1", "diffuse", "t0001")], **(child or {})),
        description("x0003", "Layer"),
    ], [])
    context = BuildContext(materials, None, {"t0001": alpha}, lambda _: loadable)
    desc = materials["x0001"]
    graph = build_graph(desc, context)
    factors = {}
    collect_viewport_colours(factors, {
        "materials": [{
            "extras": {"p4kx_index": 0}, "alphaMode": "MASK", "alphaCutoff": cutoff,
            "pbrMetallicRoughness": {"baseColorFactor": [1.0] * 4},
        }],
        "meshes": [{"primitives": [{"attributes": attributes, "material": 0}]}],
    })
    material = viewport_material(current)
    original = material.diffuse_color
    paint = viewport_paint(material, desc, context, graph, factors[0])
    assert material.diffuse_color == original
    return paint, graph


@pytest.mark.parametrize("options", [{}, {"vertex": True}, {"vertex": True, "wear": 0.0}])
@pytest.mark.parametrize("current", [WHITE, None])
def test_rgb_samples_ignore_padding_alpha_and_keep_the_primary_uv_transform(options, current):
    paint, graph = panel(current=current, **options)
    assert graph.linked("bsdf", "Alpha") is None
    assert paint is not None
    tile = image(BLUE, RED)
    tile.pixels[3] = 0.0
    assert paint.average([(0.1, 0.5)], {"t0001": tile}.get) == pytest.approx(BLUE)
    assert paint.average([(0.3, 0.5)], {"t0001": tile}.get) == pytest.approx(RED)


@pytest.mark.parametrize("options", [
    {"current": RED}, {"cutoff": 0.5}, {"loadable": False}, {"opacity": 0.25},
    {"alpha": "smoothness"}, {"alpha": None}, {"alpha": "opacity"},
    {"child": {"specular": list(WHITE)}}, {"child": {"diffuse": list(RED)}},
    {"vertex": True, "wear": 0.5}, {"vertex": True, "current": BLUE},
    {"textures": [slot("TexSlot7", "mask", "t0004")]},
])
def test_unverified_or_edited_masks_keep_their_swatch(options):
    paint, _ = panel(**options)
    assert paint is None
