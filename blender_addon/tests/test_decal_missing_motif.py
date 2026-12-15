# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks unmasked hull decals with an unavailable motif."""

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import DIELECTRIC, WHITE, Palette, PaletteColours, parse_materials
from synthetic_materials import description, slot

TINT = (0.25, 0.5, 0.75)
MISSING = slot("TexSlot1", "diffuse", None, file="paint/hull.dds")
UNREADABLE = slot("TexSlot1", "diffuse", "t0001")
NORMAL = slot("TexSlot2", "normal", "t0002")


def decal(*tiles, **fields):
    raw = description("x0001", "MeshDecal", alpha_mode="blend", textures=list(tiles), **fields)
    materials = parse_materials([raw], [])
    paint = PaletteColours(TINT, DIELECTRIC, 128.0)
    palette = Palette("p0001", "paint", paint, paint, paint, WHITE)
    context = BuildContext(materials, palette, {}, loadable=lambda key: key != "t0001")
    return build_graph(materials["x0001"], context)


def test_missing_motif_does_not_draw_a_white_patch():
    for motif in (MISSING, UNREADABLE):
        for tiles in ((motif,), (motif, NORMAL)):
            graph = decal(*tiles)
            assert graph.node("bsdf").kind == "ShaderNodeBsdfTransparent"
            assert not any(node.texture for node in graph.nodes)


def test_independent_coverage_and_available_colour_still_draw():
    for motif in (MISSING, UNREADABLE):
        for usage in ("mask", "stencil"):
            graph = decal(motif, NORMAL, slot("TexSlot7", usage, "t0007"))
            assert graph.linked("bsdf", "Alpha")
            assert graph.linked("bsdf", "Normal")
    for usage in ("diffuse", "specular"):
        graph = decal(MISSING, slot("TexSlot6", usage, "t0006"))
        assert graph.linked("bsdf", "Base Color")


def test_authored_colours_and_engine_tokens_are_preserved():
    token = slot("TexSlot1", "diffuse", None, file="$TintPaletteDecal")
    for graph in (
        decal(token),
        decal(MISSING, token),
        decal(MISSING, palette="primary"),
        decal(MISSING, diffuse=list(TINT)),
        decal(UNREADABLE, NORMAL, diffuse=list(TINT)),
    ):
        assert graph.node("bsdf").inputs["Base Color"] == TINT
    metal = decal(MISSING, specular=[0.6, 0.7, 0.8])
    assert metal.node("bsdf").inputs["Base Color"] == (0.6, 0.7, 0.8)
    lit = decal(MISSING, emissive=list(TINT), glow=2.0)
    assert lit.node("bsdf").inputs["Emission Color"] == TINT


def test_normal_only_decal_has_no_missing_motif():
    assert decal(NORMAL).linked("bsdf", "Normal")
