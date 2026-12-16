# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks the direct colour of an unpainted metal layer in Solid view."""

import pytest

from p4kx_importer.glb_material_slots import ViewportFactor
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import BLACK, WHITE, parse_materials
from p4kx_importer.viewport_paint import viewport_paint
from synthetic_materials import description, layer, slot
from test_viewport_colour import BLUE, RED, image, viewport_material


def panel(*, diffuse=(0.01033,) * 3, specular=WHITE, albedo=False):
    binding = layer("Primary", "x0002", tint_colour=list(WHITE), uv_tiling=2.0)
    parent = description(
        "x0001", "HardSurface", layers=[binding], reads_vertex_colours=False,
        gen_mask=["USE_SPECULAR_MAPS"],
    )
    textures = [slot("TexSlot6", "specular", "t0001")]
    if albedo:
        textures.append(slot("TexSlot1", "diffuse", "t0002"))
    source = description(
        "x0002", "Layer", diffuse=list(diffuse), specular=list(specular), textures=textures,
    )
    materials = parse_materials([parent, source], [])
    desc = materials["x0001"]
    context = BuildContext(materials, None, {})
    graph = build_graph(desc, context)
    factor = ViewportFactor(WHITE, "opaque", 1.0, solid_colour=RED)
    return graph, viewport_paint(viewport_material(WHITE), desc, context, graph, factor)


def test_dark_texels_keep_their_colour_at_the_scaled_face_uv():
    graph, paint = panel()
    assert graph.node("bsdf").inputs["Metallic"] == 1.0
    assert graph.node(graph.linked("bsdf", "Base Color").key).texture == "t0001"
    images = {"t0001": image(RED, BLUE)}
    assert paint.average([(0.35, 0.5)], images.get) == pytest.approx(BLUE)
    assert paint.average([(0.35, 0.5)], {}.get) is None


def test_a_black_base_scales_the_reflection_once():
    _, paint = panel(diffuse=BLACK, specular=(0.35,) * 3)
    images = {"t0001": image(BLUE)}
    assert paint.average([(0.25, 0.5)], images.get) == pytest.approx(tuple(c * 0.35 for c in BLUE))


def test_a_separate_albedo_uses_the_per_texel_metal_share():
    graph, paint = panel(albedo=True)
    assert graph.linked("bsdf", "Metallic")
    images = {"t0001": image(BLUE), "t0002": image(RED)}
    assert paint.average([(0.25, 0.5)], images.get) == pytest.approx(RED)
