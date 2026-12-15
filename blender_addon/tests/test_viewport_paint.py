# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks slot, attribute domain and area weighting of tinted glass in solid view."""

from dataclasses import replace
from types import SimpleNamespace

import pytest

from p4kx_importer.glb_material_slots import ViewportFactor
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import BLACK, WHITE, Palette, PaletteColours, parse_materials
from p4kx_importer.viewport_colour import base_coat, metal_wear
from p4kx_importer.viewport_paint import TintedGlass, fill_glass_colours, viewport_paint
from synthetic_materials import description, layer, slot


def surface(mode, wear, *, macro=False):
    flags = ["WEAR_LAYER", "USE_SPECULAR_MAPS"]
    textures = []
    if macro:
        textures.append(slot("TexSlot1", "diffuse", "t0001"))
        flags.append("MACRO_AO_MAP")
    desc = description(
        "x0001", "HardSurface", alpha_mode=mode, alpha_test=0.25 if mode == "mask" else 0.0,
        textures=textures, gen_mask=flags, reads_vertex_colours=True,
        layers=[layer("Primary", "x0002"), layer("Wear", "x0003", palette="primary", wear_tint=list(WHITE))],
        layer_shares=[1.0 - wear, wear], parameters=[{"name": "WearBlendBase", "value": str(wear)}],
    )
    child = description("x0002", "Layer", textures=[slot("TexSlot1", "diffuse", "t0002")])
    materials = parse_materials([desc, child, dict(child, id="x0003")], [])
    paint = PaletteColours(BLACK, (0.04,) * 3, 150.0)
    palette = Palette("p0001", "test", paint, paint, paint, WHITE)
    alpha = {"t0001": "opacity" if mode == "mask" else "none", "t0002": "opacity"}
    return materials["x0001"], BuildContext(materials, palette, alpha)


def test_metal_wear_requires_a_constant_metallic_base_and_neutral_wear_tint():
    desc, context = surface("opaque", 0.3)
    base, wear = desc.layers
    desc = replace(desc, layers=(base, replace(wear, palette=None)))
    assert metal_wear(desc, context, build_graph(desc, context)) is None
    materials = dict(context.materials)
    materials["x0002"] = replace(materials["x0002"], specular=WHITE)
    context = replace(context, materials=materials)
    finish = metal_wear(desc, context, build_graph(desc, context))
    assert finish.strength == 0.3
    assert finish.layer.diffuse.texture == "t0002"
    tinted = replace(desc, layers=(base, replace(wear, wear_tint=BLACK)))
    assert metal_wear(tinted, context, build_graph(tinted, context)) is None


def test_dark_wear_scales_macro_occlusion_only_when_the_factor_matches():
    desc, context = surface("opaque", 0.2, macro=True)
    assert base_coat(desc, context, (0.8,) * 3).weight == 0.8
    assert base_coat(desc, context, (0.6,) * 3) is None
    assert base_coat(desc, replace(context, palette=None), (0.8,) * 3) is None


@pytest.mark.parametrize(("wear", "macro"), [(0.25, False), (0.0, True)])
def test_mask_uses_the_combined_factor_without_changing_shader_or_user_colour(wear, macro):
    desc, context = surface("mask", wear, macro=macro)
    spec = build_graph(desc, context)
    link = spec.linked("bsdf", "Alpha")
    factor = ViewportFactor((0.3, 0.2, 0.1), "mask", 1.0)
    default = (0.8, 0.8, 0.8, 1.0)
    rna = SimpleNamespace(properties={"diffuse_color": SimpleNamespace(default_array=default)})
    material = SimpleNamespace(bl_rna=rna, diffuse_color=default)
    viewport_paint(material, desc, context, spec, factor)
    assert material.diffuse_color == (*factor.colour, 1.0)
    assert spec.linked("bsdf", "Alpha") == link
    viewport_paint(material, desc, context, spec, replace(factor, colour=BLACK))
    assert material.diffuse_color == (*factor.colour, 1.0)


@pytest.mark.parametrize(("domain", "film", "alpha"), [("POINT", True, 0.075), ("CORNER", False, 0.3)])
def test_glass_uses_its_own_linear_vertices_and_only_film_uses_alpha(domain, film, alpha):
    material = type("Material", (), {})()
    rgba = [(1, 0, 0, 1)] * 3 + [(0, 0, 1, 0)] * 3
    attribute = SimpleNamespace(domain=domain, data=[SimpleNamespace(color=c) for c in rgba])
    faces = [
        SimpleNamespace(material_index=0, area=42),
        SimpleNamespace(material_index=1, area=1, vertices=(0, 1, 2), loop_indices=(2, 1, 0)),
        SimpleNamespace(material_index=1, area=3, vertices=(3, 4, 5), loop_indices=(4, 5, 3)),
    ]
    mesh = SimpleNamespace(materials=[None, material], polygons=faces, color_attributes={"Color": attribute})
    glass = TintedGlass(ViewportFactor((0.2, 0.6, 0.4), "blend", 0.3), film)
    fill_glass_colours([SimpleNamespace(type="MESH", data=mesh)], {material: glass})
    assert material.diffuse_color == pytest.approx((0.05, 0, 0.3, alpha))
