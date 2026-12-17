# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks vertex wear and tiled colour in the Solid viewport."""

from array import array
from dataclasses import replace
from types import SimpleNamespace

import pytest

from p4kx_importer.glb_material_slots import ViewportFactor
from p4kx_importer.material_graph import build_graph
from p4kx_importer.material_model import BLACK, WHITE, Palette, PaletteColours, parse_materials
from p4kx_importer.material_surface import BuildContext
from p4kx_importer.viewport_paint import viewport_paint
from p4kx_importer.viewport_samples import BaseCoat, VertexWear
from synthetic_materials import description, layer, slot


def panel(*, shared=False, metal=False, patterned=False, **fields):
    flags = ["MACRO_NORMAL_MAP", "WEAR_LAYER", "USE_DAMAGE_MAP"]
    parent = [slot("TexSlot3", "normal", "t0004")]
    if not shared:
        flags.extend(["VERTCOLORS", "MACRO_AO_MAP", "USE_DETAIL_MAPS"])
        parent.append(slot("TexSlot1", "diffuse", "t0001"))
    tint = BLACK if metal else (0.25, 0.5, 0.75)
    paint = PaletteColours(tint, (0.325 if metal else 0.04,) * 3, 160)
    top = PaletteColours((0.5,) * 3, (0.04,) * 3, 160) if patterned else paint
    palette = Palette("p0001", "finish", paint, top, paint, WHITE)
    wear = layer("Wear", "x0002" if shared else "x0003", tint_colour=list(WHITE), wear_tint=list(WHITE))
    if shared:
        wear["palette"] = "primary"
    elif patterned:
        wear["palette"] = "secondary"
    surface = description(
        "x0001", "HardSurface", palette="primary", textures=parent, gen_mask=flags,
        reads_vertex_colours=True, layer_shares=[0.75, 0.25],
        parameters=[{"name": "WearBlendBase", "value": "0.25"}],
        layers=[layer("Primary", "x0002", palette="primary"), wear],
    )
    surface.update(fields)
    primary = description("x0002", "Layer", textures=[
        slot("TexSlot1", "diffuse", "t0002"), slot("TexSlot2", "normal", "t0004"),
        slot("TexSlot7", "detail", "t0006"), slot("TexSlot8", "blend", "t0005"),
    ])
    worn = description("x0003", "Layer", diffuse=[0.5] * 3, textures=[
        slot("TexSlot1", "diffuse", "t0003"), slot("TexSlot2", "normal", "t0004"),
    ])
    if patterned:
        primary["parameters"] = worn["parameters"] = [{"name": "DetailDiffuse", "value": "0.25"}]
        worn["diffuse"] = list(WHITE)
        worn["textures"].extend([slot("TexSlot6", "specular", "t0008"), slot("TexSlot7", "detail", "t0006")])
    materials = parse_materials([surface, primary, worn], [])
    alpha = {"t0002": "opacity" if patterned else "none", "t0003": "none", "t0001": "none"}
    ctx = BuildContext(materials, palette, alpha)
    base = (0.1625,) * 3 if metal else tint
    colour = base if shared else tuple(c * 0.75 + 0.125 for c in base)
    return materials["x0001"], ctx, ViewportFactor(colour, "opaque", 1.0)


def resolve(desc, context, factor, *, edited=False, graph=None):
    original = tuple(array("f", (*factor.colour, 1.0))) if not edited else (0.6, 0.0, 0.4, 1.0)
    prop = SimpleNamespace(default_array=(0.8, 0.8, 0.8, 1.0))
    material = SimpleNamespace(diffuse_color=original, bl_rna=SimpleNamespace(properties={"diffuse_color": prop}))
    value = viewport_paint(material, desc, context, graph or build_graph(desc, context), factor)
    assert original == material.diffuse_color
    return value


@pytest.fixture
def images(monkeypatch):
    pixels = {"t0001": (0.5, 1.0, 0.5), "t0002": (1.0, 1.0, 0.0), "t0003": (0.0, 1.0, 1.0), "t0006": (0.5,) * 3}
    monkeypatch.setattr("p4kx_importer.viewport_samples.rgba_pixels", lambda im: [*im.rgb, 1.0])
    return {k: SimpleNamespace(size=(1, 1), is_float=True, rgb=v) for k, v in pixels.items()}


@pytest.mark.parametrize(("metal", "base"), [(False, (0.125, 0.5, 0.0)), (True, (0.08125, 0.1625, 0.08125))])
def test_wear_is_blended_by_inverse_red_under_one_macro_map(images, metal, base):
    finish = resolve(*panel(metal=metal))
    assert isinstance(finish, VertexWear)
    uv = [(0.5, 0.5)]
    assert finish.colour(uv, [], images.get) is None
    assert finish.colour(uv, [1.0], images.get) == pytest.approx(base)
    worn = (0.0, 1.0, 0.5)
    mixed = tuple(a * 0.75 + b * 0.25 for a, b in zip(base, worn))
    assert finish.colour(uv, [0.0], images.get) == pytest.approx(mixed)
    del images["t0003"]
    assert finish.colour(uv, [0.0], images.get) is None
    assert finish.colour(uv, [1.0], images.get) == pytest.approx(base)


def pattern_panel(*, uv="1", colour="1,1,1", role="other", specular=False):
    flags = ["WEAR_LAYER", "USE_DAMAGE_MAP", "VERTCOLORS", "STENCIL_MAP"]
    if specular:
        flags.append("USE_SPECULAR_MAPS")
    return panel(
        patterned=True, gen_mask=flags, textures=[slot("TexSlot7", role, "t0007")],
        parameters=[
            {"name": "WearBlendBase", "value": "0.25"}, {"name": "StencilTintOverride", "value": "1"},
            {"name": "UseUV2ForStencil", "value": uv}, {"name": "StencilDiffuseColor", "value": colour},
            {"name": "StencilDiffuseColor2", "value": "1,1,1"}, {"name": "StencilDiffuseColor3", "value": "1,1,1"},
        ],
    )


@pytest.mark.parametrize("specular", [False, True])
def test_neutral_uv2_pattern_keeps_both_tinted_colour_tiles(images, specular):
    desc, context, factor = pattern_panel(specular=specular)
    finish = resolve(desc, context, factor)
    assert isinstance(finish, VertexWear)
    uv = [(0.5, 0.5)]
    assert finish.colour(uv, [1.0], images.get) == pytest.approx((0.25, 0.5, 0.0))
    assert finish.colour(uv, [0.0], images.get) == pytest.approx((0.1875, 0.5, 0.125))
    assert resolve(desc, context, factor, edited=True) is None
    assert resolve(desc, context, replace(factor, complete_uv=False)) is None
    assert resolve(desc, replace(context, loadable=lambda image: image != "t0003"), factor) is None
    graph = build_graph(desc, context)
    for node in graph.nodes:
        if node.props.get("blend_type") == "MULTIPLY" and "B" in node.inputs:
            node.inputs["B"] = BLACK
    assert resolve(desc, context, factor, graph=graph) is None


@pytest.mark.parametrize("options", [{"uv": "0"}, {"colour": "0,1,1"}, {"role": "mask"}])
def test_ambiguous_patterns_leave_the_swatch_alone(options):
    assert resolve(*pattern_panel(**options)) is None


def test_identical_tiles_do_not_need_vertex_weights(images):
    finish = resolve(*panel(shared=True))
    assert isinstance(finish, BaseCoat)
    assert finish.average([(0.0, 0.0)], images.get) == pytest.approx((0.25, 0.5, 0.0))


@pytest.mark.parametrize("fields", [
    {"layer_shares": [0.4, 0.6]}, {"reads_vertex_colours": False}, {"opacity": 0.5},
    {"palette": "secondary"}, {"parameters": []}, {"alpha_test": 0.5}, {"textures": []},
])
def test_unverified_blends_keep_the_original_swatch(fields):
    assert resolve(*panel(**fields)) is None


def test_edits_and_missing_maps_keep_the_original_swatch():
    desc, ctx, factor = panel()
    assert resolve(desc, ctx, factor, edited=True) is None
    assert resolve(desc, ctx, replace(factor, colour=(0.4,) * 3)) is None
    assert resolve(desc, replace(ctx, loadable=lambda image: image != "t0001"), factor) is None
    graph = build_graph(desc, ctx)
    for node in graph.nodes:
        if node.props.get("blend_type") == "OVERLAY":
            node.inputs["Factor"] = 0.8
    assert resolve(desc, ctx, factor, graph=graph) is None
