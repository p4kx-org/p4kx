# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks solid-view colour sampling for layered paint and tinted glass."""

from dataclasses import replace
from types import SimpleNamespace

import pytest

from p4kx_importer.glb_material_slots import ViewportFactor, collect_viewport_colours
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import BLACK, WHITE, Palette, PaletteColours, TextureSlot, parse_materials
from p4kx_importer.viewport_colour import base_coat, metal_wear
from p4kx_importer.viewport_paint import TintedGlass, fill_glass_colours, viewport_paint
from p4kx_importer.viewport_samples import fill_viewport_colours
from synthetic_materials import description, layer, slot
from test_viewport_colour import BLUE, RED, Faces, image, viewport_material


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


def slot_factors(*, shared=False, vertex=True, tint=WHITE):
    """Reads two indexed slots, one without primary UVs and one with them."""
    attrs = {"POSITION": 0, **({"COLOR_0": 1} if vertex else {})}
    rows = [
        {"material": 0, "attributes": attrs},
        {"material": 1, "attributes": {**attrs, "TEXCOORD_0": 2}},
    ]
    if shared:
        rows.append(dict(rows[1], material=0))
    materials = [
        {"extras": {"p4kx_index": i}, "pbrMetallicRoughness": {"baseColorFactor": [*tint, 1.0]}}
        for i in range(2)
    ]
    factors = {}
    collect_viewport_colours(factors, {"meshes": [{"primitives": rows}], "materials": materials})
    return factors


@pytest.mark.parametrize(("shared", "vertex"), [(False, True), (True, True), (True, False)])
def test_missing_primary_uv_blocks_only_the_affected_slot_texture(shared, vertex):
    factors = slot_factors(shared=shared, vertex=vertex)
    raw = description("x0001", "Illum", textures=[slot("TexSlot1", "diffuse", "t0001")])
    materials = parse_materials([raw], [])
    desc, context = materials["x0001"], BuildContext(materials, None, {})
    graph = build_graph(desc, context)
    untouched = viewport_material()
    assert viewport_paint(untouched, desc, context, graph, factors[0]) is None
    assert untouched.diffuse_color == (*WHITE, 1.0)
    mapped = viewport_paint(viewport_material(), desc, context, graph, factors[1])
    assert mapped.average([(0, 0)], {"t0001": image(RED)}.get) == pytest.approx(RED)


def test_missing_primary_uv_keeps_the_nonwhite_glb_mixture_for_mapped_wear():
    desc, context = surface("opaque", 0.25, macro=True)
    material = viewport_material()
    factor = slot_factors(tint=(0.75,) * 3)[0]
    assert viewport_paint(material, desc, context, build_graph(desc, context), factor) is None
    assert material.diffuse_color == (0.75, 0.75, 0.75, 1.0)


def test_missing_primary_uv_keeps_the_shader_constant_and_user_edits():
    materials = parse_materials([description("x0001", "Illum", diffuse=list(RED))], [])
    desc, context = materials["x0001"], BuildContext(materials, None, {})
    graph = build_graph(desc, context)
    factor = slot_factors()[0]
    for current, expected in [(None, RED), (BLUE, BLUE)]:
        material = viewport_material(current)
        assert viewport_paint(material, desc, context, graph, factor) is None
        assert material.diffuse_color == (*expected, 1.0)


def metal_surface(specular=WHITE):
    """Builds a two-layer finish with a mapped wear layer over a constant metal."""
    desc, context = surface("opaque", 0.3)
    base, wear = desc.layers
    desc = replace(desc, layers=(base, replace(wear, palette=None)))
    materials = dict(context.materials)
    materials["x0002"] = replace(materials["x0002"], specular=specular)
    return desc, replace(context, materials=materials)


def test_metal_wear_requires_a_constant_metallic_base_and_neutral_wear_tint():
    desc, context = metal_surface(specular=(0.04,) * 3)
    assert metal_wear(desc, context, build_graph(desc, context)) is None
    desc, context = metal_surface()
    base, wear = desc.layers
    finish = metal_wear(desc, context, build_graph(desc, context))
    assert finish.strength == 0.3
    assert finish.layer.diffuse.texture == "t0002"
    tinted = replace(desc, layers=(base, replace(wear, wear_tint=BLACK)))
    assert metal_wear(tinted, context, build_graph(tinted, context)) is None


def sampled_colour(desc, context, factor, images, *, red, domain, spec=None, mapped=True):
    """Samples one mesh face through the solid-view material selection."""
    spec = spec or build_graph(desc, context)
    material = type("Material", (), vars(viewport_material()))()
    coat = viewport_paint(material, desc, context, spec, factor)
    indices = range(3)
    face = SimpleNamespace(area=1.0, material_index=0, vertices=indices, loop_indices=indices)
    attribute = SimpleNamespace(domain=domain, data=[SimpleNamespace(color=(red, 0, 0, 1))] * 3)
    mesh = SimpleNamespace(
        materials=[material], polygons=Faces([face]),
        uv_layers=SimpleNamespace(active=SimpleNamespace(data=[SimpleNamespace(uv=(0.5, 0.5))] * 3) if mapped else None),
        color_attributes=SimpleNamespace(active_color=attribute if domain else None),
    )
    fill_viewport_colours([SimpleNamespace(type="MESH", data=mesh)], {material: coat}, images.get)
    return material.diffuse_color


def blended_panel(*, reverse=False, missing=False, loadable=None):
    textures = [
        slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot2", "normal", "t0002"),
        slot("TexSlot3", "normal", "t0003"), slot("TexSlot9", "other", "t0009"),
        slot("TexSlot10", "specular", "t0010"), slot("TexSlot12", "other", "t0012"),
    ]
    if not missing:
        textures.insert(2, slot("TexSlot4", "specular", "t0004"))
    raw = description(
        "x0001", "Illum", textures=textures[::-1] if reverse else textures,
        gen_mask=["NORMAL_MAP", "SPECULAR_MAP", "BLENDLAYER"], specular=list(WHITE),
    )
    materials = parse_materials([raw], [])
    return materials["x0001"], BuildContext(materials, None, {}, loadable=loadable)


@pytest.mark.parametrize("reverse", [False, True])
def test_illum_blend_uses_primary_finish_in_both_slot_orders(reverse):
    desc, context = blended_panel(reverse=reverse)
    graph = build_graph(desc, context)
    assert {node.texture for node in graph.nodes if node.texture} == {"t0001", "t0002", "t0004"}
    tint = (0.0625,) * 3
    images = {"t0001": image(tint), "t0004": image(BLACK), "t0010": image(WHITE)}
    factor = ViewportFactor(WHITE, "opaque", 1.0)
    colour = sampled_colour(desc, context, factor, images, red=None, domain=None, spec=graph)
    assert colour == pytest.approx((*tint, 1.0))
    assert images["t0010"].pixels.reads == 0


@pytest.mark.parametrize("missing", [False, True])
def test_illum_blend_never_substitutes_secondary_reflection(missing):
    desc, context = blended_panel(missing=missing, loadable=lambda key: key not in {"t0002", "t0004"})
    desc = replace(desc, specular=(0.04,) * 3)
    graph = build_graph(desc, context)
    assert {node.texture for node in graph.nodes if node.texture} == {"t0001", "t0003"}
    factor = ViewportFactor(WHITE, "opaque", 1.0)
    images = {"t0001": image(RED), "t0010": image(WHITE)}
    colour = sampled_colour(desc, context, factor, images, red=None, domain=None, spec=graph)
    assert colour == pytest.approx((*RED, 1.0))
    assert images["t0010"].pixels.reads == 0


def test_slots_keep_authored_order_outside_the_illum_blend():
    desc, _ = blended_panel(reverse=True)
    for other in (replace(desc, shader="Layer"), replace(desc, gen_mask=frozenset({"BLENDLAYER_EXTRA"}))):
        assert other.slot("specular").texture == "t0010"
        assert other.slot("normal").texture == "t0003"


@pytest.mark.parametrize(("domain", "red", "expected"), [
    ("POINT", 1.0, 1.0), ("CORNER", 0.5, 0.875), ("POINT", 0.0, 0.75), (None, None, 0.75),
])
def test_black_wear_uses_vertex_red_under_the_macro_map(domain, red, expected):
    desc, context = surface("opaque", 0.25, macro=True)
    factor = ViewportFactor((0.75,) * 3, "opaque", 1.0)
    images = {"t0001": image((1.0, 0.5, 0.25)), "t0002": image((0.5, 1.0, 1.0))}
    colour = sampled_colour(desc, context, factor, images, red=red, domain=domain)
    assert colour == pytest.approx((0.5 * expected, 0.5 * expected, 0.25 * expected, 1.0))


@pytest.mark.parametrize(("domain", "red", "expected"), [
    ("CORNER", 0.0, 0.7), ("POINT", 0.5, 0.85), ("CORNER", 1.0, 1.0), (None, None, 1.0),
])
def test_constant_metal_blends_wear_despite_an_unused_diffuse_map(domain, red, expected):
    desc, context = metal_surface()
    factor = ViewportFactor(WHITE, "opaque", 1.0)
    images = {"t0002": image(BLACK)}
    colour = sampled_colour(desc, context, factor, images, red=red, domain=domain)
    assert colour == pytest.approx((expected, expected, expected, 1.0))


@pytest.mark.parametrize(("domain", "red", "expected"), [
    ("POINT", 0.0, 0.7), ("CORNER", 0.5, 0.85), ("POINT", 1.0, 1.0),
])
def test_constant_wear_survives_a_mesh_without_a_uv_layer(domain, red, expected):
    desc, context = metal_surface()
    materials = dict(context.materials)
    materials["x0002"] = replace(materials["x0002"], textures=())
    materials["x0003"] = replace(materials["x0003"], textures=(), diffuse=BLACK)
    context = replace(context, materials=materials)
    colour = sampled_colour(desc, context, slot_factors()[0], {}, red=red, domain=domain, mapped=False)
    assert colour == pytest.approx((expected, expected, expected, 1.0))


def test_absent_uv_layer_cannot_supply_a_tile_origin():
    desc, context = metal_surface()
    tile = image(BLACK)
    colour = sampled_colour(desc, context, slot_factors()[1], {"t0002": tile}, red=0, domain="POINT", mapped=False)
    assert tile.pixels.reads == 0
    assert colour == viewport_material().diffuse_color


@pytest.mark.parametrize("role", ["unavailable", "reflection"])
def test_unresolved_wear_maps_preserve_the_metal_base(role):
    desc, context = metal_surface()
    materials = dict(context.materials)
    source = materials["x0003"]
    if role == "reflection":
        tile = TextureSlot("TexSlot6", "panel_specular.dds", "other", "t0003")
        materials["x0003"] = replace(source, textures=(*source.textures, tile), specular=(0.5,) * 3)
    else:
        materials["x0003"] = replace(source, textures=(replace(source.textures[0], texture="t0003"),))
    context = replace(context, materials=materials, loadable=lambda key: role == "reflection" or key != "t0003")
    factor = ViewportFactor(WHITE, "opaque", 1.0)
    images = {"t0002": image(BLACK)}
    if role == "reflection":
        images["t0003"] = image(BLACK)
    assert sampled_colour(desc, context, factor, images, red=0.0, domain="POINT") == (*WHITE, 1.0)


def test_black_wear_keeps_the_package_share_for_a_different_shader_channel():
    desc, context = surface("opaque", 0.25, macro=True)
    spec = build_graph(desc, context)
    red = next(link for link in spec.links if link.source.socket == "Red")
    spec.links[spec.links.index(red)] = replace(red, source=red.source._replace(socket="Green"))
    factor = ViewportFactor((0.75,) * 3, "opaque", 1.0)
    images = {"t0001": image(WHITE), "t0002": image(WHITE)}
    colour = sampled_colour(desc, context, factor, images, red=1.0, domain="POINT", spec=spec)
    assert colour == (*factor.colour, 1.0)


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
        SimpleNamespace(material_index=1, area=float("nan")),
        SimpleNamespace(material_index=1, area=float("inf")),
        SimpleNamespace(material_index=1, area=1, vertices=(0, 1, 2), loop_indices=(2, 1, 0)),
        SimpleNamespace(material_index=1, area=3, vertices=(3, 4, 5), loop_indices=(4, 5, 3)),
    ]
    mesh = SimpleNamespace(materials=[None, material], polygons=faces, color_attributes={"Color": attribute})
    glass = TintedGlass(ViewportFactor((0.2, 0.6, 0.4), "blend", 0.3), film)
    fill_glass_colours([SimpleNamespace(type="MESH", data=mesh)], {material: glass})
    assert material.diffuse_color == pytest.approx((0.05, 0, 0.3, alpha))
